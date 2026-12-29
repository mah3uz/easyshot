use super::shot::{On, Shot};
use crate::Item;
use crate::strings::fl;
use crate::timeline::kinds::images::place::{LEAST_WIDTH, place_op, put_in, whole_of};
use es_geom::{Rect, Size};
use es_model::studio::{EditDocument, ImagePiece, Mask, MaskEffect, UnitRect};
use es_studio::ops::{MaskSet, Op};
use es_studio::{TimeMap, image_frames};
use gpui::{CursorStyle, Pixels, Point};

const SNAP: f64 = 8.;
const LEAST_MASK: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stays {
    Whole,
    Middle,
}

pub(super) struct Placed {
    pub item: Item,
    pub on: On,
    pub rect: UnitRect,
    pub keeps_shape: bool,
    pub stays: Stays,
    pub least: [f64; 2],
    pub name: String,
    pub set: Box<dyn Fn(UnitRect) -> Op>,
}

pub(super) fn has_any(doc: &EditDocument) -> bool {
    !doc.masks.is_empty() || !doc.images.is_empty()
}

pub(super) fn placed(doc: &EditDocument, map: &TimeMap, frame: i64) -> Vec<Placed> {
    let is_now = |mask: &&Mask| map.spans_of(mask.span).any(|s| s.contains(&frame));
    let masks = doc.masks.iter().filter(is_now).map(mask);
    let is_seen = |image: &&ImagePiece| image_frames(doc.fps, image).contains(&frame);
    let images = doc.images.iter().filter(is_seen);
    masks.chain(images.map(|i| image(i, doc))).collect()
}

fn image(image: &ImagePiece, doc: &EditDocument) -> Placed {
    let id = image.id;
    Placed {
        item: Item::Image(id),
        on: On::Frame,
        rect: whole_of(image, doc),
        keeps_shape: true,
        stays: Stays::Middle,
        least: [LEAST_WIDTH, 0.],
        name: fl!("studio-image"),
        set: Box::new(move |rect| place_op(id, put_in(rect))),
    }
}

fn mask(mask: &Mask) -> Placed {
    let id = mask.id;
    Placed {
        item: Item::Mask(id),
        on: On::Video(mask.span.source),
        rect: mask.rect,
        keeps_shape: false,
        stays: Stays::Whole,
        least: [LEAST_MASK; 2],
        name: match mask.effect {
            MaskEffect::Blur { .. } => fl!("studio-mask-blur"),
            MaskEffect::Pixelate { .. } => fl!("studio-mask-pixelate"),
            MaskEffect::Highlight { .. } => fl!("studio-mask-highlight"),
        },
        set: Box::new(move |rect| {
            let set = MaskSet {
                rect: Some(rect),
                ..MaskSet::new(id)
            };
            set.into()
        }),
    }
}

/// The edge that moves, across and down: -1 is the first, 1 the last, 0 neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Grip(pub i8, pub i8);

impl Grip {
    pub const INSIDE: Grip = Grip(0, 0);
    pub const CORNERS: [Grip; 4] = [Grip(-1, -1), Grip(1, -1), Grip(-1, 1), Grip(1, 1)];
    pub const SIDES: [Grip; 4] = [Grip(0, -1), Grip(-1, 0), Grip(1, 0), Grip(0, 1)];

    pub fn cursor(self, is_held: bool) -> CursorStyle {
        match self {
            Grip(0, 0) if is_held => CursorStyle::ClosedHand,
            Grip(0, 0) => CursorStyle::OpenHand,
            Grip(0, _) => CursorStyle::ResizeUpDown,
            Grip(_, 0) => CursorStyle::ResizeLeftRight,
            Grip(across, down) if across == down => CursorStyle::ResizeUpLeftDownRight,
            Grip(..) => CursorStyle::ResizeUpRightDownLeft,
        }
    }
}

pub(super) type Lines = [Option<f64>; 2];

#[derive(Clone, Copy)]
struct Axis {
    from: f64,
    to: f64,
    side: i8,
    least: f64,
    room: (f64, f64),
    frame: f64,
}

impl Axis {
    fn length(&self) -> f64 {
        self.to - self.from
    }

    fn targets(&self) -> [f64; 3] {
        [0., self.frame / 2., self.frame]
    }

    fn held(&self) -> Vec<(f64, f64)> {
        let edge = |at: f64| self.targets().map(|target| (at, target));
        match self.side {
            0 => {
                let middle = ((self.from + self.to) / 2., self.frame / 2.);
                let edges = [edge(self.from), edge(self.to)].concat();
                [&[middle][..], &edges].concat()
            }
            1.. => edge(self.to).to_vec(),
            _ => edge(self.from).to_vec(),
        }
    }

    fn snap(&self, within: f64) -> Option<f64> {
        let away = self.held().into_iter().map(|(at, target)| target - at);
        away.filter(|by| by.abs() <= within)
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
    }

