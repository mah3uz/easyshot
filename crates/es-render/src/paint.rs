use crate::effects::{Patch, gaussian, redaction_patch};
use crate::text::skia_path;
use es_anno::draw::{DrawItem, DrawList, SPOTLIGHT_DIM};
use es_geom::{Affine, BezPath, Cap, FillRule, Join, Rect, Rgba};
use kurbo::{RoundedRect, RoundedRectRadii, Shape};
use tiny_skia::{
    BlendMode, Color, LineCap, LineJoin, Paint, Path, Pixmap, PixmapPaint, Stroke, Transform,
};

/// The screenshot's outline in page space; the spotlight dim is confined to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipShape {
    pub rect: Rect,
    /// Top-left, top-right, bottom-right, bottom-left.
    pub radii: [f64; 4],
}

impl ClipShape {
    pub fn page(width: f64, height: f64) -> Self {
        Self {
            rect: Rect::new(0.0, 0.0, width, height),
            radii: [0.0; 4],
        }
    }

    fn path(&self) -> Option<Path> {
        let [tl, tr, br, bl] = self.radii;
        let rr = RoundedRect::from_rect(self.rect, RoundedRectRadii::new(tl, tr, br, bl));
        skia_path(&rr.to_path(0.05))
    }
}

pub fn paint_draw_list(
    list: &DrawList,
    target: &mut Pixmap,
    page_to_pixels: Affine,
    clip: ClipShape,
    snapshot: &Pixmap,
) {
    let raster_clip = raster_clip(list, target, page_to_pixels, clip);
    let cx = Cx {
        raster_clip,
        clip,
        snapshot,
        page: page_to_pixels,
    };
    paint_items(&list.items, target, &cx, to_transform(page_to_pixels), 1.0);
}

struct Cx<'a> {
    raster_clip: Option<tiny_skia::Mask>,
    clip: ClipShape,
    snapshot: &'a Pixmap,
    page: Affine,
}

fn raster_clip(
    list: &DrawList,
    target: &Pixmap,
    page: Affine,
    clip: ClipShape,
) -> Option<tiny_skia::Mask> {
    fn contains_raster(items: &[DrawItem]) -> bool {
        items.iter().any(|item| match item {
            DrawItem::Image(_) => true,
            DrawItem::Group { items, .. } => contains_raster(items),
            _ => false,
        })
    }

    if !contains_raster(&list.items) {
        return None;
    }
    let bounds = page.transform_rect_bbox(clip.rect);
    if bounds.x0 <= 0.0
        && bounds.y0 <= 0.0
        && bounds.x1 >= f64::from(target.width())
        && bounds.y1 >= f64::from(target.height())
        && clip.radii == [0.0; 4]
    {
        return None;
    }
    let mut mask = tiny_skia::Mask::new(target.width(), target.height())?;
    mask.fill_path(
        &clip.path()?,
        tiny_skia::FillRule::Winding,
        true,
        to_transform(page),
    );
    Some(mask)
}

/// Paint an imported raster inside its editable local bounds.
pub fn paint_raster(
    target: &mut Pixmap,
    image: &Pixmap,
    width: f64,
    height: f64,
    transform: Transform,
    opacity: f64,
    mask: Option<&tiny_skia::Mask>,
) {
    let scale = Transform::from_scale(
        width as f32 / image.width() as f32,
        height as f32 / image.height() as f32,
    );
    let paint = PixmapPaint {
        opacity: opacity.clamp(0.0, 1.0) as f32,
        quality: tiny_skia::FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    target.draw_pixmap(
        0,
        0,
        image.as_ref(),
        &paint,
        transform.pre_concat(scale),
        mask,
    );
}

fn to_transform(a: Affine) -> Transform {
    let [a, b, c, d, e, f] = a.as_coeffs();
    Transform::from_row(a as f32, b as f32, c as f32, d as f32, e as f32, f as f32)
}

fn paint_for(color: Rgba, opacity: f64) -> Paint<'static> {
    let mut p = Paint::default();
    let a = (color.a as f64 * opacity).clamp(0.0, 1.0) as f32;
    p.set_color(
        Color::from_rgba(
            color.r.clamp(0.0, 1.0),
            color.g.clamp(0.0, 1.0),
            color.b.clamp(0.0, 1.0),
            a,
        )
        .unwrap_or(Color::TRANSPARENT),
    );
    p.anti_alias = true;
    p
}

