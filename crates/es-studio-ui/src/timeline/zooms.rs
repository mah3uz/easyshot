use super::Timeline;
use super::bar::{Dragging, Held};
use super::gesture::{Gesture, Grip};
use super::rows::RULER;
use super::stretch::{self, Stretch, stretches};
use super::trim::Edge;
use crate::Item;
use crate::strings::fl;
use es_engine::player::Seek;
use es_model::studio::{EditDocument, FrameRate, SourceSpan, Ticks, ZoomCue, ZoomId};
use es_studio::TimeMap;
use es_studio::ops::{Batch, Op, ZoomAdd, ZoomMove, ZoomRemove, ZoomSet};
use gpui::{ClickEvent, Context, Pixels, Point, Window, point, px};
use std::ops::Range;

const LENGTH: Ticks = Ticks(2 * Ticks::PER_SECOND);
/// A shorter one ends before the picture has moved in.
const LEAST: Ticks = Ticks::from_millis(500);
/// In the slowest clip four frames show one moment.
const FRAMES_TO_A_NEW_MOMENT: i64 = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Zoomed {
    pub cue: ZoomCue,
    source_length: Ticks,
    pub stretches: Vec<Stretch>,
}

impl Zoomed {
    fn first_frame(&self) -> i64 {
        self.stretches.first().map_or(0, |s| s.frames.start)
    }

    fn is_at(&self, frame: i64) -> bool {
        self.stretches.iter().any(|s| s.frames.contains(&frame))
    }

    pub fn has_edge(&self, stretch: &Stretch, edge: Edge) -> bool {
        self.stretches.iter().all(|s| match edge {
            Edge::Start => stretch.span.start <= s.span.start,
            Edge::End => stretch.span.end >= s.span.end,
        })
    }
}

pub fn zooms(doc: &EditDocument, map: &TimeMap) -> Vec<Zoomed> {
    let cues = doc.zoom.cues.iter();
    let mut zooms: Vec<Zoomed> = cues
        .map(|cue| Zoomed {
            cue: cue.clone(),
            source_length: doc
                .source(cue.span.source)
                .map_or(Ticks::MAX, |s| s.duration),
            stretches: stretches(map, cue.span),
        })
        .filter(|zoom| !zoom.stretches.is_empty())
        .collect();
    zooms.sort_by_key(Zoomed::first_frame);
    zooms
}

fn frames(fps: FrameRate, length: Ticks) -> i64 {
    fps.nearest_frame(length).max(1)
}

impl Timeline {
    pub fn zooms(&self) -> &[Zoomed] {
        &self.zooms
    }

    pub(super) fn zooms_now(&self) -> Vec<Zoomed> {
        let mut zooms = self.zooms.clone();
        if let Some(Dragging {
            item: Item::Zoom(id),
            held,
            frames,
            ..
        }) = self.dragging()
            && let Some(span) = self.zoom_span(*id, held, frames)
            && let Some(zoom) = zooms.iter_mut().find(|z| z.cue.id == *id)
        {
            zoom.stretches = stretches(&self.map, span);
        }
        zooms
    }

    pub fn zoom_place(&self, frame: i64) -> Point<Pixels> {
        self.place(frame) + point(px(0.), px(RULER as f32 + 8.))
    }

    fn zoomed(&self, id: ZoomId) -> Option<&Zoomed> {
        self.zooms.iter().find(|z| z.cue.id == id)
    }

    fn other_zooms(&self, id: Option<ZoomId>) -> Vec<SourceSpan> {
        let others = self.zooms.iter().filter(|z| Some(z.cue.id) != id);
        others.map(|z| z.cue.span).collect()
    }

    fn hold_zoom(&self, id: ZoomId, bar: usize, grip: Grip) -> Option<Held> {
        let zoom = self.zoomed(id)?;
        let stretch = zoom.stretches.get(bar)?;
        let from = stretch.frames.clone();
        let start = zoom.cue.span.start;
        let room = stretch::room(&self.map, from.start, start, &self.other_zooms(Some(id)));
        let least = frames(self.map.fps(), LEAST);
        Some(Held::new(from, grip, room, least))
    }

    fn zoom_span(&self, id: ZoomId, held: &Held, to: &Range<i64>) -> Option<SourceSpan> {
        let zoom = self.zoomed(id)?;
        let span = zoom.cue.span;
        if *to == held.from {
            return Some(span);
        }
        let stretch = zoom.stretches.iter().find(|s| s.frames == held.from)?;
        let all = (span, &zoom.stretches[..]);
        let moved = stretch::carried(&self.map, all, (stretch, held.grip), to)?;
        let others = self.other_zooms(Some(id));
        stretch::apart(moved, span.start, &others, zoom.source_length)
    }

