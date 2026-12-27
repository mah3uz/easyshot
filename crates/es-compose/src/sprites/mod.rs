mod cache;
mod paint;
#[cfg(test)]
mod tests;

use crate::captions;
use crate::error::ComposeError;
use crate::gpu::Gpu;
use cache::{Cache, Content, Sprite};
use es_anno::{
    BuildContext, BundledText, Document, DrawList, GlyphOutline, GlyphOutliner, TextMeasure,
    build_draw_list,
};
use es_geom::{Point, Rect, Size};
use es_model::AnnotationDocument;
use es_model::shape::{AnnoShape, ShapeKind, TextProps};
use es_model::studio::{
    Anchor, AnnotationLayer, CaptionLayer, TitleLayer, UnitRect, VideoLayer, WatermarkLayer,
};
use es_render::beautify::wallpaper::decode_wallpaper;
use es_render::image_ops::resize_premultiplied;
use paint::{MAX_SIDE, Painted, paint};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use tiny_skia::Pixmap;

pub(crate) const SPRITE_BYTES: usize = 3 * 16;
const STEPS_PER_DOUBLING: f64 = 8.0;

#[derive(Clone)]
struct Text(Arc<LazyLock<BundledText>>);

impl Default for Text {
    fn default() -> Self {
        Self(Arc::new(LazyLock::new(BundledText::installed)))
    }
}

impl TextMeasure for Text {
    fn measure(&self, props: &TextProps) -> Size {
        self.0.measure(props)
    }
}

