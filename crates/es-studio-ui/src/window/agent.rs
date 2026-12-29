use super::StudioWindow;
use crate::keys::Command;
use crate::{AgentChange, AgentWork};
use gpui::{
    App, Context, DispatchPhase, IntoElement, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, Styled, Window, canvas,
};
use std::time::Duration;

pub const AGENT_LINE: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AgentRefused {
    #[error("the window that has this project open cannot change it now")]
    NotEditable,
    #[error("the user is in the middle of a change in the window; try again in a moment")]
    Busy,
    #[error("the user changed the video at the same moment; try again")]
    Changed,
}

impl StudioWindow {
    pub fn agent_may_read(&self, cx: &App) -> Option<AgentWork> {
        self.session.read(cx).agent_work()
    }

    pub fn agent_may_change(&self, cx: &App) -> Result<AgentWork, AgentRefused> {
        let session = self.session.read(cx);
        // What a closing window still takes would never be saved.
        let is_leaving = self.closing || self.asking.is_some();
        let is_held = self.is_pressed || self.timeline_view.read(cx).keeps_keys(Command::Undo);
        if !session.can_agent_change() {
            return Err(AgentRefused::NotEditable);
        }
        if is_leaving || is_held {
            return Err(AgentRefused::Busy);
        }
        session.agent_work().ok_or(AgentRefused::NotEditable)
    }

    pub fn take_from_agent(
        &mut self,
        work: AgentWork,
        change: AgentChange,
        cx: &mut Context<Self>,
    ) -> Result<(), AgentRefused> {
        self.agent_may_change(cx)?;
        let session = self.session.clone();
        if !session.update(cx, |s, cx| s.take_from_agent(work, change, cx)) {
            return Err(AgentRefused::Changed);
        }
        self.agent_line = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AGENT_LINE).await;
            let _ = this.update(cx, |this, cx| {
                this.agent_line = None;
                cx.notify();
            });
        }));
        cx.notify();
        Ok(())
    }

    pub fn says_agent_changed(&self, cx: &App) -> bool {
        self.agent_line.is_some() && self.session.read(cx).is_agents_last()
    }

    /// A drag that has not moved anything yet is known only from the button.
    pub(super) fn watch_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        let set = move |is_pressed: bool, cx: &mut App| {
            let _ = this.update(cx, |this, _| this.is_pressed = is_pressed);
        };
        canvas(
            |_, _, _| {},
            move |_, (), window: &mut Window, _| {
                let (down, moved, up, left) = (set.clone(), set.clone(), set.clone(), set);
                window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        down(true, cx);
                    }
                });
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        moved(e.pressed_button == Some(MouseButton::Left), cx);
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        up(false, cx);
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        left(false, cx);
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}