    pub(super) fn press_zoom(
        &mut self,
        id: ZoomId,
        bar: usize,
        grip: Grip,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.zoom_focus, cx);
        if self.tool(cx) == super::Tool::Select && self.can_edit(cx) {
            let item = Item::Zoom(id);
            self.gesture = Some(Gesture::Pressed { item, bar, grip, x });
        }
    }

    pub(super) fn start_zoom_drag(
        &mut self,
        id: ZoomId,
        bar: usize,
        grip: Grip,
        pressed: Pixels,
        cx: &Context<Self>,
    ) -> Option<Dragging> {
        self.current_zoom = Some(id);
        let held = self.hold_zoom(id, bar, grip)?;
        let others = self.zooms.iter().filter(|z| z.cue.id != id);
        let edges = others.flat_map(|z| &z.stretches);
        let edges = edges.flat_map(|s| [s.frames.start, s.frames.end]);
        Some(self.start_bar(Item::Zoom(id), held, edges, pressed, cx))
    }

    pub(super) fn drop_zoom(
        &mut self,
        id: ZoomId,
        held: &Held,
        to: &Range<i64>,
        cx: &mut Context<Self>,
    ) {
        let is_same = |span: &SourceSpan| self.zoomed(id).is_some_and(|z| z.cue.span == *span);
        let span = self.zoom_span(id, held, to);
        if let Some(span) = span.filter(|span| !is_same(span)) {
            let label = match held.grip {
                Grip::Body => fl!("studio-step-zoom-move"),
                Grip::Edge(_) => fl!("studio-step-zoom-length"),
            };
            let op = ZoomMove {
                id: id.into(),
                range: span.into(),
            };
            self.change(label, op.into(), cx);
        }
        self.enter_zoom(id, 0, cx);
    }

    pub(super) fn nudge_zoom(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(id) = self.zoom_stop().filter(|_| self.can_edit(cx)) else {
            return;
        };
        self.current_zoom = Some(id);
        let (Some(held), Some(zoom)) = (self.hold_zoom(id, 0, Grip::Body), self.zoomed(id)) else {
            return;
        };
        let was = zoom.cue.span;
        let steps = (1..=FRAMES_TO_A_NEW_MOMENT).map(|n| held.moved(n * by as i64).0);
        let mut spans = steps.filter_map(|to| self.zoom_span(id, &held, &to));
        let Some(span) = spans.find(|span| *span != was) else {
            return;
        };
        let op = ZoomMove {
            id: id.into(),
            range: span.into(),
        };
        let batch = Batch {
            label: Some(fl!("studio-step-zoom-move")),
            ..Batch::new([op.into()])
        };
        let nudged = self.nudged.take();
        self.refused = None;
        let done = self.session.update(cx, |session, cx| {
            let rev = |s: &crate::StudioSession| s.document().map(|doc| doc.rev);
            if nudged != rev(session).map(|rev| (id, rev)) {
                session.end_drag();
            }
            session.drag(&batch, cx)?;
            Ok::<_, crate::EditError>(rev(session))
        });
        match done {
            Ok(rev) => self.nudged = rev.map(|rev| (id, rev)),
            Err(error) => self.refuse(error.to_string().into(), cx),
        }
        if let Some(first) = self.zoomed(id).map(Zoomed::first_frame) {
            self.scale.bring(first);
        }
        self.redraw(cx);
    }

    fn enter_zoom(&mut self, id: ZoomId, bar: usize, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // After the timeline has been told of an edit just made.
        cx.defer(move |cx| {
            let _ = this.update(cx, |this, cx| {
                let frame = this.playback.read(cx).frame();
                if this.zoomed(id).is_some_and(|zoom| !zoom.is_at(frame)) {
                    this.go_to_zoom(id, bar, cx);
                }
            });
        });
    }

    pub(super) fn go_to_zoom(&mut self, id: ZoomId, bar: usize, cx: &mut Context<Self>) {
        let stretch = self.zoomed(id).and_then(|z| z.stretches.get(bar));
        if let Some(to) = stretch.map(|s| s.frames.start) {
            self.playback
                .update(cx, |p, cx| p.seek(to, Seek::Exact, cx));
        }
    }

    pub(super) fn click_zoom(
        &mut self,
        id: ZoomId,
        bar: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.split_with(event, cx) {
            return;
        }
        self.current_zoom = Some(id);
        window.focus(&self.zoom_focus, cx);
        let item = Item::Zoom(id);
        self.choose(item, event, cx);
        if self.session.read(cx).selection().contains(&item) {
            self.enter_zoom(id, bar, cx);
        }
        self.redraw(cx);
    }

    pub(super) fn selected_zooms(&self, cx: &gpui::App) -> Vec<ZoomId> {
        let selection = self.session.read(cx).selection().iter();
        let zooms = selection.filter_map(|item| match item {
            Item::Zoom(id) => Some(*id),
            _ => None,
        });
        zooms.collect()
    }

    pub(super) fn zoom_stop(&self) -> Option<ZoomId> {
        let view = self.scale.visible();
        let is_shown = |z: &&Zoomed| {
            let mut parts = z.stretches.iter().map(|s| &s.frames);
            parts.any(|f| f.start < view.end && f.end > view.start)
        };
        let mut shown = self.zooms.iter().filter(is_shown);
        let current = shown.clone().find(|z| Some(z.cue.id) == self.current_zoom);
        current.or_else(|| shown.next()).map(|z| z.cue.id)
    }

    pub fn focused_zoom(&self, window: &Window) -> Option<ZoomId> {
        self.zoom_stop()
            .filter(|_| self.zoom_focus.is_focused(window))
    }

    pub(super) fn focus_next_zoom(
        &mut self,
        by: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stop = self.zoom_stop();
        let at = self.zooms.iter().position(|z| Some(z.cue.id) == stop);
        let next = at.and_then(|at| self.zooms.get(at.checked_add_signed(by)?));
        if let Some((id, first)) = next.map(|z| (z.cue.id, z.first_frame())) {
            self.current_zoom = Some(id);
            self.scale.bring(first);
            self.redraw(cx);
        } else if by > 0 {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
    }

    pub(super) fn zoom_after(&self, gone: &[ZoomId]) -> Option<ZoomId> {
        let is_kept = |z: &&Zoomed| !gone.contains(&z.cue.id);
        let at = self
            .zooms
            .iter()
            .position(|z| Some(z.cue.id) == self.current_zoom);
        let (before, after) = self.zooms.split_at(at.unwrap_or(0));
        let next = after.iter().find(is_kept);
        next.or(before.iter().rev().find(is_kept)).map(|z| z.cue.id)
    }

    pub(super) fn removals(zooms: &[ZoomId]) -> impl Iterator<Item = Op> {
        let ops = zooms.iter();
        ops.map(|id| Op::from(ZoomRemove { id: (*id).into() }))
    }

    pub(super) fn lock_zooms(&mut self, is_locked: bool, cx: &mut Context<Self>) {
        let zooms = self.selected_zooms(cx);
        let differs = |id: &&ZoomId| self.zoomed(**id).is_none_or(|z| z.cue.locked != is_locked);
        let ops = zooms.iter().filter(differs).map(|id| {
            Op::from(ZoomSet {
                locked: Some(is_locked),
                ..ZoomSet::new(*id)
            })
        });
        let label = if is_locked {
            fl!("studio-step-zoom-lock", zooms = zooms.len())
        } else {
            fl!("studio-step-zoom-unlock", zooms = zooms.len())
        };
        if let Err(error) = self.edit(label, ops.collect(), cx) {
            self.refuse(error.to_string().into(), cx);
        }
    }

    pub(crate) fn add_zoom_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_zoom(self.playback.read(cx).frame(), window, cx);
    }

    pub(super) fn add_zoom(&mut self, frame: i64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_clips() || !self.can_edit(cx) {
            return;
        }
        let range = match self.room_for_a_zoom(frame) {
            Ok(range) => range,
            Err(why) => return self.refuse(why.into(), cx),
        };
        let op = ZoomAdd {
            range: range.into(),
            scale: None,
            focus: None,
            ease: None,
            r#as: None,
        };
        if let Err(error) = self.edit(fl!("studio-menu-add-zoom"), vec![op.into()], cx) {
            return self.refuse(error.to_string().into(), cx);
        }
        let document = self.session.read(cx).document();
        let added = document.and_then(|doc| doc.zoom.cues.last()).map(|z| z.id);
        if let Some(id) = added {
            self.current_zoom = Some(id);
            window.focus(&self.zoom_focus, cx);
            self.session
                .update(cx, |s, cx| s.select([Item::Zoom(id)], cx));
            self.enter_zoom(id, 0, cx);
        }
        self.redraw(cx);
    }

    pub(super) fn add_zoom_at(
        &mut self,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(at) = event.mouse_position()
            && self.tool(cx) == super::Tool::Select
        {
            let frame = self.split_place(at.x, event.modifiers());
            self.add_zoom(frame, window, cx);
        }
    }

    fn room_for_a_zoom(&self, frame: i64) -> Result<SourceSpan, String> {
        let nothing = || fl!("studio-zoom-outside");
        let (_, moment) = self.map.source_at(frame).ok_or_else(nothing)?;
        if self.zooms.iter().any(|z| z.is_at(frame)) {
            return Err(fl!("studio-zoom-already"));
        }
        let fps = self.map.fps();
        let others = self.other_zooms(None);
        let room = stretch::room(&self.map, frame, moment.at, &others);
        let end = room.end.min(frame + frames(fps, LENGTH));
        if end - frame < frames(fps, LEAST) {
            let seconds = LEAST.to_seconds();
            return Err(if room.end < stretch::run(&self.map, frame).end {
                fl!("studio-zoom-near-zoom", seconds = seconds)
            } else {
                fl!("studio-zoom-near-end", seconds = seconds)
            });
        }
        let span = stretch::span_of(&self.map, &(frame..end)).ok_or_else(nothing)?;
        stretch::apart(span, moment.at, &others, Ticks::MAX)
            .ok_or_else(|| fl!("studio-zoom-already"))
    }
}
