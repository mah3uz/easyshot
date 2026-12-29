use super::drawing::Drawing;
use super::shot::{On, Planned, Shot};
use crate::Item;
use crate::strings::fl;
use crate::timeline::kinds::images::place::{LEAST_WIDTH, place_op, put_in, whole_of};
use crate::timeline::kinds::masks;
use es_anno::{BundledText, Handle, TextMeasure};
use es_geom::{Rect, Size};
use es_model::studio::{Annotation, EditDocument, ImagePiece, Mask, TitleCard, UnitRect};
use es_model::{AnnoShape, ShapeKind};
use es_studio::image_frames;
use es_studio::ops::{AnnotationSet, MaskSet, Op, TitleCardSet};
use gpui::{CursorStyle, Modifiers, Pixels, Point};
use std::sync::Arc;

pub(super) const SNAP: f64 = 8.;
const LEAST_MASK: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stays {
    Whole,
    Middle,
}

pub(super) struct Rectangle {
    pub keeps_shape: bool,
    pub stays: Stays,
    pub least: [f64; 2],
    pub set: Box<dyn Fn(UnitRect) -> Op>,
}

pub(super) enum Form {
    Rectangle(Rectangle),
    Drawing(Drawing),
    /// Over the whole frame, so only its words can be edited.
    Card(Drawing),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Place {
    Rect(UnitRect),
    Shape(Box<AnnoShape>),
}

pub(super) struct Placed {
    pub item: Item,
    pub on: On,
    pub rect: UnitRect,
    pub name: String,
    pub form: Form,
}

pub(super) fn has_any(doc: &EditDocument) -> bool {
    !doc.masks.is_empty()
        || !doc.annotations.is_empty()
        || !doc.images.is_empty()
        || !doc.title_cards.is_empty()
}

/// What is placed on the picture at `frame`, the lowest first.
pub(super) fn placed(doc: &EditDocument, planned: &Planned, frame: i64) -> Vec<Placed> {
    let is_now = |span| planned.map.spans_of(span).any(|s| s.contains(&frame));
    if let Some(words) = &planned.words
        && let Some(card) = doc.title_cards.iter().rfind(|card| is_now(card.span))
    {
        return vec![title_card(card, planned.frame(), words)];
    }
    let masks = doc.masks.iter().filter(|m| is_now(m.span)).map(mask);
    let annotations = doc.annotations.iter().filter(|a| is_now(a.span));
    let annotations = annotations.filter_map(|a| {
        let source = doc.source(a.span.source)?;
        let page = Size::new(source.width.into(), source.height.into());
        Some(annotation(a, page, planned.words.as_ref()?))
    });
    let is_seen = |image: &&ImagePiece| image_frames(doc.fps, image).contains(&frame);
    let images = doc.images.iter().filter(is_seen).map(|i| image(i, doc));
    masks.chain(annotations).chain(images).collect()
}

fn image(image: &ImagePiece, doc: &EditDocument) -> Placed {
    let id = image.id;
    Placed {
        item: Item::Image(id),
        on: On::Frame,
        rect: whole_of(image, doc),
        name: fl!("studio-image"),
        form: Form::Rectangle(Rectangle {
            keeps_shape: true,
            stays: Stays::Middle,
            least: [LEAST_WIDTH, 0.],
            set: Box::new(move |rect| place_op(id, put_in(rect))),
        }),
    }
}

pub(super) fn text_of(doc: &EditDocument, item: Item) -> Option<&str> {
    let props = match item {
        Item::Annotation(id) => {
            let annotation = doc.annotations.iter().find(|a| a.id == id)?;
            match &annotation.shape.kind {
                ShapeKind::Text(props) => props,
                _ => return None,
            }
        }
        Item::TitleCard(id) => &doc.title_cards.iter().find(|card| card.id == id)?.text,
        _ => return None,
    };
    Some(&props.text)
}

fn mask(mask: &Mask) -> Placed {
    let id = mask.id;
    Placed {
        item: Item::Mask(id),
        on: On::Video(mask.span.source),
        rect: mask.rect,
        name: masks::name(mask.effect),
        form: Form::Rectangle(Rectangle {
            keeps_shape: false,
            stays: Stays::Whole,
            least: [LEAST_MASK; 2],
            set: Box::new(move |rect| {
                let set = MaskSet {
                    rect: Some(rect),
                    ..MaskSet::new(id)
                };
                set.into()
            }),
        }),
    }
}

fn annotation(annotation: &Annotation, page: Size, words: &Arc<BundledText>) -> Placed {
    let drawing = Drawing::new(annotation.shape.clone(), page, words.clone());
    Placed {
        item: Item::Annotation(annotation.id),
        on: On::Video(annotation.span.source),
        rect: drawing.rect(),
        name: drawing.name(),
        form: Form::Drawing(drawing),
    }
}

fn title_card(card: &TitleCard, frame: Size, words: &Arc<BundledText>) -> Placed {
    let size = words.measure(&card.text);
    let (x, y) = (frame.width - size.width, frame.height - size.height);
    let shape = AnnoShape::new(x / 2., y / 2., ShapeKind::Text(card.text.clone()));
    let drawing = Drawing::new(shape, frame, words.clone());
    Placed {
        item: Item::TitleCard(card.id),
        on: On::Frame,
        rect: UnitRect::FULL,
        name: fl!("studio-title-card"),
        form: Form::Card(drawing),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Hold {
    By(Grip),
    End(Handle),
}

impl Hold {
    pub fn cursor(self, is_held: bool) -> CursorStyle {
        match self {
            Hold::By(grip) => grip.cursor(is_held),
            Hold::End(Handle::ArrowMiddle) => Grip::INSIDE.cursor(is_held),
            Hold::End(_) => CursorStyle::Crosshair,
        }
    }
}

pub(super) type Lines = [Option<f64>; 2];

#[derive(Clone, Copy)]
pub(super) struct Axis {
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

    pub fn snap(&self, within: f64) -> Option<f64> {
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

/// The two directions of a rectangle in the frame, with nothing that limits them.
pub(super) fn axes(rect: Rect, frame: Size, grip: Grip) -> [Axis; 2] {
    let axis = |from, to, side, frame| Axis {
        from,
        to,
        side,
        least: 0.,
        room: (f64::MIN, f64::MAX),
        frame,
    };
    [
        axis(rect.x0, rect.x1, grip.0, frame.width),
        axis(rect.y0, rect.y1, grip.1, frame.height),
    ]
}

pub(super) fn lines(axes: &[Axis; 2], grip: Grip) -> Lines {
    let is_held = |axis: &Axis| axis.side != 0 || grip == Grip::INSIDE;
    [&axes[0], &axes[1]].map(|axis| axis.line().filter(|_| is_held(axis)))
}

impl Placed {
    pub fn place(&self) -> Place {
        match &self.form {
            Form::Rectangle(_) => Place::Rect(self.rect),
            Form::Drawing(d) | Form::Card(d) => Place::Shape(Box::new(d.shape.clone())),
        }
    }

    pub fn put(&self, place: &Place) -> Option<Op> {
        Some(match (self.item, &self.form, place) {
            (_, Form::Rectangle(form), Place::Rect(rect)) => (form.set)(*rect),
            (Item::Annotation(id), _, Place::Shape(shape)) => AnnotationSet {
                shape: Some((&**shape).into()),
                ..AnnotationSet::new(id)
            }
            .into(),
            (Item::TitleCard(id), _, Place::Shape(shape)) => {
                let ShapeKind::Text(props) = &shape.kind else {
                    return None;
                };
                TitleCardSet {
                    text: Some(props.into()),
                    ..TitleCardSet::new(id)
                }
                .into()
            }
            _ => return None,
        })
    }

    pub fn words(&self) -> Option<&Drawing> {
        match &self.form {
            Form::Drawing(d) | Form::Card(d) => d.text().is_some().then_some(d),
            Form::Rectangle(_) => None,
        }
    }

    pub fn is_card(&self) -> bool {
        matches!(self.form, Form::Card(_))
    }

    pub fn ends(&self, shot: &Shot) -> Vec<(Handle, Point<Pixels>)> {
        match &self.form {
            Form::Drawing(d) => d.ends(shot),
            _ => Vec::new(),
        }
    }

    pub fn has_frame(&self) -> bool {
        match &self.form {
            Form::Rectangle(_) => true,
            Form::Drawing(d) => !d.shape.is_arrow(),
            Form::Card(_) => false,
        }
    }

    pub fn grips(&self) -> Vec<Grip> {
        let (sides, corners) = match &self.form {
            Form::Rectangle(form) => (!form.keeps_shape, true),
            Form::Drawing(d) => d.grips(),
            Form::Card(_) => (false, false),
        };
        let sides = Grip::SIDES.into_iter().filter(|_| sides);
        sides
            .chain(Grip::CORNERS.into_iter().filter(|_| corners))
            .collect()
    }

    /// Only asked for a point where the rectangle is.
    pub fn is_hit(&self, shot: &Shot, at: Point<Pixels>) -> bool {
        match &self.form {
            Form::Drawing(d) => d.is_hit(shot, at),
            _ => true,
        }
    }

    pub fn moved_by(&self, shot: &Shot, by: [f64; 2]) -> Place {
        match &self.form {
            Form::Rectangle(form) => Place::Rect(form.moved_by(shot, self.rect, by)),
            Form::Drawing(d) => Place::Shape(Box::new(d.moved_by(shot, by))),
            Form::Card(_) => self.place(),
        }
    }

    pub fn dragged(
        &self,
        shot: &Shot,
        hold: Hold,
        by: Point<Pixels>,
        keys: Modifiers,
    ) -> (Place, Lines) {
        match (&self.form, hold) {
            (Form::Rectangle(form), Hold::By(grip)) => {
                let (rect, lines) = form.dragged(shot, (self.rect, grip), by, !keys.alt);
                (Place::Rect(rect), lines)
            }
            (Form::Drawing(d), hold) => {
                let (shape, lines) = d.dragged(shot, hold, by, keys);
                (Place::Shape(Box::new(shape)), lines)
            }
            _ => (self.place(), Lines::default()),
        }
    }
}

impl Rectangle {
    fn axes(&self, shot: &Shot, start: UnitRect, grip: Grip) -> [Axis; 2] {
        let (rect, room) = (shot.in_frame(start), shot.in_frame(UnitRect::FULL));
        let [x, y] = axes(rect, shot.frame, grip);
        [
            Axis {
                least: self.least[0] * room.width(),
                room: (room.x0, room.x1),
                ..x
            },
            Axis {
                least: self.least[1] * room.height(),
                room: (room.y0, room.y1),
                ..y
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

    fn moved_by(&self, shot: &Shot, start: UnitRect, by: [f64; 2]) -> UnitRect {
        let [x, y] = self.axes(shot, start, Grip::INSIDE);
        let axes = [x.moved(by[0], self.stays), y.moved(by[1], self.stays)];
        self.rect_of(shot, axes)
    }

    fn dragged(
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
        let lines = if snaps {
            lines(&axes, grip)
        } else {
            Lines::default()
        };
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

    fn square(frame: (f64, f64), [x, y]: [f64; 2], side: f64) -> (Rectangle, UnitRect) {
        let id: MaskId = "mask_1".parse().unwrap();
        let rect = UnitRect {
            x: x / frame.0,
            y: y / frame.1,
            w: side / frame.0,
            h: side / frame.1,
        };
        let form = Rectangle {
            keeps_shape: true,
            stays: Stays::Middle,
            least: [0.05, 0.],
            set: Box::new(move |_| MaskSet::new(id).into()),
        };
        (form, rect)
    }

    fn drag(
        frame: (f64, f64),
        (form, start): &(Rectangle, UnitRect),
        grip: Grip,
        by: [f32; 2],
        snaps: bool,
    ) -> ([i64; 4], Lines) {
        let shot = shot(frame);
        let by = point(px(by[0]), px(by[1]));
        let (rect, lines) = form.dragged(&shot, (*start, grip), by, snaps);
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
