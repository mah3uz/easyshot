use crate::error::ComposeError;
use es_anno::draw::{DrawItem, DrawList};
use es_geom::{Affine, Rect};
use es_render::paint::{ClipShape, paint_draw_list};
use kurbo::Shape;
use tiny_skia::Pixmap;

pub(super) const MAX_SIDE: f64 = 4096.0;
/// The text shadow falls one unit and spreads over three of its 1.4-unit deviations.
const TEXT_SHADOW: f64 = 6.0;
const EDGE: f64 = 4.0;

pub(crate) struct Painted {
    pub pixels: Pixmap,
    pub origin: [f64; 2],
    pub scale: f64,
}

pub(super) fn paint(list: &DrawList, scale: f64) -> Result<Option<Painted>, ComposeError> {
    let Some(bounds) = bounds(&list.items) else {
        return Ok(None);
    };
    if !bounds.is_finite() {
        return Err(ComposeError::NotFinite);
    }
    let longest = bounds.width().max(bounds.height());
    let scale = scale.min((MAX_SIDE - 2.0 * EDGE - 2.0) / longest);
    let (x, y) = (
        (bounds.x0 * scale - EDGE).floor(),
        (bounds.y0 * scale - EDGE).floor(),
    );
    let width = (bounds.x1 * scale + EDGE).ceil() - x;
    let height = (bounds.y1 * scale + EDGE).ceil() - y;
    let (Some(mut pixels), Some(nothing)) =
        (Pixmap::new(width as u32, height as u32), Pixmap::new(1, 1))
    else {
        return Err(ComposeError::NotFinite);
    };
    let place = Affine::translate((-x, -y)) * Affine::scale(scale);
    let page = ClipShape::page(0.0, 0.0);
    paint_draw_list(list, &mut pixels, place, page, &nothing);
    Ok(Some(Painted {
        pixels,
        origin: [x, y],
        scale,
    }))
}

fn bounds(items: &[DrawItem]) -> Option<Rect> {
    let of = |item: &DrawItem| match item {
        DrawItem::Fill { path, .. } => Some(path.bounding_box()),
        DrawItem::Stroke { path, width, .. } | DrawItem::Highlighter { path, width, .. } => {
            Some(path.bounding_box().inflate(width / 2.0, width / 2.0))
        }
        DrawItem::Text {
            glyphs, underline, ..
        } => {
            let text = glyphs.bounding_box().inflate(TEXT_SHADOW, TEXT_SHADOW);
            Some(underline.iter().fold(text, |all, line| all.union(*line)))
        }
        DrawItem::Group {
            transform, items, ..
        } => Some(transform.transform_rect_bbox(bounds(items)?)),
        DrawItem::Redaction { .. } | DrawItem::Spotlight { .. } => None,
    };
    items.iter().filter_map(of).reduce(|a, b| a.union(b))
}
