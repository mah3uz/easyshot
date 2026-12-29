use crate::convert::{add_to_path, hsla};
use crate::fl;
use es_anno::crop::{AspectPreset, CropHandle, CropTarget};
use es_geom::{Affine, BezPath, Point, Rect, Rgba};
use gpui::{CursorStyle, FillOptions, FillRule, Hsla, PathBuilder, PathStyle, Pixels, Window};
use kurbo::{RoundedRect, Shape, Vec2};

pub const HANDLE_HIT: f64 = 30.0;
const CORNER: f64 = 13.0;
const CORNER_RADIUS: f64 = 2.5;
const EDGE_LONG: f64 = 26.0;
const EDGE_SHORT: f64 = 7.0;
const EDGE_RADIUS: f64 = 3.0;
const BORDER: f64 = 1.5;
const THIRDS: f64 = 0.75;
const HANDLE_BORDER: f64 = 0.5;
const DIM: f32 = 0.55;

fn white(a: f32) -> Hsla {
    hsla(Rgba::new(1.0, 1.0, 1.0, a))
}

fn black(a: f32) -> Hsla {
    hsla(Rgba::new(0.0, 0.0, 0.0, a))
}

pub fn aspect_title(aspect: AspectPreset) -> String {
    match aspect {
        AspectPreset::Freeform => fl!("crop-aspect-freeform"),
        AspectPreset::Original => fl!("crop-aspect-original"),
        AspectPreset::Square => fl!("crop-aspect-1-1"),
        AspectPreset::Landscape16x9 => fl!("crop-aspect-16-9"),
        AspectPreset::Portrait9x16 => fl!("crop-aspect-9-16"),
        AspectPreset::Landscape4x3 => fl!("crop-aspect-4-3"),
        AspectPreset::Landscape3x2 => fl!("crop-aspect-3-2"),
    }
}

/// Corners win over edges, and handles over the move surface; `None` is outside the crop.
pub fn hit(crop: Rect, aspect: AspectPreset, at: Point) -> Option<CropTarget> {
    let near = |h: CropHandle| {
        let p = h.on(crop);
        (at.x - p.x).abs() <= HANDLE_HIT / 2.0 && (at.y - p.y).abs() <= HANDLE_HIT / 2.0
    };
    let mut handles = CropHandle::ALL;
    handles.sort_by_key(|h| !h.is_corner());
    handles
        .into_iter()
        .filter(|h| h.visible(aspect))
        .find(|h| near(*h))
        .map(CropTarget::Handle)
        .or_else(|| crop.contains(at).then_some(CropTarget::Move))
}

pub fn cursor(target: Option<CropTarget>, dragging: bool) -> CursorStyle {
    match target {
        None => CursorStyle::Arrow,
        Some(CropTarget::Move) if dragging => CursorStyle::ClosedHand,
        Some(CropTarget::Move) => CursorStyle::OpenHand,
        Some(CropTarget::Handle(h)) => match h {
            CropHandle::TopLeft | CropHandle::BottomRight => CursorStyle::ResizeUpLeftDownRight,
            CropHandle::TopRight | CropHandle::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
            CropHandle::Top | CropHandle::Bottom => CursorStyle::ResizeUpDown,
            CropHandle::Left | CropHandle::Right => CursorStyle::ResizeLeftRight,
        },
    }
}

fn handle_shape(crop: Rect, handle: CropHandle) -> RoundedRect {
    let (w, h, radius) = match handle {
        _ if handle.is_corner() => (CORNER, CORNER, CORNER_RADIUS),
        CropHandle::Top | CropHandle::Bottom => (EDGE_LONG, EDGE_SHORT, EDGE_RADIUS),
        _ => (EDGE_SHORT, EDGE_LONG, EDGE_RADIUS),
    };
    Rect::from_center_size(handle.on(crop), (w, h)).to_rounded_rect(radius)
}

fn outline(path: &BezPath, width: f64) -> BezPath {
    let style = kurbo::Stroke::new(width);
    kurbo::stroke(path, &style, &kurbo::StrokeOpts::default(), 0.05)
}

/// Dimmed exterior, framed rect with thirds, and the handles, the lowest first, all to be filled.
pub fn shapes(image: Rect, crop: Rect, aspect: AspectPreset) -> Vec<(BezPath, Hsla)> {
    let mut dim = BezPath::new();
    for band in [
        Rect::new(image.x0, image.y0, image.x1, crop.y0),
        Rect::new(image.x0, crop.y1, image.x1, image.y1),
        Rect::new(image.x0, crop.y0, crop.x0, crop.y1),
        Rect::new(crop.x1, crop.y0, image.x1, crop.y1),
    ] {
        if band.width() > 0.0 && band.height() > 0.0 {
            dim.extend(band.to_path(0.05));
        }
    }
    let mut thirds = BezPath::new();
    for i in [1.0, 2.0] {
        let x = crop.x0 + crop.width() * i / 3.0;
        let y = crop.y0 + crop.height() * i / 3.0;
        thirds
            .extend(Rect::new(x - THIRDS / 2.0, crop.y0, x + THIRDS / 2.0, crop.y1).to_path(0.05));
        thirds
            .extend(Rect::new(crop.x0, y - THIRDS / 2.0, crop.x1, y + THIRDS / 2.0).to_path(0.05));
    }
    let frame = crop.inset(-BORDER / 2.0).to_path(0.05);
    let mut out = vec![
        (dim, black(DIM)),
        (thirds, white(0.35)),
        (outline(&frame, BORDER + 2.0), black(0.3)),
        (outline(&frame, BORDER), white(0.95)),
    ];
    for handle in CropHandle::ALL.into_iter().filter(|h| h.visible(aspect)) {
        let shape = handle_shape(crop, handle);
        let shadow = RoundedRect::from_rect(
            shape.rect().inflate(0.75, 0.75) + Vec2::new(0.0, 0.5),
            shape.radii().top_left + 0.75,
        );
        let path = shape.to_path(0.05);
        out.push((shadow.to_path(0.05), black(0.22)));
        out.push((path.clone(), white(1.0)));
        out.push((outline(&path, HANDLE_BORDER), black(0.18)));
    }
    out
}

pub fn paint(shapes: &[(BezPath, Hsla)], origin: gpui::Point<Pixels>, window: &mut Window) {
    let to_window = Affine::translate((f64::from(origin.x), f64::from(origin.y)));
    let options = FillOptions::default().with_fill_rule(FillRule::NonZero);
    for (shape, color) in shapes {
        let mut path = PathBuilder::fill().with_style(PathStyle::Fill(options));
        add_to_path(&mut path, shape.elements(), to_window);
        if let Ok(path) = path.build() {
            window.paint_path(path, *color);
        }
    }
}
