use crate::Item;
use crate::timeline::Timeline;
use crate::timeline::gesture::Gesture;
use crate::timeline::kinds::{At, PieceKind};
use crate::timeline::scale::Scale;
use crate::window::clock;
use es_engine::player::Seek;
use gpui::{Context, Modifiers, Pixels};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    Edge(Edge),
    Body,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub from: Range<i64>,
    pub grip: Grip,
    keeps_its_end: bool,
    room: Range<i64>,
    least: i64,
}

impl Held {
    pub fn new(from: Range<i64>, grip: Grip, room: Range<i64>, least: i64) -> Held {
        Held {
            room: room.start.min(from.start)..room.end.max(from.end),
            least: least.min(from.end - from.start),
            from,
            grip,
            keeps_its_end: false,
        }
    }

    /// For a piece that goes on to a fixed place however late it starts.
    pub fn with_its_end_kept(self) -> Held {
        Held {
            keeps_its_end: true,
            ..self
        }
    }

    pub fn moved(&self, by: i64) -> (Range<i64>, bool) {
        let Range { start, end } = self.from;
        let (most, room) = (end - start, &self.room);
        let (wanted, first, last) = match self.grip {
            Grip::Body if !self.keeps_its_end => (start + by, room.start, room.end - most),
            Grip::Body | Grip::Edge(Edge::Start) => (start + by, room.start, end - self.least),
            Grip::Edge(Edge::End) => (end + by, start + self.least, room.end),
        };
        let at = wanted.clamp(first, last);
        let frames = match self.grip {
            Grip::Body if !self.keeps_its_end => at..at + most,
            Grip::Body | Grip::Edge(Edge::Start) => at..end,
            Grip::Edge(Edge::End) => start..at,
        };
        (frames, at != wanted)
    }

    fn edge(&self, frames: &Range<i64>) -> i64 {
        match self.grip {
            Grip::Edge(Edge::End) => frames.end,
            _ => frames.start,
        }
    }
}

pub fn change(frames: i64, time: impl Fn(i64) -> String) -> String {
    let sign = match frames {
        0 => "",
        1.. => "+",
        _ => "\u{2212}",
    };
    format!("{sign}{}", time(frames.abs()))
}

pub struct Dragging {
    pub item: Item,
    pub held: Held,
    pub frames: Range<i64>,
    pub is_stopped: bool,
    pub playhead: i64,
    grab: f64,
    targets: Vec<i64>,
}

impl Dragging {
    pub fn edge(&self) -> i64 {
        self.held.edge(&self.frames)
    }

    fn by(&self, scale: &Scale, x: f64, is_snapping: bool) -> i64 {
        let Range { start, end } = self.held.from;
        let from = self.held.edge(&self.held.from);
        let x = x - self.grab;
        let other = match self.held.grip {
            Grip::Body if !self.held.keeps_its_end => Some(end),
            _ => None,
        };
        let targets = || self.targets.iter().copied().filter(|_| is_snapping);
        let near = |edge: i64, x: f64| {
            let to = scale.caught(x, targets())?;
            Some(((scale.x(to as f64) - x).abs(), to - edge))
        };
        let along = (end - start) as f64 * scale.per_frame();
        let caught = [near(from, x), other.and_then(|end| near(end, x + along))];
        let nearest = caught
            .into_iter()
            .flatten()
            .min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map_or_else(|| scale.frame(x).round() as i64 - from, |(_, by)| by)
    }
}

impl Timeline {
    pub(crate) fn dragging(&self) -> Option<&Dragging> {
        match &self.gesture {
            Some(Gesture::Dragging(dragging)) => Some(dragging),
            _ => None,
        }
    }

    pub(crate) fn start_bar(
        &mut self,
        at: At,
        grip: Grip,
        pressed: Pixels,
        cx: &mut Context<Self>,
    ) -> Option<Dragging> {
        let item = at.0;
        let kind = PieceKind::of(item)?;
        self.set_current(item);
        let held = kind.parts().hold(self, at, grip, cx)?;
        let playhead = self.playback.read(cx).frame();
        let from = held.edge(&held.from);
        let clips = self.map.clips().iter().map(|c| c.first_frame);
        let others = self.pieces(kind).iter().filter(|p| p.item != item);
        let others = others.flat_map(|p| &p.places);
        let targets = clips
            .chain([self.map.frames(), playhead, from])
            .chain(self.points.frames())
            .chain(others.flat_map(|p| [p.start, p.end]));
        Some(Dragging {
            item,
            frames: held.from.clone(),
            is_stopped: false,
            playhead,
            grab: self.across(pressed) - self.scale.x(from as f64),
            targets: targets.collect(),
            held,
        })
    }