fn paint_items(items: &[DrawItem], target: &mut Pixmap, cx: &Cx, ts: Transform, opacity: f64) {
    for item in items {
        match item {
            DrawItem::Image(p) => {
                if let Ok(image) = Pixmap::decode_png(&p.png) {
                    paint_raster(
                        target,
                        &image,
                        p.w,
                        p.h,
                        ts,
                        opacity,
                        cx.raster_clip.as_ref(),
                    );
                }
            }
            DrawItem::Fill { path, color, rule } => {
                if let Some(p) = skia_path(path) {
                    target.fill_path(&p, &paint_for(*color, opacity), fill_rule(*rule), ts, None);
                }
            }
            DrawItem::Stroke {
                path,
                color,
                width,
                cap,
                join,
                ..
            } => {
                if let Some(p) = skia_path(path) {
                    let stroke = Stroke {
                        width: *width as f32,
                        line_cap: match cap {
                            Cap::Butt => LineCap::Butt,
                            Cap::Round => LineCap::Round,
                            Cap::Square => LineCap::Square,
                        },
                        line_join: match join {
                            Join::Miter => LineJoin::Miter,
                            Join::Round => LineJoin::Round,
                            Join::Bevel => LineJoin::Bevel,
                        },
                        ..Stroke::default()
                    };
                    target.stroke_path(&p, &paint_for(*color, opacity), &stroke, ts, None);
                }
            }
            DrawItem::Text {
                glyphs,
                color,
                underline,
            } => {
                let paint = paint_for(*color, opacity);
                if let Some(p) = skia_path(glyphs) {
                    text_shadow(target, &p, ts, opacity);
                    target.fill_path(&p, &paint, tiny_skia::FillRule::Winding, ts, None);
                }
                for r in underline {
                    if let Some(r) = tiny_skia::Rect::from_ltrb(
                        r.x0 as f32,
                        r.y0 as f32,
                        r.x1 as f32,
                        r.y1 as f32,
                    ) {
                        target.fill_rect(r, &paint, ts, None);
                    }
                }
            }
            DrawItem::Group {
                transform,
                opacity: o,
                items,
            } => {
                let inner = ts.pre_concat(to_transform(*transform));
                paint_items(items, target, cx, inner, opacity * o);
            }
            DrawItem::Spotlight { holes } => spotlight(holes, target, cx),
            DrawItem::Highlighter { path, width, color } => {
                multiply_stroke(target, path, *width, *color, ts, opacity);
            }
            DrawItem::Redaction {
                rect,
                rotation,
                mirrored,
                kind,
                density,
            } => {
                let [a, b, c, d, e, f] = cx.page.as_coeffs();
                let s = (a * a + b * b).sqrt();
                let origin = (a * rect.x0 + c * rect.y0 + e, b * rect.x0 + d * rect.y0 + f);
                let r = Rect::new(
                    origin.0,
                    origin.1,
                    origin.0 + rect.width() * s,
                    origin.1 + rect.height() * s,
                );
                if let Some(patch) =
                    redaction_patch(cx.snapshot, r, *rotation, *mirrored, *kind, *density, s)
                {
                    patch.draw_onto(target);
                }
            }
        }
    }
}

