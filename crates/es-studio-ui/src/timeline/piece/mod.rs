pub mod bar;
pub mod fades;
pub mod look;

use super::Timeline;
use super::edit::Tool;
use super::gesture::Gesture;
use super::kinds::{At, PieceKind};
use crate::{Item, StudioSession};
use bar::{Dragging, Grip};
use es_engine::player::Seek;
use es_studio::ops::{Batch, Op};
use gpui::{ClickEvent, Context, FocusHandle, Pixels, Point, Window, point};
use std::ops::Range;

/// In the slowest clip four frames show one moment.
const FRAMES_TO_A_NEW_MOMENT: i64 = 4;

/// One thing to select on the timeline, and every stretch of frames where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub item: Item,
    pub places: Vec<Range<i64>>,
}

impl Piece {
    pub fn is_at(&self, frame: i64) -> bool {
        self.places.iter().any(|p| p.contains(&frame))
    }

    pub fn first_frame(&self) -> i64 {
        self.places.first().map_or(0, |p| p.start)
    }

    pub fn is_in(&self, view: &Range<i64>) -> bool {
        let mut places = self.places.iter();
        places.any(|p| p.start < view.end && p.end > view.start)
    }
}

/// What the timeline keeps for a kind: Tab stops once on each of its tracks.
pub struct Stop {
    pub focus: FocusHandle,
    pub current: Option<Item>,
    pub before: Vec<Item>,
    pub pieces: Vec<Piece>,
}

impl Stop {
    pub fn new(cx: &gpui::App) -> Stop {
        Stop {
            focus: cx.focus_handle().tab_stop(true),
            current: None,
            before: Vec::new(),
            pieces: Vec::new(),
        }
    }
}

/// A run of presses is one step, and each press replaces the one before it.
pub struct Nudged {
    was: Item,
    now: Item,
    rev: u64,
}

impl Timeline {
    pub(crate) fn pieces(&self, kind: PieceKind) -> &[Piece] {
        &self.stops[kind as usize].pieces
    }

    pub(crate) fn piece(&self, item: Item) -> Option<&Piece> {
        let mut pieces = self.pieces(PieceKind::of(item)?).iter();
        pieces.find(|p| p.item == item)
    }

    pub fn piece_place(&self, item: Item, frame: i64, cx: &gpui::App) -> Option<Point<Pixels>> {
        let row = self.row_of(item)?;
        Some(point(self.place(frame).x, self.middle_of(row, cx)?))
    }

    pub(crate) fn focus_of(&self, kind: PieceKind) -> &FocusHandle {
        &self.stops[kind as usize].focus
    }

    pub(crate) fn set_current(&mut self, item: Item) {
        if let Some(kind) = PieceKind::of(item) {
            let stop = &mut self.stops[kind as usize];
            let was = stop.current.replace(item).filter(|was| *was != item);
            stop.before.retain(|i| *i != item && Some(*i) != was);
            stop.before.extend(was);
        }
    }

    pub(crate) fn focus_piece(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        self.set_current(item);
        if let Some(kind) = PieceKind::of(item) {
            self.take_focus(&self.focus_of(kind).clone(), window, cx);
        }
    }

    /// The one piece of a kind that Tab reaches: one out of view has no element to focus.
    pub(crate) fn stop(&self, kind: PieceKind) -> Option<Item> {
        let (view, current) = (self.scale.visible(), self.stops[kind as usize].current);
        let mut shown = self.pieces(kind).iter().filter(|p| p.is_in(&view));
        let current = shown.clone().find(|p| Some(p.item) == current);
        current.or_else(|| shown.next()).map(|p| p.item)
    }

    pub(crate) fn focused_kind(&self, window: &Window) -> Option<PieceKind> {
        let mut kinds = PieceKind::ALL.into_iter();
        kinds.find(|kind| self.focus_of(*kind).is_focused(window))
    }

    pub fn focused_piece(&self, window: &Window) -> Option<Item> {
        self.stop(self.focused_kind(window)?)
    }

