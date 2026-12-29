use super::StudioWindow;
use crate::strings::fl;
use crate::{Closing, SaveState};
use es_ui::components::{ButtonKind, Dialog, EditorButton};
use futures::channel::oneshot;
use futures::future::{Either, select};
use gpui::{AnyElement, Context, FocusHandle, IntoElement, ParentElement, Task, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Cancel,
    CloseAnyway,
    SaveAgain,
    KeepMine,
    StopExport,
}

#[derive(Clone, PartialEq)]
enum Question {
    Unsaved(SaveState),
    Exporting,
    Stopping,
}

pub(super) struct Asking {
    question: Question,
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
        self.frames.update(cx, |frames, _| frames.stop());
        self.sources.update(cx, |s, cx| s.cancel_adding(cx));
        self.timeline_view.update(cx, |t, cx| t.keep_typed(cx));
        let listening = self.inspector_view.update(cx, |i, cx| {
            i.keep_typed(cx);
            i.stop_captions(cx)
        });
        let reading = self.inspector_view.update(cx, |i, cx| i.close_review(cx));
        cx.spawn(async move |this, cx| {
            for ended in listening.into_iter().chain(reading) {
                let _ = ended.await;
            }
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
                if !Self::end_export(this, cx).await? {
                    return Ok(false);
                }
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
            let answer = this.update(cx, |this, cx| this.ask(Question::Unsaved(state), cx))?;
            match answer.await.unwrap_or(Answer::Cancel) {
                Answer::Cancel | Answer::StopExport => return Ok(false),
                Answer::CloseAnyway => {
                    if !Self::end_export(this, cx).await? {
                        return Ok(false);
                    }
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

    /// `false` when the window is to stay: the export goes on, or its failure has yet to be seen.
    async fn end_export(
        this: &gpui::WeakEntity<Self>,
        cx: &mut gpui::AsyncApp,
    ) -> gpui::Result<bool> {
        let going_on = this.read_with(cx, |this, cx| {
            let export = this.export.read(cx);
            Some((export.ending()?, export.is_stopping()))
        })?;
        let Some((ended, is_stopping)) = going_on else {
            return Ok(true);
        };
        if !is_stopping {
            let answer = this.update(cx, |this, cx| this.ask(Question::Exporting, cx))?;
            match select(answer, ended.clone()).await {
                Either::Left((Ok(Answer::StopExport), _)) => {
                    this.update(cx, |this, cx| this.export.update(cx, |e, cx| e.cancel(cx)))?;
                }
                Either::Left(_) => return Ok(false),
                Either::Right(_) => {
                    return this.update(cx, |this, cx| {
                        this.asking = None;
                        cx.notify();
                        let has_failed = this.export.read(cx).failure().is_some();
                        if has_failed {
                            this.export.update(cx, |e, cx| e.show_result(cx));
                        }
                        !has_failed
                    });
                }
            }
        }
        let _waiting = this.update(cx, |this, cx| this.ask(Question::Stopping, cx))?;
        let _ = ended.await;
        this.update(cx, |this, cx| {
            this.asking = None;
            cx.notify();
        })?;
        Ok(true)
    }

    fn ask(&mut self, question: Question, cx: &mut Context<Self>) -> oneshot::Receiver<Answer> {
        self.export.update(cx, |export, cx| export.close(cx));
        let (answer, answered) = oneshot::channel();
        self.asking = Some(Asking {
            question,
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
        let can_answer = |asking: &mut Asking| asking.question != Question::Stopping;
        if let Some(asking) = self.asking.take_if(can_answer) {
            self.closing |= answer == Answer::CloseAnyway;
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
        let (question, focus) = (asking.question.clone(), asking.focus.clone());
        let button = |id, label: String, answer, kind| {
            EditorButton::new(id)
                .kind(kind)
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| this.answer(answer, cx)))
        };
        let dialog = Dialog::new("close-question", fl!("studio-close-a11y")).focus(&focus);
        let state = match question {
            Question::Unsaved(state) => state,
            Question::Exporting => {
                let dialog = dialog
                    .message(fl!("studio-closing-export"))
                    .detail(fl!("studio-closing-export-loses"))
                    .child(button(
                        "close-stop",
                        fl!("studio-export-stop"),
                        Answer::StopExport,
                        ButtonKind::Bordered,
                    ))
                    .child(button(
                        "close-keep",
                        fl!("studio-export-keep"),
                        Answer::Cancel,
                        ButtonKind::Prominent,
                    ));
                return Some(dialog.into_any_element());
            }
            Question::Stopping => {
                let dialog = dialog
                    .message(fl!("studio-closing-stopping"))
                    .detail(fl!("studio-closing-stopping-wait"));
                return Some(dialog.into_any_element());
            }
        };
        let is_conflict = state == SaveState::Conflict;
        let dialog = dialog.message(state.message()?).child(button(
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
