use crate::error::ComposeError;
use crate::picture::{Nv12, to_rgb};
use crate::smear::Smear;
use es_model::background::BackgroundStyle;
use es_model::shape::ShapeKind;
use es_model::studio::{
    AnnotationLayer, CaptionLayer, CursorLayer, FramePlan, HighlightLayer, ImageLayer, KeysLayer,
    MaskLayer, RippleLayer, TitleLayer, VideoLayer, WatermarkLayer,
};

pub(crate) enum Step<'a> {
    Background(&'a BackgroundStyle),
    Video(&'a VideoLayer),
    Mask(&'a MaskLayer),
    Highlight(&'a HighlightLayer),
    Annotation(&'a AnnotationLayer),
    Ripple(&'a RippleLayer),
    Cursor(&'a CursorLayer),
    Image(&'a ImageLayer),
    Keys(&'a KeysLayer),
    Caption(&'a CaptionLayer),
    Title(&'a TitleLayer),
    Watermark(&'a WatermarkLayer),
}

pub(crate) fn draw_order(plan: &FramePlan) -> Result<Vec<Step<'_>>, ComposeError> {
    let FramePlan {
        width: _,
        height: _,
        background,
        screen,
        masks,
        highlight,
        annotations,
        cursor,
        camera,
        images,
        keys,
        captions,
        title,
        watermark,
    } = plan;
    let mut steps = vec![Step::Background(background)];
    steps.extend(screen.iter().map(Step::Video));
    steps.extend(masks.iter().map(Step::Mask));
    steps.extend(highlight.iter().map(Step::Highlight));
    if annotations.iter().any(|a| {
        matches!(
            a.shape.kind,
            ShapeKind::Redaction(_) | ShapeKind::Highlight(_)
        )
    }) {
        return Err(ComposeError::Unsupported("a mask as an annotation"));
    }
    // The image editor draws every highlighter stroke under the other items.
    let (under, over): (Vec<_>, Vec<_>) =
        annotations.iter().partition(|a| a.shape.is_highlighter());
    steps.extend(under.into_iter().chain(over).map(Step::Annotation));
    if let Some(cursor) = cursor {
        steps.extend(cursor.ripples.iter().map(Step::Ripple));
        steps.push(Step::Cursor(cursor));
    }
    steps.extend(camera.iter().map(Step::Video));
    steps.extend(images.iter().map(Step::Image));
    steps.extend(keys.iter().map(Step::Keys));
    steps.extend(captions.iter().map(Step::Caption));
    steps.extend(title.iter().map(Step::Title));
    steps.extend(watermark.iter().map(Step::Watermark));
    Ok(steps)
}

pub(crate) const LAYER_BYTES: usize = 13 * 16;
/// Enough down to a 16th of the source's size; a smaller picture skips source pixels.
const MAX_TAPS: f64 = 8.0;

pub(crate) fn layer_uniforms(
    layer: &VideoLayer,
    image: &Nv12<'_>,
    canvas: (u32, u32),
) -> Result<Option<[u8; LAYER_BYTES]>, ComposeError> {
    let (place, crop) = (layer.place, layer.crop);
    let shadow = layer.shadow.map_or([0.0; 3], |s| {
        [s.radius / 2.0, s.y_offset, s.opacity.clamp(0.0, 1.0)]
    });
    let numbers = [
        place.x0,
        place.y0,
        place.x1,
        place.y1,
        crop.x,
        crop.y,
        crop.w,
        crop.h,
        layer.corner_radius,
        layer.opacity,
    ];
    if !numbers.iter().chain(&shadow).all(|v| v.is_finite()) {
        return Err(ComposeError::NotFinite);
    }
    let (w, h) = (place.width(), place.height());
    if w <= 0.0 || h <= 0.0 || layer.opacity <= 0.0 {
        return Ok(None);
    }
    let [sigma, drop, shade] = shadow;
    let sigma = sigma.max(0.3);
    let reach = if shade > 0.0 { sigma * 3.0 + 1.0 } else { 1.0 };
    let bounds = [
        place.x0 - reach,
        place.y0 - reach + drop.min(0.0),
        place.x1 + reach,
        place.y1 + reach + drop.max(0.0),
    ];
    let radius = layer.corner_radius.clamp(0.0, w.min(h) / 2.0);

    let (sw, sh) = (f64::from(image.width), f64::from(image.height));
    let (cx, cy) = (crop.x * sw, crop.y * sh);
    let (cw, ch) = (crop.w * sw, crop.h * sh);
    // Filtering stops at the crop, so what was cut away never bleeds in.
    let (left, right) = inside(cx, cw);
    let (top, bottom) = inside(cy, ch);
    let ((spread_x, taps_x), (spread_y, taps_y)) = (taps(cw / w), taps(ch / h));
    let (from_x, across) = if layer.mirror {
        (cx + cw, -cw)
    } else {
        (cx, cw)
    };
    let (chroma_w, chroma_h) = image.chroma_size();
    let [smear, smear_center] = Smear::new(layer.blur, place)?.rows();
    let center = place.center();
    let rows = [
        [
            f64::from(canvas.0),
            f64::from(canvas.1),
            layer.opacity.min(1.0),
            radius,
        ],
        bounds,
        [center.x, center.y, w / 2.0, h / 2.0],
        [sigma, drop, shade, 0.0],
        [from_x, cy, across, ch],
        [left, top, right, bottom],
        [sw, sh, f64::from(chroma_w), f64::from(chroma_h)],
        [spread_x, spread_y, taps_x, taps_y],
        smear,
        smear_center,
    ]
    .map(|row| row.map(|v| v as f32));
    let mut bytes = [0; LAYER_BYTES];
    let matrix = to_rgb(image.range);
    let values = rows.iter().chain(&matrix).flatten();
    for (out, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(values) {
        *out = value.to_ne_bytes();
    }
    Ok(Some(bytes))
}

/// How large a 1080-line picture's pixel is where the video shows it, so masks grow with a zoom.
pub(crate) fn unit(plan: &FramePlan) -> f64 {
    let short = plan.screen.last().map_or_else(
        || f64::from(plan.width.min(plan.height)),
        |s| (s.place.width() / s.crop.w).min(s.place.height() / s.crop.h),
    );
    short.abs() / 1080.0
}

fn inside(from: f64, length: f64) -> (f64, f64) {
    let middle = from + length / 2.0;
    ((from + 0.5).min(middle), (from + length - 0.5).max(middle))
}

/// The spread grows from 0, so a slow zoom past the source's own size never jumps.
fn taps(shrink: f64) -> (f64, f64) {
    if shrink <= 1.0 {
        return (0.0, 1.0);
    }
    let count = (shrink / 2.0).ceil().clamp(2.0, MAX_TAPS);
    (shrink.min(2.0 * (shrink - 1.0)), count)
}
