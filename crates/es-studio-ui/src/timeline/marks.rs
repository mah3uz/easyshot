use super::Timeline;
use super::points::{self, Flag, Points};
use super::rows::TICKS;
use crate::keys::PANEL;
use crate::strings::fl;
use es_engine::player::Seek;
use es_model::studio::{ClipId, EditDocument, EditRange, MarkerId};
use es_studio::RangeError;
use es_studio::ops::{Ends, MarkerAdd, MarkerRemove, MarkerSet, Op, RangeSet};
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AppContext, ClickEvent, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputEvent, InputState};

const FIELD: f64 = 200.;

pub(super) struct Naming {
    pub id: MarkerId,
    pub clip: ClipId,
    pub field: Entity<InputState>,
    _typed: Subscription,
}

pub(super) fn range_op(range: Option<EditRange>) -> Op {
    let range = range.map(|r| Ends {
        start: r.start.into(),
        end: r.end.into(),
    });
    RangeSet { range }.into()
}

fn why_no_range(error: RangeError) -> SharedString {
    match error {
        RangeError::StartCutAway => fl!("studio-export-range-start"),
        RangeError::EndCutAway => fl!("studio-export-range-end"),
        RangeError::EndNotAfterStart => fl!("studio-export-range-order"),
    }
    .into()
}

impl Timeline {
    pub fn points(&self) -> &Points {
        &self.points
    }

    pub(super) fn read_points(&mut self, document: &EditDocument, cx: &mut Context<Self>) {
        let range = document.range.map(|range| self.map.range_of(range));
        let range = range.transpose();
        let was_lost = std::mem::replace(&mut self.is_range_lost, range.is_err());
        match &range {
            Err(error) if !was_lost => self.refuse(why_no_range(*error), cx),
            Ok(_) if was_lost => self.refused = None,
            _ => {}
        }
        self.points = Points {
            range: range.unwrap_or_default(),
            flags: points::flags(document, &self.map),
        };
        let is_there = |id| document.markers.iter().any(|m| m.id == id);
        self.naming.take_if(|naming| !is_there(naming.id));
    }

    pub(super) fn range_now(&self, cx: &gpui::App) -> Option<EditRange> {
        self.session.read(cx).document()?.range
    }

    pub(crate) fn set_range_start(&mut self, cx: &mut Context<Self>) {
        let frame = self.playback.read(cx).frame();
        let range = points::with_start(&self.map, self.range_now(cx), frame);
        self.set_range(fl!("studio-step-range-start"), range, cx);
    }

    pub(crate) fn set_range_end(&mut self, cx: &mut Context<Self>) {
        let frame = self.playback.read(cx).frame();
        let range = points::with_end(&self.map, self.range_now(cx), frame + 1);
        self.set_range(fl!("studio-step-range-end"), range, cx);
    }

    fn set_range(&mut self, label: String, range: Option<EditRange>, cx: &mut Context<Self>) {
        if !self.has_clips() || !self.can_edit(cx) {
            return;
        }
        if range.is_none() {
            self.refuse(fl!("studio-range-repeated").into(), cx);
        } else if range != self.range_now(cx) {
            self.change(label, range_op(range), cx);
        }
    }

    pub(crate) fn clear_range(&mut self, cx: &mut Context<Self>) {
        if self.range_now(cx).is_some() {
            self.change(fl!("studio-step-range-clear"), range_op(None), cx);
        }
    }

    pub(super) fn change(&mut self, label: String, op: Op, cx: &mut Context<Self>) {
        if let Err(error) = self.edit(label, vec![op], cx) {
            self.refuse(error.to_string().into(), cx);
        }
    }

    pub(crate) fn go_to_edit(&mut self, is_forward: bool, cx: &mut Context<Self>) {
        let frame = self.playback.read(cx).frame();
        let edits = self.points.edits(&self.map);
        if let Some(to) = points::next(&edits, frame, is_forward) {
            self.playback
                .update(cx, |p, cx| p.seek(to, Seek::Exact, cx));
        }
    }