    pub(crate) fn focus_next_piece(&mut self, kind: PieceKind, by: isize, cx: &mut Context<Self>) {
        let next = self.stop(kind).and_then(|stop| {
            let track = self.track_with(kind, stop)?;
            let at = track.iter().position(|p| p.item == stop)?;
            track.get(at.checked_add_signed(by)?)
        });
        if let Some((item, first)) = next.map(|p| (p.item, p.first_frame())) {
            self.set_current(item);
            self.scale.bring(first);
            self.bring_row_of(item, cx);
            self.redraw(cx);
        }
    }

    pub(crate) fn piece_after(&self, kind: PieceKind, gone: &[Item]) -> Option<Item> {
        let (pieces, current) = (self.pieces(kind), self.stops[kind as usize].current);
        let is_kept = |p: &&Piece| !gone.contains(&p.item);
        let at = pieces.iter().position(|p| Some(p.item) == current);
        let (before, after) = pieces.split_at(at.unwrap_or(0));
        let next = after.iter().find(is_kept);
        next.or(before.iter().rev().find(is_kept)).map(|p| p.item)
    }

    pub(crate) fn selected(&self, kind: PieceKind, cx: &gpui::App) -> Vec<Item> {
        let selection = self.session.read(cx).selection();
        let mine = selection.iter().copied();
        let mine = mine.filter(|item| PieceKind::of(*item) == Some(kind));
        mine.filter(|item| !kind.parts().goes_along(*item, selection))
            .collect()
    }

    pub(crate) fn seek(&self, frame: i64, cx: &mut Context<Self>) {
        self.playback
            .update(cx, |p, cx| p.seek(frame, Seek::Exact, cx));
    }

    pub(crate) fn go_to(&mut self, item: Item, place: usize, cx: &mut Context<Self>) {
        if let Some(to) = self.best_seen((item, place)) {
            self.scale.bring(to);
            self.seek(to, cx);
            self.redraw(cx);
        }
    }

    pub(crate) fn best_seen(&self, at: At) -> Option<i64> {
        PieceKind::of(at.0)?.parts().best_seen(self, at)
    }

    pub(crate) fn enter(&mut self, item: Item, place: usize, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // After the timeline has been told of an edit just made.
        cx.defer(move |cx| {
            let _ = this.update(cx, |this, cx| {
                let frame = this.playback.read(cx).frame();
                let piece = this.piece(item).filter(|p| !p.is_at(frame));
                if let Some(to) = piece.and_then(|_| this.best_seen((item, place))) {
                    this.seek(to, cx);
                }
            });
        });
    }

    pub(crate) fn press_piece(
        &mut self,
        (item, place): At,
        grip: Grip,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let can_move = self.tool(cx) != Tool::Split && self.can_edit(cx);
        // Cutting clips with the split tool leaves the keyboard where it is.
        if can_move || !matches!(item, Item::Clip(_)) {
            self.focus_piece(item, window, cx);
        }
        if can_move {
            self.gesture = Some(Gesture::Pressed {
                item,
                place,
                grip,
                x,
            });
        }
    }

    pub(crate) fn click_piece(
        &mut self,
        (item, place): At,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = PieceKind::of(item) else {
            return;
        };
        let at = event.mouse_position();
        if let Some(at) = at.filter(|_| self.tool(cx) == Tool::Split) {
            let frame = self.split_place(at.x, event.modifiers());
            kind.parts().split(self, &[item], frame, cx);
            return;
        }
        self.focus_piece(item, window, cx);
        self.choose(item, event, cx);
        let is_chosen = self.session.read(cx).selection().contains(&item);
        if is_chosen && kind.parts().brings_the_playhead() {
            self.enter(item, place, cx);
        }
        if is_chosen && (at.is_none() || event.click_count() > 1) {
            kind.parts().open(self, (item, place), window, cx);
        }
        self.redraw(cx);
    }

