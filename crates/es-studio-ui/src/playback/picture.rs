use es_engine::player::Shown;
use es_model::background::BackgroundStyle;
use es_model::studio::{EditDocument, VideoStyle};
use es_studio::frame_size;
use gpui::{Bounds, DevicePixels, Pixels, RenderImage, Size, point, px, size};
use std::sync::Arc;

const LARGEST: u32 = 1080;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    #[default]
    Auto,
    Full,
    Half,
    Quarter,
}

impl Quality {
    pub const ALL: [Quality; 4] = [
        Quality::Auto,
        Quality::Full,
        Quality::Half,
        Quality::Quarter,
    ];

    pub fn short_side(self, document: &EditDocument, room: Size<DevicePixels>) -> u32 {
        let part = match self {
            Quality::Auto => return fitting(document, room),
            Quality::Full => 1,
            Quality::Half => 2,
            Quality::Quarter => 4,
        };
        let first = document.sources.first();
        let own = first.map_or(LARGEST, |s| s.width.min(s.height));
        (own.min(LARGEST) / part).max(2)
    }
}

fn fitting(document: &EditDocument, room: Size<DevicePixels>) -> u32 {
    let room = (room.width.0.max(2) as u32, room.height.0.max(2) as u32);
    let fits = |short| {
        let (w, h) = frame_size(document, short);
        w <= room.0 && h <= room.1
    };
    // Frame sizes are even, so only even short sides give another picture.
    let (mut low, mut high) = (1, room.0.min(room.1).min(LARGEST) / 2);
    while low < high {
        let half = (low + high).div_ceil(2);
        if fits(half * 2) {
            low = half;
        } else {
            high = half - 1;
        }
    }
    low * 2
}

pub(super) fn uncropped(document: &EditDocument) -> EditDocument {
    let mut doc = document.clone();
    doc.crop = None;
    doc.zoom.enabled = false;
    doc.captions.enabled = false;
    doc.images.clear();
    doc.title_cards.clear();
    doc.style = VideoStyle {
        background: BackgroundStyle::None,
        padding: 0.,
        corner_radius: 0.,
        shadow: 0.,
        cursor: doc.style.cursor,
        ..VideoStyle::default()
    };
    doc.style.keys.show = false;
    doc
}

/// On whole screen pixels: a picture made for this room is drawn pixel for pixel, so it stays sharp.
pub fn place(room: Bounds<Pixels>, scale: f32, picture: Size<DevicePixels>) -> Bounds<Pixels> {
    let whole = |v: Pixels| (f32::from(v) * scale).round();
    let (left, top) = (whole(room.left()), whole(room.top()));
    let (width, height) = (whole(room.right()) - left, whole(room.bottom()) - top);
    let (w, h) = (picture.width.0 as f32, picture.height.0 as f32);
    let next_size_up = 2. * (w / h).max(h / w) + 2.;
    let made_for_it = w <= width && h <= height && (width - w).min(height - h) <= next_size_up;
    let (w, h) = if made_for_it {
        (w, h)
    } else {
        let grow = (width / w).min(height / h);
        ((w * grow).round(), (h * grow).round())
    };
    let x = left + ((width - w) / 2.).floor();
    let y = top + ((height - h) / 2.).floor();
    let pixels = |v: f32| px(v / scale);
    Bounds::new(point(pixels(x), pixels(y)), size(pixels(w), pixels(h)))
}

pub(super) fn copy(shown: &Shown) -> Option<Arc<RenderImage>> {
    let buffer = image::RgbaImage::from_raw(shown.width, shown.height, shown.bgra.clone())?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::VideoAspect;

    fn room(width: i32, height: i32) -> Size<DevicePixels> {
        size(DevicePixels(width), DevicePixels(height))
    }

    #[test]
    fn auto_makes_a_picture_that_is_shown_pixel_for_pixel_at_any_scale() {
        let mut document = EditDocument::default();
        for aspect in [VideoAspect::Auto, VideoAspect::NineSixteen] {
            document.style.aspect = aspect;
            for scale in [1.0, 1.25, 1.5, 1.6666666, 2.0] {
                for (w, h) in [(731.3, 402.7), (1033.0, 377.5), (501.2, 511.9)] {
                    let bounds = Bounds::new(point(px(300.4), px(38.6)), size(px(w), px(h)));
                    let side = |a: Pixels, b: Pixels| {
                        ((f32::from(b) * scale).round() - (f32::from(a) * scale).round()) as i32
                    };
                    let across = side(bounds.left(), bounds.right());
                    let down = side(bounds.top(), bounds.bottom());
                    let short = Quality::Auto.short_side(&document, room(across, down));
                    let (w, h) = frame_size(&document, short);
                    if short == LARGEST {
                        continue;
                    }
                    let placed = place(bounds, scale, room(w as i32, h as i32));
                    for (logical, wanted) in [
                        (placed.size.width, w as f32),
                        (placed.size.height, h as f32),
                    ] {
                        assert!((f32::from(logical) * scale - wanted).abs() < 0.01);
                    }
                    for edge in [placed.left(), placed.top()] {
                        let on_screen = f32::from(edge) * scale;
                        assert!((on_screen - on_screen.round()).abs() < 0.01);
                    }
                    let next = frame_size(&document, short + 2);
                    assert!(
                        next.0 as i32 > across || next.1 as i32 > down,
                        "not the largest"
                    );
                }
            }
        }
    }

    #[test]
    fn a_smaller_picture_is_stretched_to_the_room_and_keeps_its_shape() {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(800.), px(600.)));
        let placed = place(bounds, 1.5, room(320, 180));
        assert_eq!(placed.size, size(px(800.), px(450.)));
        assert_eq!(placed.origin, point(px(0.), px(112. / 1.5)));
    }
}
