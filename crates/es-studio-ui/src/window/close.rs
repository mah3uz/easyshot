use super::StudioWindow;
use crate::strings::fl;
use crate::{Closing, SaveState};
use es_ui::components::{ButtonKind, Dialog, EditorButton};
use futures::channel::oneshot;
use gpui::{AnyElement, Context, FocusHandle, IntoElement, ParentElement, Task, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Cancel,
    CloseAnyway,
    SaveAgain,
    KeepMine,
}

pub(super) struct Asking {
    state: SaveState,
    answer: oneshot::Sender<Answer>,
    focus: FocusHandle,
    is_new: bool,
}

impl StudioWindow {
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let closing = self.request_close(cx);
        let window = window.window_handle();
        cx.spawn(async move |_, cx| {
            if closing.await {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
    }

    /// Also the path for quitting the app: `true` once nothing can be lost and the player has ended.
    pub fn request_close(&mut self, cx: &mut Context<Self>) -> Task<bool> {
        cx.spawn(async move |this, cx| {
            let may_close = Self::settle(&this, cx).await.unwrap_or(true);
            if !may_close {
                let _ = this.update(cx, |this, cx| {
                    this.closing = false;
                    this.playback.update(cx, |p, cx| p.start(cx));
                    cx.notify();
                });
            }
            may_close
        })
    }

    async fn settle(this: &gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp) -> gpui::Result<bool> {
        loop {
            let closing =
                this.update(cx, |this, cx| this.session.update(cx, |s, cx| s.close(cx)))?;
            let Closing::Ask(state) = closing.await else {
                let stopped = this.update(cx, |this, cx| {
                    this.closing = true;
                    this.playback.update(cx, |p, cx| p.stop(cx))
                })?;
                stopped.await;
                if this.read_with(cx, |this, cx| this.session.read(cx).can_close())? {
                    return Ok(true);
                }
                continue;
            };
            let answer = this.update(cx, |this, cx| this.ask(state, cx))?;
            match answer.await.unwrap_or(Answer::Cancel) {
                Answer::Cancel => return Ok(false),
                Answer::CloseAnyway => {
                    let stopped =
                        this.update(cx, |this, cx| this.playback.update(cx, |p, cx| p.stop(cx)))?;
                    stopped.await;
                    return Ok(true);
                }
                Answer::SaveAgain => {}
                Answer::KeepMine => {
                    this.update(cx, |this, cx| {
                        this.session.update(cx, |s, cx| s.keep_mine(cx));
                    })?;
                }
            }
        }
    }

    fn ask(&mut self, state: SaveState, cx: &mut Context<Self>) -> oneshot::Receiver<Answer> {
        let (answer, answered) = oneshot::channel();
        self.asking = Some(Asking {
            state,
            answer,
            focus: cx.focus_handle(),
            is_new: true,
        });
        cx.notify();
        answered
    }

    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    pub fn answer(&mut self, answer: Answer, cx: &mut Context<Self>) {
        if let Some(asking) = self.asking.take() {
            let _ = asking.answer.send(answer);
            cx.notify();
        }
    }

    pub(super) fn question(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let asking = self.asking.as_mut()?;
        if std::mem::take(&mut asking.is_new) {
            window.focus(&asking.focus, cx);
        }
        let message = asking.state.message()?;
        let is_conflict = asking.state == SaveState::Conflict;
        let button = |id, label: String, answer, kind| {
            EditorButton::new(id)
                .kind(kind)
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| this.answer(answer, cx)))
        };
        let dialog = Dialog::new("close-question", fl!("studio-close-a11y"))
            .focus(&asking.focus)
            .message(message)
            .child(button(
                "close-cancel",
                fl!("studio-cancel"),
                Answer::Cancel,
                ButtonKind::Bordered,
            ));
        let dialog = if is_conflict {
            dialog
                .child(button(
                    "close-theirs",
                    fl!("studio-use-theirs"),
                    Answer::CloseAnyway,
                    ButtonKind::Bordered,
                ))
                .child(button(
                    "close-mine",
                    fl!("studio-keep-mine"),
                    Answer::KeepMine,
                    ButtonKind::Prominent,
                ))
        } else {
            dialog
                .detail(fl!("studio-close-loses"))
                .child(button(
                    "close-anyway",
                    fl!("studio-close-anyway"),
                    Answer::CloseAnyway,
                    ButtonKind::Bordered,
                ))
                .child(button(
                    "close-again",
                    fl!("studio-try-again"),
                    Answer::SaveAgain,
                    ButtonKind::Prominent,
                ))
        };
        Some(dialog.into_any_element())
    }
}
