use super::pin::{Held, Holding, Pin};
use super::placed::Placed;
use super::placed_frame::at;
use super::shot::On;
use crate::strings::fl;
use crate::timeline::kinds::drawings::{self, Draft};
use crate::{EditError, Item};
use es_model::Tool;
use es_studio::ops::{Batch, Op};
use es_ui::a11y::{Accessible, Role};
use es_ui::text_edit::{EditsText, place_caret};
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, Pixels, Point, Styled, Window, div, prelude::FluentBuilder,
};

const CURSOR: CursorStyle = CursorStyle::Crosshair;

impl Pin {
    pub(super) fn paper(&self, tool: Tool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(picture) = self.canvas.read(cx).place() else {
            return Vec::new();
        };
        let paper = at(self.in_view(picture, cx))
            .id("paper")
            .accessible(
                Role::Group,
                fl!("studio-draw-a11y", name = drawings::name(tool)),
            )
            .when(self.typing.is_none(), |d| d.track_focus(&self.focus))
            .cursor(CURSOR)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e, window, cx| this.press_paper(tool, e, window, cx)),
            );
        let mut parts = vec![paper.into_any_element()];
        parts.extend(self.typed_now(cx));
        if self.held.is_some() {
            let all = div().absolute().inset_0().cursor(CURSOR);
            parts.push(all.into_any_element());
        }
        parts
    }

    fn press_paper(
        &mut self,
        tool: Tool,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        self.end_text(cx);
        if self.playback.read(cx).is_playing() {
            self.playback.update(cx, |p, cx| p.pause(cx));
        }
        let (at, keys) = (event.position, event.modifiers);
        let is_text = |placed: Placed| placed.words().is_some();
        if tool == Tool::Text && self.top_at(at, cx).is_some_and(is_text) {
            self.select_at(at, cx);
            if self.start_typing(cx) {
                place_caret(self, at, false, cx);
            }
            return;
        }
        let shown = self.playback.read(cx).shown().map(|shown| shown.frame);
        let Some((frame, words)) = shown.zip(self.words()) else {
            return;
        };
        let draft = self
            .timeline
            .update(cx, |t, cx| t.draft_by_hand(tool, frame, words, cx));
        let Some(draft) = draft else {
            return;
        };
        self.hold(Holding::Draft(Box::new(draft)), at, cx);
        self.draw_to(at, keys, cx);
        if tool == Tool::Text {
            self.type_in_the_drawn(cx);
        }
    }

    /// A press beside the video counts from its nearest edge, once the pointer is on the video.
    pub(super) fn draw_to(&mut self, to: Point<Pixels>, keys: Modifiers, cx: &mut Context<Self>) {
        let Some(Held { what, from, .. }) = &self.held else {
            return;
        };
        let (Holding::Draft(draft), from) = (what, *from) else {
            return;
        };
        let (source, is_begun) = (draft.span.source, draft.shape().is_some());
        if is_begun && !self.session.read(cx).is_in_a_drag() {
            self.held = None;
            return cx.notify();
        }
        let Some(shot) = self.shot(On::Video(source), cx) else {
            return;
        };
        let Some(Held {
            what: Holding::Draft(draft),
            to: last,
            ..
        }) = &mut self.held
        else {
            return;
        };
        *last = to;
        if !is_begun && !shot.seen().contains(&to) {
            return;
        }
        draft.look_from(shot.view(draft.page));
        if !is_begun {
            draft.press(shot.in_seen(from), keys);
        }
        if to != from {
            draft.go(shot.in_seen(to), keys);
        }
        let (op, label) = (draft.op(false), draft.label());
        self.show_draft(op, label, cx);
        cx.notify();
    }

    pub(super) fn show_draft(&mut self, op: Option<Op>, label: String, cx: &mut Context<Self>) {
        let batch = Batch {
            label: Some(label),
            ..Batch::new(op)
        };
        let done = self.session.update(cx, |s, cx| s.drag(&batch, cx));
        if let Err(error) = done.map_err(|e: EditError| e.to_string()) {
            tracing::warn!(%error, "nothing was drawn");
        }
    }

    pub(super) fn end_drawing(
        &mut self,
        mut draft: Draft,
        at: Point<Pixels>,
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) {
        if draft.shape().is_none() || !self.session.read(cx).is_in_a_drag() {
            return;
        }
        if let Some(shot) = self.shot(On::Video(draft.span.source), cx) {
            draft.lift(shot.in_seen(at), keys);
        }
        self.keep_draft(&draft, cx);
    }

    pub(super) fn keep_draft(&mut self, draft: &Draft, cx: &mut Context<Self>) {
        let Some(op) = draft.op(true) else {
            return self.session.update(cx, |s, cx| s.cancel_drag(cx));
        };
        self.show_draft(Some(op), draft.label(), cx);
        self.session.update(cx, |s, _| s.end_drag());
        if let Some(item) = self.last_drawn(cx) {
            self.timeline.update(cx, |t, cx| t.now_drawn(item, cx));
        }
    }

    fn last_drawn(&self, cx: &Context<Self>) -> Option<Item> {
        let document = self.session.read(cx).document()?;
        document.annotations.last().map(|a| Item::Annotation(a.id))
    }

    /// Each time it is drawn again it has another id.
    pub(super) fn type_on_in_the_drawn(&mut self, cx: &mut Context<Self>) {
        let drawn = self.last_drawn(cx);
        if let Some((typing, item)) = self.typing.as_mut().zip(drawn) {
            typing.item = item;
            self.session.update(cx, |s, cx| s.select([item], cx));
        }
    }

    fn type_in_the_drawn(&mut self, cx: &mut Context<Self>) {
        let is_begun = |draft: &Draft| draft.shape().is_some();
        let Some(Holding::Draft(draft)) = self.held.take().map(|held| held.what) else {
            return;
        };
        let Some(item) = self.last_drawn(cx).filter(|_| is_begun(&draft)) else {
            return;
        };
        self.session.update(cx, |s, cx| s.select([item], cx));
        if !self.type_in(Some(draft), cx) {
            self.session.update(cx, |s, cx| s.cancel_drag(cx));
        }
    }
}