    fn line(&self) -> Option<f64> {
        let on = |(at, target): &(f64, f64)| (at - target).abs() < 1e-6 * self.frame;
        self.held().into_iter().find(on).map(|(_, target)| target)
    }

    fn moved(mut self, by: f64, stays: Stays) -> Axis {
        let inset = match stays {
            Stays::Whole => 0.,
            Stays::Middle => self.length() / 2.,
        };
        let length = self.length();
        let last = self.room.1 + inset - length;
        self.from = (self.from + by).min(last).max(self.room.0 - inset);
        self.to = self.from + length;
        self
    }

    fn lengths(&self, stays: Stays) -> (f64, f64) {
        let reach = match stays {
            Stays::Whole => 1.,
            Stays::Middle => 2.,
        };
        let (behind, ahead) = match self.side {
            1.. => (self.room.0 - self.from, self.room.1 - self.from),
            _ => (self.to - self.room.1, self.to - self.room.0),
        };
        ((behind * reach).max(self.least), ahead * reach)
    }

    fn sized(mut self, length: f64) -> Axis {
        match self.side {
            1.. => self.to = self.from + length,
            _ => self.from = self.to - length,
        }
        self
    }

    fn stretched(self, by: f64, stays: Stays) -> Axis {
        if self.side == 0 {
            return self;
        }
        let (least, most) = self.lengths(stays);
        self.sized(
            (self.length() + by * f64::from(self.side))
                .max(least)
                .min(most),
        )
    }
}

impl Placed {
    fn axes(&self, shot: &Shot, start: UnitRect, grip: Grip) -> [Axis; 2] {
        let (rect, room) = (shot.in_frame(start), shot.in_frame(UnitRect::FULL));
        [
            Axis {
                from: rect.x0,
                to: rect.x1,
                side: grip.0,
                least: self.least[0] * room.width(),
                room: (room.x0, room.x1),
                frame: shot.frame.width,
            },
            Axis {
                from: rect.y0,
                to: rect.y1,
                side: grip.1,
                least: self.least[1] * room.height(),
                room: (room.y0, room.y1),
                frame: shot.frame.height,
            },
        ]
    }

    fn rect_of(&self, shot: &Shot, [x, y]: [Axis; 2]) -> UnitRect {
        let rect = shot.part_at(Rect::new(x.from, y.from, x.to, y.to));
        if self.stays == Stays::Middle {
            return rect;
        }
        // The way to the frame and back can end a hair outside, which the document refuses.
        let (x, y) = (rect.x.max(0.), rect.y.max(0.));
        let (w, h) = (rect.w.min(1. - x), rect.h.min(1. - y));
        UnitRect { x, y, w, h }
    }

    pub fn moved_by(&self, shot: &Shot, by: [f64; 2]) -> UnitRect {
        let [x, y] = self.axes(shot, self.rect, Grip::INSIDE);
        let axes = [x.moved(by[0], self.stays), y.moved(by[1], self.stays)];
        self.rect_of(shot, axes)
    }

    pub fn dragged(
        &self,
        shot: &Shot,
        (start, grip): (UnitRect, Grip),
        by: Point<Pixels>,
        snaps: bool,
    ) -> (UnitRect, Lines) {
        let scale = shot.scale();
        let by = [f64::from(by.x) / scale, f64::from(by.y) / scale];
        let within = if snaps { SNAP / scale } else { -1. };
        let axes = self.axes(shot, start, grip);
        let axes = if self.keeps_shape && grip != Grip::INSIDE {
            self.scaled(axes, by, within)
        } else {
            let go = |axis: Axis, by: f64| {
                let go = |by| match axis.side {
                    0 if grip == Grip::INSIDE => axis.moved(by, self.stays),
                    _ => axis.stretched(by, self.stays),
                };
                go(by + go(by).snap(within).unwrap_or(0.))
            };
            [go(axes[0], by[0]), go(axes[1], by[1])]
        };
        let line = |axis: &Axis| axis.line().filter(|_| snaps && is_held(axis, grip));
        let lines = [line(&axes[0]), line(&axes[1])];
        (self.rect_of(shot, axes), lines)
    }

    fn scaled(&self, axes: [Axis; 2], by: [f64; 2], within: f64) -> [Axis; 2] {
        let size = Size::new(axes[0].length(), axes[1].length());
        let wanted = |i: usize| axes[i].length() + by[i] * f64::from(axes[i].side);
        // The pointer is brought to the diagonal, so that both directions count.
        let along = wanted(0) * size.width + wanted(1) * size.height;
        let scale = along / (size.width.powi(2) + size.height.powi(2));
        let limits = axes.map(|axis| {
            let (least, most) = axis.lengths(self.stays);
            (least / axis.length(), most / axis.length())
        });
        let kept = |scale: f64| {
            let least = limits[0].0.max(limits[1].0);
            scale.max(least).min(limits[0].1.min(limits[1].1))
        };
        let sized = |scale: f64| axes.map(|axis| axis.sized(axis.length() * scale));
        let scale = kept(scale);
        let snapped = sized(scale).into_iter().zip(axes).filter_map(|(now, was)| {
            let by = now.snap(within)?;
            Some((by.abs(), by * f64::from(was.side) / was.length()))
        });
        let nearest = snapped.min_by(|a, b| a.0.total_cmp(&b.0));
        sized(kept(scale + nearest.map_or(0., |(_, more)| more)))
    }
}