    pub(crate) fn add_or_name_marker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let frame = self.playback.read(cx).frame();
        let Some(time) = points::marker_time(&self.map, frame) else {
            return;
        };
        let document = self.session.read(cx).document();
        let is_same = |id| {
            let markers = document.map(|doc| doc.markers.iter());
            markers.is_some_and(|mut all| all.any(|m| m.id == id && m.time == time))
        };
        let mut flags = self.points.flags.iter();
        let there = flags.find(|f| f.frame == frame || is_same(f.id));
        if let Some(&Flag { id, clip, .. }) = there {
            self.start_naming(id, clip, window, cx);
            return;
        }
        let op = MarkerAdd {
            time: time.into(),
            name: String::new(),
            r#as: None,
        };
        self.change(fl!("studio-step-marker-add"), op.into(), cx);
    }

    pub(super) fn remove_marker(&mut self, id: MarkerId, cx: &mut Context<Self>) {
        let at = self.points.flags.iter().position(|f| f.id == id);
        let op = MarkerRemove { id: id.into() };
        self.change(fl!("studio-step-marker-delete"), op.into(), cx);
        let mut others = self.points.flags.iter().filter(|f| f.id != id);
        let next = at
            .and_then(|at| others.clone().nth(at))
            .or(others.next_back());
        self.current_flag = next.map(|f| (f.id, f.clip));
    }

    pub(super) fn flag_stop(&self) -> Option<&Flag> {
        let flags = self.points.flags.iter();
        let mut shown = flags.filter(|f| self.scale.shows(f.frame));
        let current = shown
            .clone()
            .find(|f| Some((f.id, f.clip)) == self.current_flag);
        current.or_else(|| shown.next())
    }

    pub fn focused_flag(&self, window: &Window) -> Option<&Flag> {
        self.flag_stop()
            .filter(|_| self.flag_focus.is_focused(window))
    }

    pub(crate) fn delete(&mut self, window: &Window, cx: &mut Context<Self>) {
        match self.focused_flag(window).map(|f| f.id) {
            Some(id) => self.remove_marker(id, cx),
            None => self.delete_selected(cx),
        }
    }

    pub(super) fn focus_flag(
        &mut self,
        id: MarkerId,
        clip: ClipId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.current_flag = Some((id, clip));
        window.focus(&self.flag_focus, cx);
        self.session.update(cx, |s, cx| s.select([], cx));
        self.redraw(cx);
    }

    pub(super) fn go_to_flag(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let flags = &self.points.flags;
        let at = flags.iter().position(|f| Some(f) == self.flag_stop());
        let next = at.and_then(|at| flags.get(at.checked_add_signed(by)?));
        if let Some(&Flag {
            id, clip, frame, ..
        }) = next
        {
            self.current_flag = Some((id, clip));
            self.scale.bring(frame);
            self.redraw(cx);
        } else if by > 0 {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
    }

    pub(super) fn click_flag(
        &mut self,
        flag: &Flag,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.mouse_position().is_none() || event.click_count() > 1 {
            self.start_naming(flag.id, flag.clip, window, cx);
            return;
        }
        self.focus_flag(flag.id, flag.clip, window, cx);
        let frame = flag.frame;
        self.playback
            .update(cx, |p, cx| p.seek(frame, Seek::Exact, cx));
    }

    pub(super) fn start_naming(
        &mut self,
        id: MarkerId,
        clip: ClipId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut flags = self.points.flags.iter();
        let flag = flags.find(|f| (f.id, f.clip) == (id, clip)).cloned();
        let Some(flag) = flag.filter(|_| self.can_edit(cx)) else {
            return;
        };
        self.current_flag = Some((id, clip));
        self.scale.bring(flag.frame);
        let field = cx.new(|cx| InputState::new(window, cx).default_value(flag.name));
        let typed =
            cx.subscribe_in(
                &field,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => {
                        window.focus(&this.flag_focus, cx);
                        this.keep_name(cx);
                    }
                    InputEvent::Blur => this.keep_name(cx),
                    InputEvent::Change | InputEvent::Focus => {}
                },
            );
        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        self.naming = Some(Naming {
            id,
            clip,
            field,
            _typed: typed,
        });
        self.redraw(cx);
    }

    fn keep_name(&mut self, cx: &mut Context<Self>) {
        let Some(Naming { id, field, .. }) = self.naming.take() else {
            return;
        };
        let name = field.read(cx).value().trim().to_owned();
        let mut flags = self.points.flags.iter();
        if flags.any(|f| f.id == id && f.name != name) {
            let op = MarkerSet {
                name: Some(name),
                ..MarkerSet::new(id)
            };
            self.change(fl!("studio-step-marker-rename"), op.into(), cx);
        }
        self.redraw(cx);
    }

    pub fn naming(&self) -> Option<&Entity<InputState>> {
        self.naming.as_ref().map(|naming| &naming.field)
    }

    pub(super) fn name_field(&self, t: &Tokens) -> Option<impl IntoElement + use<>> {
        let naming = self.naming.as_ref()?;
        let mut flags = self.points.flags.iter();
        let flag = flags.find(|f| (f.id, f.clip) == (naming.id, naming.clip))?;
        let x = self.scale.x(flag.frame as f64) - 1.;
        let left = x.min(self.scale.width() - FIELD - 4.).max(4.);
        let field = Input::new(&naming.field)
            .xsmall()
            .typeset(t.type_scale.label)
            .aria_label(fl!("studio-marker-name"));
        let field = div()
            .id("marker-name")
            .key_context(PANEL)
            .absolute()
            .left(px(left as f32))
            .top(px(TICKS as f32 - 3.))
            .w(px(FIELD as f32))
            .rounded(px(6.))
            .bg(t.window)
            .shadow_md()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(field);
        Some(field)
    }

    pub(super) fn cancel_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_open = self.naming.take().is_some();
        if is_open {
            window.focus(&self.flag_focus, cx);
            self.redraw(cx);
        }
        is_open
    }
}