    pub(crate) fn bar_to(
        &mut self,
        dragging: &mut Dragging,
        x: Pixels,
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let by = dragging.by(&self.scale, self.across(x), self.is_snapping(keys));
        (dragging.frames, dragging.is_stopped) = dragging.held.moved(by);
        let is_end = dragging.held.grip == Grip::Edge(Edge::End);
        let shown = dragging.edge() - i64::from(is_end);
        self.playback.update(cx, |p, cx| p.drag_to(shown, cx));
        self.redraw(cx);
    }

    pub(crate) fn end_bar(&mut self, dragging: &Dragging, keep: bool, cx: &mut Context<Self>) {
        let playhead = dragging.playhead;
        self.playback.update(cx, |p, cx| {
            p.end_drag(cx);
            p.seek(playhead, Seek::Exact, cx);
        });
        if keep {
            self.drop_piece(dragging, cx);
        }
        self.redraw(cx);
    }

    pub fn bar_label(&self) -> Option<(String, String)> {
        let dragging = self.dragging()?;
        let time = |frames: i64| clock(self.map.fps().frame_start(frames));
        let length = |frames: &Range<i64>| frames.end - frames.start;
        let now = length(&dragging.frames);
        let first = match dragging.held.grip {
            Grip::Body => time(dragging.frames.start),
            Grip::Edge(_) => change(now - length(&dragging.held.from), time),
        };
        Some((first, time(now)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::IdCounter;

    const START: Grip = Grip::Edge(Edge::Start);
    const END: Grip = Grip::Edge(Edge::End);

    fn held(grip: Grip) -> Held {
        Held::new(100..160, grip, 40..200, 15)
    }

    #[test]
    fn a_bar_stops_at_its_room_and_keeps_its_length() {
        let bar = held(Grip::Body);
        assert_eq!(bar.moved(-30), (70..130, false));
        assert_eq!(bar.moved(-60), (40..100, false), "touching is allowed");
        assert_eq!(bar.moved(-61), (40..100, true));
        assert_eq!(bar.moved(999), (140..200, true));
        let to_the_end = bar.with_its_end_kept();
        assert_eq!(to_the_end.moved(-30), (70..160, false));
        assert_eq!(to_the_end.moved(999), (145..160, true));
    }

    #[test]
    fn an_edge_stops_at_the_room_and_at_the_shortest_length() {
        assert_eq!(held(START).moved(-999), (40..160, true));
        assert_eq!(held(START).moved(999), (145..160, true));
        assert_eq!(held(END).moved(999), (100..200, true));
        assert_eq!(held(END).moved(-999), (100..115, true));
        assert_eq!(held(END).moved(10), (100..170, false));
    }

    #[test]
    fn a_bar_past_its_limits_stays_where_it_is() {
        let long = Held::new(100..260, Grip::Body, 120..200, 15);
        assert_eq!(long.moved(5).0, 100..260);
        let short = Held::new(100..104, END, 0..200, 15);
        assert_eq!(short.moved(-3), (100..104, true));
        assert_eq!(short.moved(3), (100..107, false));
    }

    #[test]
    fn either_end_of_a_moved_bar_is_caught_and_the_nearer_one_wins() {
        let mut scale = Scale::default();
        scale.set_width(1000.);
        scale.set_frames(300);
        scale.zoom_to(3., 0.);
        let mut dragging = Dragging {
            item: Item::Zoom(IdCounter::default().mint()),
            held: held(Grip::Body),
            frames: 100..160,
            is_stopped: false,
            playhead: 0,
            grab: 10.,
            targets: vec![90, 170],
        };
        let at = |d: &Dragging, start: f64, snaps| d.by(&scale, scale.x(start) + 10., snaps);
        assert_eq!(at(&dragging, 109., true), 10, "its end");
        assert_eq!(at(&dragging, 91., true), -10, "its start");
        assert_eq!(at(&dragging, 91., false), -9);
        dragging.targets = vec![110, 171];
        assert_eq!(at(&dragging, 110.4, true), 10);
        dragging.held.grip = START;
        dragging.targets = vec![170];
        assert_eq!(at(&dragging, 109., true), 9, "only the edge that is held");
    }
}