impl GlyphOutliner for Text {
    fn outline(&self, props: &TextProps) -> GlyphOutline {
        self.0.outline(props)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Clip {
    rect: Rect,
    radius: f64,
}

impl Clip {
    /// While the picture is zoomed, what is off its card must not lie on the background.
    pub fn to_zoomed(screen: Option<&VideoLayer>) -> Option<Self> {
        screen.filter(|s| s.crop != UnitRect::FULL).map(|s| Self {
            rect: s.place,
            radius: s.corner_radius,
        })
    }
}

pub(crate) struct Placed {
    pub texture: wgpu::Texture,
    pub multiply: bool,
    from: [f64; 2],
    texels: f64,
    opacity: f64,
    solid: bool,
    clip: Option<Clip>,
}

impl Placed {
    fn new(sprite: Sprite, at: Point, scale: f64, opacity: f64) -> Self {
        let texels = sprite.scale / scale;
        Self {
            texture: sprite.texture,
            multiply: false,
            from: [
                at.x + sprite.origin[0] / texels,
                at.y + sprite.origin[1] / texels,
            ],
            texels,
            opacity,
            solid: false,
            clip: None,
        }
    }

    pub fn cover(page: &wgpu::Texture, opacity: f64) -> Self {
        Self {
            texture: page.clone(),
            multiply: false,
            from: [0.0; 2],
            texels: 1.0,
            opacity,
            solid: true,
            clip: None,
        }
    }

    pub fn uniforms(&self, canvas: (u32, u32)) -> [u8; SPRITE_BYTES] {
        const EVERYWHERE: f64 = 1e6;
        let clip = self.clip.unwrap_or(Clip {
            rect: Rect::new(-EVERYWHERE, -EVERYWHERE, EVERYWHERE, EVERYWHERE),
            radius: 0.0,
        });
        let (center, half) = (clip.rect.center(), clip.rect.size() / 2.0);
        let values = [
            f64::from(canvas.0),
            f64::from(canvas.1),
            self.opacity.clamp(0.0, 1.0),
            f64::from(u8::from(self.solid)),
            self.from[0],
            self.from[1],
            self.texels,
            clip.radius.clamp(0.0, half.width.min(half.height)),
            center.x,
            center.y,
            half.width,
            half.height,
        ];
        let mut bytes = [0; SPRITE_BYTES];
        for (out, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(values) {
            *out = (value as f32).to_ne_bytes();
        }
        bytes
    }
}

#[derive(Default)]
pub(crate) struct Sprites {
    text: Text,
    cache: Cache,
}

impl Sprites {
    pub fn forget(&mut self) {
        self.cache.clear();
    }

    pub fn annotation(
        &mut self,
        gpu: &Gpu,
        layer: &AnnotationLayer,
        clip: Option<Clip>,
    ) -> Result<Option<Placed>, ComposeError> {
        let (at, scale) = (layer.page_origin, layer.page_scale);
        if !shown(&[at.x, at.y], scale, layer.opacity)? {
            return Ok(None);
        }
        let size = step(scale);
        let content = Content::Shape(layer.shape.clone());
        let sprite = self.cache.get(gpu, content, size, || {
            paint(&draw_list(&self.text, layer.shape.clone()), size)
        })?;
        Ok(sprite.map(|sprite| Placed {
            multiply: layer.shape.is_highlighter(),
            clip,
            ..Placed::new(sprite, at, scale, layer.opacity)
        }))
    }

    pub fn title(&mut self, gpu: &Gpu, layer: &TitleLayer) -> Result<Option<Placed>, ComposeError> {
        let (at, scale) = (layer.anchor.point, layer.text_scale);
        if !shown(&[at.x, at.y], scale, layer.opacity)? {
            return Ok(None);
        }
        let props = &layer.text;
        let content = Content::Text(props.clone());
        let sprite = self.cache.get(gpu, content, scale, || {
            let shape = AnnoShape::new(0.0, 0.0, ShapeKind::Text(props.clone()));
            paint(&draw_list(&self.text, shape), scale)
        })?;
        let pad = props.box_padding();
        let at = zero_point(layer.anchor, self.text.measure(props), (pad, pad), scale);
        Ok(sprite.map(|sprite| Placed::new(sprite, at, scale, layer.opacity)))
    }

    pub fn caption(
        &mut self,
        gpu: &Gpu,
        layer: &CaptionLayer,
        canvas_width: u32,
    ) -> Result<Option<Placed>, ComposeError> {
        let at = layer.anchor.point;
        if !shown(&[at.x, at.y], layer.font_size, layer.opacity)? {
            return Ok(None);
        }
        let caption = captions::Caption::new(layer, &self.text.0);
        let scale = caption.fit(canvas_width);
        let sprite = self
            .cache
            .get(gpu, Content::Caption(caption.content()), scale, || {
                paint(&caption.draw_list(&self.text.0), scale)
            })?;
        let at = zero_point(layer.anchor, caption.size(), caption.padding(), scale);
        Ok(sprite.map(|sprite| Placed::new(sprite, at, scale, layer.opacity)))
    }

    pub fn watermark(
        &mut self,
        gpu: &Gpu,
        layer: &WatermarkLayer,
    ) -> Result<Option<Placed>, ComposeError> {
        let at = layer.anchor.point;
        if !shown(&[at.x, at.y], layer.width, layer.opacity)? {
            return Ok(None);
        }
        let width = layer.width.round().max(1.0);
        let content = Content::Logo(layer.image.clone());
        let sprite = self
            .cache
            .get(gpu, content, width, || logo(&layer.image, width).map(Some))?;
        Ok(sprite.map(|sprite| {
            let size = Size::new(width, f64::from(sprite.texture.height()) / sprite.scale);
            let at = zero_point(layer.anchor, size, (0.0, 0.0), 1.0);
            Placed::new(sprite, at, 1.0, layer.opacity)
        }))
    }
}

fn shown(place: &[f64], size: f64, opacity: f64) -> Result<bool, ComposeError> {
    if !place.iter().chain([&size, &opacity]).all(|v| v.is_finite()) {
        return Err(ComposeError::NotFinite);
    }
    Ok(size > 0.0 && opacity > 0.0)
}

fn step(scale: f64) -> f64 {
    ((scale.log2() * STEPS_PER_DOUBLING).ceil() / STEPS_PER_DOUBLING).exp2()
}

// On a whole pixel, so that still text stays sharp.
fn zero_point(anchor: Anchor, size: Size, padding: (f64, f64), scale: f64) -> Point {
    let start = |at: f64, factor: f64, length: f64, padding: f64| {
        (at - factor * (length + 2.0 * padding) * scale + padding * scale).round()
    };
    Point::new(
        start(anchor.point.x, anchor.at.x_factor(), size.width, padding.0),
        start(anchor.point.y, anchor.at.y_factor(), size.height, padding.1),
    )
}

fn draw_list(text: &Text, shape: AnnoShape) -> DrawList {
    let model = AnnotationDocument {
        shapes: vec![shape],
        ..AnnotationDocument::default()
    };
    let doc = Document::new(model, Box::new(text.clone()));
    build_draw_list(&doc, &BuildContext::new(text))
}

fn logo(path: &Path, width: f64) -> Result<Painted, ComposeError> {
    let bytes = std::fs::read(path).map_err(|source| ComposeError::WatermarkFile {
        path: path.to_owned(),
        source,
    })?;
    let bad = || ComposeError::WatermarkPicture {
        path: path.to_owned(),
    };
    let image = decode_wallpaper(&bytes).ok_or_else(bad)?;
    let height = width * f64::from(image.height()) / f64::from(image.width());
    let scale = (MAX_SIDE / width.max(height)).min(1.0);
    let side = |length: f64| ((length * scale).round() as u32).max(1);
    let mut pixels = Pixmap::new(side(width), side(height)).ok_or_else(bad)?;
    resize_premultiplied(&image, &mut pixels, None).ok_or_else(bad)?;
    Ok(Painted {
        pixels,
        origin: [0.0; 2],
        scale,
    })
}
