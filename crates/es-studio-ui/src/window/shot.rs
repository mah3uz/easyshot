use es_anno::{BundledText, Viewport};
use es_engine::player::Records;
use es_geom::{Point, Rect, Size};
use es_model::studio::{EditDocument, SourceId, UnitRect};
use es_studio::{Planner, TimeMap, frame_size};
use gpui::{Bounds, Pixels, point};
use std::path::Path;
use std::sync::Arc;

pub(crate) const SHORT_SIDE: u32 = 1080;

pub(crate) fn text_scale(page: Size) -> f64 {
    page.width.min(page.height) / f64::from(SHORT_SIDE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum On {
    Frame,
    Video(SourceId),
}

pub(super) struct Planned {
    pub document: Arc<EditDocument>,
    pub map: TimeMap,
    pub words: Option<Arc<BundledText>>,
    planner: Planner,
    size: (u32, u32),
}

/// Where the frame, or the video in it, is on screen. `place` is in the pixels of the frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shot {
    pub picture: Bounds<Pixels>,
    pub frame: Size,
    pub place: Rect,
    pub part: UnitRect,
}

pub(crate) fn part_at(bounds: Bounds<Pixels>, at: gpui::Point<Pixels>) -> [f64; 2] {
    let from = at - bounds.origin;
    let across = f64::from(from.x / bounds.size.width).clamp(0., 1.);
    let down = f64::from(from.y / bounds.size.height).clamp(0., 1.);
    [across, down]
}

impl Planned {
    pub fn new(
        document: Arc<EditDocument>,
        records: &Records,
        folder: &Path,
        words: Option<Arc<BundledText>>,
        reads_words: bool,
    ) -> Self {
        let size = frame_size(&document, SHORT_SIDE);
        let reads_words =
            reads_words || !document.annotations.is_empty() || !document.title_cards.is_empty();
        Planned {
            planner: Planner::new(&document, &records.borrowed(), size, folder),
            map: TimeMap::new(&document),
            words: words.or_else(|| reads_words.then(|| Arc::new(BundledText::installed()))),
            document,
            size,
        }
    }

    pub fn frame(&self) -> Size {
        Size::new(self.size.0.into(), self.size.1.into())
    }

    pub fn shot(&self, frame: i64, on: On, picture: Bounds<Pixels>) -> Option<Shot> {
        let size = self.frame();
        let (place, part) = match on {
            On::Frame => (size.to_rect(), UnitRect::FULL),
            On::Video(source) => {
                let plan = self.planner.plan(frame);
                let layer = plan.screen.first().filter(|l| l.source == source)?;
                (layer.place, layer.crop)
            }
        };
        Some(Shot {
            picture,
            frame: size,
            place,
            part,
        })
    }
}

pub(crate) fn part_seen(
    document: &EditDocument,
    records: &Records,
    folder: &Path,
    frame: i64,
) -> Option<UnitRect> {
    let size = frame_size(document, SHORT_SIDE);
    let plan = Planner::new(document, &records.borrowed(), size, folder).plan(frame);
    plan.screen.first().map(|layer| layer.crop)
}

impl Shot {
    pub fn scale(&self) -> f64 {
        f64::from(self.picture.size.width) / self.frame.width
    }

    pub fn bounds(&self, r: Rect) -> Bounds<Pixels> {
        let corner = |x: f64, y: f64| {
            let across = (x / self.frame.width) as f32;
            let down = (y / self.frame.height) as f32;
            let size = self.picture.size;
            self.picture.origin + point(size.width * across, size.height * down)
        };
        Bounds::from_corners(corner(r.x0, r.y0), corner(r.x1, r.y1))
    }

    pub fn clip(&self) -> Bounds<Pixels> {
        self.bounds(self.place)
    }

    pub fn seen(&self) -> Bounds<Pixels> {
        self.clip().intersect(&self.picture)
    }

    pub fn in_seen(&self, at: gpui::Point<Pixels>) -> [f64; 2] {
        let seen = self.seen();
        self.in_clip(at.max(&seen.origin).min(&seen.bottom_right()))
    }

    pub fn in_frame(&self, r: UnitRect) -> Rect {
        let (place, part) = (self.place, self.part);
        let x = |x: f64| place.x0 + (x - part.x) / part.w * place.width();
        let y = |y: f64| place.y0 + (y - part.y) / part.h * place.height();
        Rect::new(x(r.x), y(r.y), x(r.x + r.w), y(r.y + r.h))
    }

    pub fn part_at(&self, r: Rect) -> UnitRect {
        let (place, part) = (self.place, self.part);
        let (across, down) = (part.w / place.width(), part.h / place.height());
        UnitRect {
            x: part.x + (r.x0 - place.x0) * across,
            y: part.y + (r.y0 - place.y0) * down,
            w: r.width() * across,
            h: r.height() * down,
        }
    }

    /// `page` is the size of the frame or of the video, in the units of what is drawn on it.
    pub fn view(&self, page: Size) -> Viewport {
        let origin = self.on_screen([0., 0.]);
        Viewport {
            origin: Point::new(origin.x.into(), origin.y.into()),
            scale: self.scale() * self.place.width() / (self.part.w * page.width),
            image_size: page,
        }
    }

    pub fn on_screen(&self, [x, y]: [f64; 2]) -> gpui::Point<Pixels> {
        self.bounds(self.in_frame(UnitRect { x, y, w: 0., h: 0. }))
            .origin
    }

    pub fn in_clip(&self, at: gpui::Point<Pixels>) -> [f64; 2] {
        let [across, down] = part_at(self.clip(), at);
        [
            self.part.x + across * self.part.w,
            self.part.y + down * self.part.h,
        ]
    }

    pub fn shows(&self, [x, y]: [f64; 2]) -> bool {
        let part = self.part;
        (part.x..=part.x + part.w).contains(&x) && (part.y..=part.y + part.h).contains(&y)
    }
}
