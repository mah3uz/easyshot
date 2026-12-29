use super::StudioWindow;
use crate::keys::Command;
use es_ui::a11y::{FocusNext, FocusPrev};
use gpui::{
    Context, Div, FocusHandle, InteractiveElement, KeystrokeEvent, Styled, WeakFocusHandle, Window,
    div,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Toolbar,
    Panel,
    Picture,
    Controls,
    Timeline,
}

impl Part {
    pub const ALL: [Part; 5] = [
        Self::Toolbar,
        Self::Panel,
        Self::Picture,
        Self::Controls,
        Self::Timeline,
    ];
}

pub(super) struct Parts {
    toolbar: FocusHandle,
    picture: FocusHandle,
    controls: FocusHandle,
    last: [Option<WeakFocusHandle>; Part::ALL.len()],
}

impl Parts {
    pub fn new(clips: &FocusHandle, cx: &gpui::App) -> Parts {
        let mut last = [const { None }; Part::ALL.len()];
        last[Part::Timeline as usize] = Some(clips.downgrade());
        Parts {
            toolbar: cx.focus_handle(),
            picture: cx.focus_handle(),
            controls: cx.focus_handle(),
            last,
        }
    }
}

impl StudioWindow {
    pub(super) fn whole(&self, part: Part) -> &FocusHandle {
        match part {
            Part::Toolbar => &self.parts.toolbar,
            Part::Panel => &self.inspector.focus,
            Part::Picture => &self.parts.picture,
            Part::Controls => &self.parts.controls,
            Part::Timeline => &self.timeline.focus,
        }
    }

    /// A group each, or Tab would come to a group inside one only after the whole window.
    pub(super) fn group(&self, part: Part) -> Div {
        div()
            .flex_none()
            .track_focus(self.whole(part))
            .tab_index(part as isize)
            .tab_group()
    }

    /// A press where nothing takes it gives the keys to the whole window.
    pub(super) fn part(&self, part: Part, cx: &mut Context<Self>) -> Div {
        self.group(part)
            .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                if !window.default_prevented() {
                    window.focus(&this.focus, cx);
                    window.prevent_default();
                }
            }))
    }

    pub(crate) fn go_to_track(
        &mut self,
        command: Command,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let by = if command == Command::NextStop { 1 } else { -1 };
        self.timeline_view
            .update(cx, |t, cx| t.go_to_track(by, window, cx))
    }

    /// The shared Tab moves the focus, and only after that is it known where it went.
    pub(super) fn after_tab(
        &mut self,
        event: &KeystrokeEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let action = event.action.as_deref().map(|action| action.as_any());
        let by = match action {
            Some(action) if action.is::<FocusNext>() => 1,
            Some(action) if action.is::<FocusPrev>() => -1,
            _ => return,
        };
        if self.part_with_focus(window, cx) == Part::Timeline {
            self.timeline_view
                .update(cx, |t, cx| t.arrive(by, window, cx));
        }
    }

    pub fn part_with_focus(&self, window: &Window, cx: &gpui::App) -> Part {
        let mut parts = Part::ALL.into_iter();
        let part = parts.find(|part| self.whole(*part).contains_focused(window, cx));
        part.unwrap_or(Part::Picture)
    }

    pub(super) fn remember_focus(&mut self, window: &Window, cx: &gpui::App) {
        let part = self.part_with_focus(window, cx);
        let whole = [&self.focus, self.whole(part)];
        let now = window.focused(cx).filter(|now| !whole.contains(&now));
        if part == Part::Picture || now.is_some() {
            self.parts.last[part as usize] = now.map(|now| now.downgrade());
        }
    }

    pub(super) fn go_to_part(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let all = Part::ALL.len() as isize;
        let from = self.part_with_focus(window, cx) as isize;
        let before = window.focused(cx);
        for step in 1..all {
            let part = Part::ALL[(from + by * step).rem_euclid(all) as usize];
            if self.enter_part(part, window, cx) {
                if part == Part::Timeline {
                    self.timeline_view
                        .update(cx, |t, cx| t.come_back(window, cx));
                }
                return;
            }
        }
        if let Some(before) = before {
            window.focus(&before, cx);
        }
    }

    fn enter_part(&self, part: Part, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let whole = self.whole(part);
        if !self.focus.contains(whole, window) {
            return false;
        }
        let last = self.parts.last[part as usize].as_ref();
        let last = last.and_then(WeakFocusHandle::upgrade);
        if let Some(last) = last.filter(|last| whole.contains(last, window)) {
            window.focus(&last, cx);
            return true;
        }
        window.focus(whole, cx);
        if part != Part::Picture {
            window.focus_next(cx);
        }
        part == Part::Picture || (!whole.is_focused(window) && whole.contains_focused(window, cx))
    }
}