    pub(crate) fn add_piece(
        &mut self,
        kind: PieceKind,
        label: String,
        op: Op,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Item> {
        if !self.change_all(label, vec![op], cx) {
            return None;
        }
        let document = self.session.read(cx).document();
        let item = document.and_then(|doc| kind.parts().newest(doc));
        if let Some(item) = item {
            self.focus_piece(item, window, cx);
            self.session.update(cx, |s, cx| s.select([item], cx));
            self.bring_later(item, cx);
            self.enter(item, 0, cx);
        }
        self.redraw(cx);
        item
    }

    pub(crate) fn duplicate(&mut self, at: At, cx: &mut Context<Self>) {
        let Some(parts) = PieceKind::of(at.0).map(PieceKind::parts) else {
            return;
        };
        let Some((label, ops)) = parts.copy(self, at, cx) else {
            return;
        };
        if !self.change_all(label, ops, cx) {
            return;
        }
        let document = self.session.read(cx).document();
        if let Some(copy) = document.and_then(|doc| parts.newest(doc)) {
            self.now_chosen(vec![copy], cx);
            self.bring_later(copy, cx);
            if parts.brings_the_playhead() {
                self.enter(copy, 0, cx);
            }
        }
    }

    pub(crate) fn bring_later(&mut self, item: Item, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // After the timeline has been told of an edit just made.
        cx.defer(move |cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(first) = this.piece(item).map(Piece::first_frame) {
                    this.scale.bring(first);
                    this.bring_row_of(item, cx);
                    this.redraw(cx);
                }
            });
        });
    }

    pub(crate) fn drop_piece(&mut self, dragging: &Dragging, cx: &mut Context<Self>) {
        let (item, held) = (dragging.item, &dragging.held);
        let Some(kind) = PieceKind::of(item) else {
            return;
        };
        let moved = kind
            .parts()
            .moved(self, (item, item), held, &dragging.frames);
        if let Some((label, ops)) = moved
            && self.change_all(label, ops, cx)
        {
            self.settle((item, item), true, cx);
        }
        if kind.parts().brings_the_playhead() {
            self.enter(item, 0, cx);
        }
    }

    pub(crate) fn nudge(&mut self, kind: PieceKind, by: isize, cx: &mut Context<Self>) {
        let Some(item) = self.stop(kind).filter(|_| self.can_edit(cx)) else {
            return;
        };
        self.set_current(item);
        let Some(held) = kind.parts().hold(self, (item, 0), Grip::Body, cx) else {
            return;
        };
        let rev = |s: &StudioSession| s.document().map(|doc| doc.rev);
        let now = rev(self.session.read(cx));
        let run = self.nudged.as_ref();
        let run = run.filter(|n| n.now == item && Some(n.rev) == now);
        let (was, goes_on) = (run.map_or(item, |n| n.was), run.is_some());
        let mut steps = (1..=FRAMES_TO_A_NEW_MOMENT).map(|n| held.moved(n * by as i64).0);
        let moved = steps.find_map(|to| {
            let moved = kind.parts().moved(self, (item, was), &held, &to)?;
            Some((moved, to.start))
        });
        let Some(((label, ops), first)) = moved else {
            return;
        };
        let batch = Batch {
            label: Some(label),
            ..Batch::new(ops)
        };
        self.nudged = None;
        self.refused = None;
        let is_selected = self.session.read(cx).selection().contains(&item);
        let done = self.session.update(cx, |session, cx| {
            if !goes_on {
                session.end_drag();
            }
            session.drag(&batch, cx).map(drop)
        });
        if let Err(error) = done {
            return self.refuse(error.to_string().into(), cx);
        }
        let now = self.settle((item, was), is_selected, cx);
        let rev = rev(self.session.read(cx));
        self.nudged = rev.map(|rev| Nudged { was, now, rev });
        self.scale.bring(first);
        self.redraw(cx);
    }

    fn settle(
        &mut self,
        (item, was): (Item, Item),
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> Item {
        let parts = PieceKind::of(item).map(PieceKind::parts);
        let Some(now) = parts.and_then(|parts| parts.became(self, (item, was), cx)) else {
            return item;
        };
        self.set_current(now);
        if is_selected {
            self.session.update(cx, |s, cx| s.select([now], cx));
        }
        now
    }
}