/// Multiplies the stroke into `target`, so text under it stays as dark as it was.
pub(crate) fn multiply_stroke(
    target: &mut Pixmap,
    path: &BezPath,
    width: f64,
    color: Rgba,
    ts: Transform,
    opacity: f64,
) {
    let Some(p) = skia_path(path) else { return };
    let mut paint = paint_for(color, opacity);
    paint.blend_mode = BlendMode::Multiply;
    let stroke = Stroke {
        width: width as f32,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    target.stroke_path(&p, &paint, &stroke, ts, None);
}

fn fill_rule(r: FillRule) -> tiny_skia::FillRule {
    match r {
        FillRule::NonZero => tiny_skia::FillRule::Winding,
        FillRule::EvenOdd => tiny_skia::FillRule::EvenOdd,
    }
}

fn spotlight(holes: &[es_geom::BezPath], target: &mut Pixmap, cx: &Cx) {
    let Some(clip) = cx.clip.path() else { return };
    let Some(mut layer) = Pixmap::new(target.width(), target.height()) else {
        return;
    };
    let ts = to_transform(cx.page);
    layer.fill_path(
        &clip,
        &paint_for(Rgba::new(0.0, 0.0, 0.0, SPOTLIGHT_DIM), 1.0),
        tiny_skia::FillRule::Winding,
        ts,
        None,
    );
    let clear = Paint {
        blend_mode: BlendMode::Clear,
        anti_alias: true,
        ..Paint::default()
    };
    for h in holes {
        if let Some(p) = skia_path(h) {
            layer.fill_path(&p, &clear, tiny_skia::FillRule::Winding, ts, None);
        }
    }
    target.draw_pixmap(
        0,
        0,
        layer.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

const TEXT_SHADOW_ALPHA: f32 = 0.2;
const TEXT_SHADOW_SIGMA: f64 = 1.4;
const TEXT_SHADOW_DROP: f64 = 1.0;

fn text_shadow(target: &mut Pixmap, glyphs: &Path, ts: Transform, opacity: f64) {
    if let Some(patch) = shadow_patch(glyphs, ts, opacity, Some((target.width(), target.height())))
    {
        patch.draw_onto(target);
    }
}

/// The blurred shadow export paints under `glyphs`, in the pixel space `page_to_pixels` maps to.
pub fn text_shadow_patch(glyphs: &BezPath, page_to_pixels: Affine, opacity: f64) -> Option<Patch> {
    shadow_patch(
        &skia_path(glyphs)?,
        to_transform(page_to_pixels),
        opacity,
        None,
    )
}

fn shadow_patch(
    glyphs: &Path,
    ts: Transform,
    opacity: f64,
    within: Option<(u32, u32)>,
) -> Option<Patch> {
    let scale = f64::from(ts.sx).hypot(f64::from(ts.ky));
    let sigma = TEXT_SHADOW_SIGMA * scale;
    let drop = (TEXT_SHADOW_DROP * scale) as f32;
    let b = glyphs.bounds().transform(ts)?;
    let pad = (sigma * 3.0).ceil() as i64 + 2;
    let clamp = |v: i64, max: u32| match within {
        Some(_) => v.clamp(0, i64::from(max)),
        None => v,
    };
    let (tw, th) = within.unwrap_or((0, 0));
    let x0 = clamp(b.left().floor() as i64 - pad, tw);
    let y0 = clamp(b.top().floor() as i64 - pad, th);
    let x1 = clamp(b.right().ceil() as i64 + pad, tw);
    let y1 = clamp((b.bottom().ceil() + drop) as i64 + pad, th);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut layer = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32)?;
    let shadow = paint_for(Rgba::new(0.0, 0.0, 0.0, TEXT_SHADOW_ALPHA), opacity);
    let shifted = ts.post_translate(-(x0 as f32), -(y0 as f32) + drop);
    layer.fill_path(glyphs, &shadow, tiny_skia::FillRule::Winding, shifted, None);
    Some(Patch {
        pixmap: gaussian(&layer, sigma)?,
        x: x0 as i32,
        y: y0 as i32,
    })
}