fn is_held(axis: &Axis, grip: Grip) -> bool {
    axis.side != 0 || grip == Grip::INSIDE
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::MaskId;
    use gpui::{Bounds, point, px, size};

    const WIDE: (f64, f64) = (1920., 1080.);
    const TALL: (f64, f64) = (1080., 1920.);
    const BOTTOM_RIGHT: Grip = Grip(1, 1);

    fn shot((width, height): (f64, f64)) -> Shot {
        let on_screen = size(px(width as f32 / 2.), px(height as f32 / 2.));
        Shot {
            picture: Bounds::new(point(px(100.), px(50.)), on_screen),
            frame: Size::new(width, height),
            place: Rect::new(0., 0., width, height),
            part: UnitRect::FULL,
        }
    }

    fn square(frame: (f64, f64), [x, y]: [f64; 2], side: f64) -> Placed {
        let id: MaskId = "mask_1".parse().unwrap();
        Placed {
            item: Item::Mask(id),
            on: On::Frame,
            rect: UnitRect {
                x: x / frame.0,
                y: y / frame.1,
                w: side / frame.0,
                h: side / frame.1,
            },
            keeps_shape: true,
            stays: Stays::Middle,
            least: [0.05, 0.],
            name: "Square".into(),
            set: Box::new(move |_| MaskSet::new(id).into()),
        }
    }

    fn drag(
        frame: (f64, f64),
        placed: &Placed,
        grip: Grip,
        by: [f32; 2],
        snaps: bool,
    ) -> ([i64; 4], Lines) {
        let shot = shot(frame);
        let by = point(px(by[0]), px(by[1]));
        let (rect, lines) = placed.dragged(&shot, (placed.rect, grip), by, snaps);
        let r = shot.in_frame(rect);
        let whole = |v: f64| v.round() as i64;
        ([r.x0, r.y0, r.x1, r.y1].map(whole), lines)
    }

    #[test]
    fn what_is_placed_on_the_whole_frame_moves_and_keeps_its_shape() {
        for frame in [WIDE, TALL] {
            let placed = square(frame, [200., 300.], 400.);
            let (rect, _) = drag(frame, &placed, Grip::INSIDE, [30., -40.], false);
            assert_eq!(rect, [260, 220, 660, 620], "moved in {frame:?}");
            let (rect, _) = drag(frame, &placed, BOTTOM_RIGHT, [50., 50.], false);
            assert_eq!(rect, [200, 300, 700, 800], "larger in {frame:?}");
            let (rect, _) = drag(frame, &placed, BOTTOM_RIGHT, [100., 0.], false);
            assert_eq!(rect, [200, 300, 700, 800], "one way only, in {frame:?}");
            let (rect, _) = drag(frame, &placed, Grip(-1, -1), [50., 50.], false);
            assert_eq!(
                rect,
                [300, 400, 600, 700],
                "from the other end, in {frame:?}"
            );
        }
    }

    #[test]
    fn what_is_placed_can_leave_the_frame_but_not_its_middle() {
        let placed = square(WIDE, [200., 300.], 400.);
        let (rect, _) = drag(WIDE, &placed, Grip::INSIDE, [-900., -900.], false);
        assert_eq!(rect, [-200, -200, 200, 200]);
        let beyond = square(WIDE, [1700., 300.], 400.);
        let (rect, _) = drag(WIDE, &beyond, BOTTOM_RIGHT, [500., 500.], false);
        assert_eq!(rect, [1700, 300, 2140, 740], "its middle is on the edge");
    }

    #[test]
    fn a_placed_corner_stops_at_the_least_size() {
        let placed = square(WIDE, [200., 300.], 400.);
        let (rect, _) = drag(WIDE, &placed, BOTTOM_RIGHT, [-900., -900.], false);
        assert_eq!(rect, [200, 300, 296, 396]);
    }

    #[test]
    fn a_placed_corner_snaps_with_its_shape_kept() {
        let placed = square(WIDE, [500., 300.], 400.);
        let (rect, lines) = drag(WIDE, &placed, BOTTOM_RIGHT, [27., 27.], true);
        assert_eq!(rect, [500, 300, 960, 760]);
        assert_eq!(lines, [Some(960.), None]);
        let (rect, lines) = drag(WIDE, &placed, BOTTOM_RIGHT, [27., 27.], false);
        assert_eq!((rect, lines), ([500, 300, 954, 754], [None, None]));
    }
}
