use super::ids::{AnnotationId, ImageId, SourceId};
use super::time::Ticks;
use super::timeline::UnitRect;
use crate::background::{Alignment, BackgroundStyle};
use crate::shape::{AnnoShape, FontFamily, TextProps};
use es_geom::{Point, Rect, Rgba};
use std::path::PathBuf;

/// Lengths are output pixels; fields and lists run back to front.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FramePlan {
    pub width: u32,
    pub height: u32,
    pub background: BackgroundStyle,
    pub screen: Vec<VideoLayer>,
    pub masks: Vec<MaskLayer>,
    pub highlight: Option<HighlightLayer>,
    pub annotations: Vec<AnnotationLayer>,
    pub cursor: Option<CursorLayer>,
    pub camera: Vec<VideoLayer>,
    pub images: Vec<ImageLayer>,
    pub keys: Option<KeysLayer>,
    pub captions: Option<CaptionLayer>,
    pub title: Option<TitleLayer>,
    pub watermark: Option<WatermarkLayer>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoLayer {
    pub source: SourceId,
    pub at: Ticks,
    pub crop: UnitRect,
    pub place: Rect,
    pub corner_radius: f64,
    pub shadow: Option<ShadowLayer>,
    pub mirror: bool,
    pub opacity: f64,
    pub blur: MotionBlur,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    pub y_offset: f64,
    pub radius: f64,
    pub opacity: f64,
}

/// `radial` smears each point away from `center` by that fraction of its distance.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MotionBlur {
    pub x: f64,
    pub y: f64,
    pub radial: f64,
    pub center: Point,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaskLayer {
    pub rect: Rect,
    pub paint: MaskPaint,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MaskPaint {
    Blur { radius: f64 },
    Pixelate { block: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HighlightLayer {
    pub rects: Vec<Rect>,
    pub dim: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationLayer {
    pub id: AnnotationId,
    pub shape: AnnoShape,
    pub page_origin: Point,
    pub page_scale: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CursorLayer {
    pub source: SourceId,
    pub shape: String,
    pub hotspot: Point,
    pub height: f64,
    pub opacity: f64,
    pub ripples: Vec<RippleLayer>,
    pub blur: MotionBlur,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RippleLayer {
    pub center: Point,
    pub radius: f64,
    pub color: Rgba,
    pub opacity: f64,
}

/// The `at` point of something only the compositor can measure sits on `point`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub point: Point,
    pub at: Alignment,
}

/// `crop` is the part of the image that fills all of `place`, which can leave the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageLayer {
    pub id: ImageId,
    pub image: PathBuf,
    pub crop: UnitRect,
    pub place: Rect,
    pub corner_radius: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeysLayer {
    pub keys: Vec<String>,
    pub anchor: Anchor,
    pub height: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionLayer {
    pub lines: Vec<Vec<CaptionWord>>,
    pub anchor: Anchor,
    pub font_family: FontFamily,
    pub font_size: f64,
    pub color: Rgba,
    pub spoken_color: Rgba,
    pub background: Rgba,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionWord {
    pub text: String,
    pub spoken: bool,
}

pub fn space_between(before: &str, after: &str) -> bool {
    let unspaced = |c: Option<char>| c.is_some_and(is_unspaced);
    !unspaced(before.chars().next_back()) && !unspaced(after.chars().next())
}

/// Thai, Lao, Burmese, Khmer, Chinese and Japanese put no space between words.
fn is_unspaced(c: char) -> bool {
    matches!(u32::from(c),
        0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x3000..=0x30FF
        | 0x31F0..=0x31FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        | 0xFF01..=0xFF9F | 0x20000..=0x3FFFF)
}

/// The background is painted again under the text, at `opacity`, to hide the video.
#[derive(Debug, Clone, PartialEq)]
pub struct TitleLayer {
    pub text: TextProps,
    pub anchor: Anchor,
    pub text_scale: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WatermarkLayer {
    pub image: PathBuf,
    pub anchor: Anchor,
    pub width: f64,
    pub opacity: f64,
}
