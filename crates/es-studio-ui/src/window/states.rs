use super::StudioWindow;
use crate::playback::SoundState;
use crate::sources::Bar;
use crate::strings::fl;
use crate::{ReadOnly, SaveState, State};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::Typeset;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, Styled, div, px,
};
use gpui_component::{Icon, Sizable, spinner::Spinner};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    OpenAgain,
    SaveAgain,
    UseTheirs,
    KeepMine,
    PlayAgain,
    SoundAgain,
    Undo,
    TakeBack,
    Dismiss,
    FindFile,
    ChooseAnother,
    Remove,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum MadeFrom {
    #[default]
    Unsaid,
    Showing,
    Said,
}

impl MadeFrom {
    pub(super) fn said(&mut self) {
        if *self == MadeFrom::Showing {
            *self = MadeFrom::Said;
        }
    }
}

struct Notice {
    message: SharedString,
    misfit: Option<SharedString>,
    is_wrong: bool,
    is_busy: bool,
    fixes: Vec<Fix>,
}

fn centred() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .p(px(32.))
}

fn misfit_line(words: SharedString, cx: &Context<StudioWindow>) -> Stateful<Div> {
    let t = tokens(cx).clone();
    div()
        .id("misfit")
        .accessible(Role::Alert, words.clone())
        .typeset(t.type_scale.footer)
        .text_color(t.destructive)
        .child(words)
}

impl StudioWindow {
    pub fn opened_by_export(&mut self, cx: &mut Context<Self>) {
        if self.made_from == MadeFrom::Unsaid {
            self.made_from = MadeFrom::Showing;
            cx.notify();
        }
    }

    pub fn says_made_from(&self) -> bool {
        self.made_from == MadeFrom::Showing
    }

    pub fn fix(&mut self, fix: Fix, cx: &mut Context<Self>) {
        match fix {
            Fix::OpenAgain => self.session.update(cx, |s, cx| s.try_again(cx)),
            Fix::SaveAgain => self.session.update(cx, |s, cx| s.save_now(cx)),
            Fix::UseTheirs => self.session.update(cx, |s, cx| s.take_theirs(cx)),
            Fix::KeepMine => self.session.update(cx, |s, cx| s.keep_mine(cx)),
            Fix::PlayAgain => self.playback.update(cx, |p, cx| p.try_again(cx)),
            Fix::SoundAgain => self.playback.update(cx, |p, cx| p.make_sound_again(cx)),
            Fix::Undo => {
                self.session.update(cx, |s, cx| s.undo(cx));
            }
            Fix::TakeBack => self.session.update(cx, |s, cx| s.take_back_agents(cx)),
            Fix::Dismiss => {
                self.made_from.said();
                cx.notify();
            }
            Fix::FindFile => self.sources.update(cx, |s, cx| s.find_file(cx)),
            Fix::ChooseAnother => self.sources.update(cx, |s, cx| s.choose_another(cx)),
            Fix::Remove => self.sources.update(cx, |s, cx| s.remove(cx)),
        }
    }

    pub(super) fn has_failed(&self, cx: &Context<Self>) -> bool {
        let session = self.session.read(cx);
        match session.state() {
            State::Failed(_) => true,
            State::ReadOnly(_) => session.document().is_none(),
            State::Opening | State::Ready => false,
        }
    }

    fn fix_button(&self, fix: Fix, cx: &mut Context<Self>) -> EditorButton {
        let (id, label) = match fix {
            Fix::OpenAgain => ("open-again", fl!("studio-try-again")),
            Fix::SaveAgain => ("save-again", fl!("studio-try-again")),
            Fix::PlayAgain => ("play-again", fl!("studio-try-again")),
            Fix::SoundAgain => ("sound-again", fl!("studio-try-again")),
            Fix::UseTheirs => ("use-theirs", fl!("studio-use-theirs")),
            Fix::KeepMine => ("keep-mine", fl!("studio-keep-mine")),
            Fix::Undo => ("undo-empty", fl!("studio-undo")),
            Fix::TakeBack => ("take-back", fl!("studio-undo")),
            Fix::Dismiss => ("made-from-ok", fl!("studio-made-from-ok")),
            Fix::FindFile => ("find-file", fl!("studio-find-file")),
            Fix::ChooseAnother => ("choose-another", fl!("studio-choose-another")),
            Fix::Remove => ("remove-missing", fl!("studio-remove")),
        };
        EditorButton::new(id)
            .kind(ButtonKind::Bordered)
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| this.fix(fix, cx)))
    }

    pub(super) fn message(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let session = self.session.read(cx);
        let blocked = match session.state() {
            State::Failed(why) => Some(why.clone()),
            State::ReadOnly(why) if session.document().is_none() => Some(why.message()),
            _ => None,
        };
        if let Some(why) = blocked {
            let lost = self.sources.read(cx).bar(cx);
            let find = |bar: &Bar| self.fix_button(Fix::FindFile, cx).disabled(bar.is_busy);
            let finding = lost.as_ref().map(find);
            let close = EditorButton::new("close")
                .kind(ButtonKind::Bordered)
                .label(fl!("studio-close"))
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
            let buttons = div()
                .flex()
                .gap(px(8.))
                .child(close)
                .child(self.fix_button(Fix::OpenAgain, cx))
                .children(finding);
            let misfit = lost.as_ref().and_then(|bar| bar.misfit.clone());
            return Some(
                self.words(Some(IconName::TriangleAlert), why, cx)
                    .children(
                        misfit.map(|words| misfit_line(words, cx).max_w(px(440.)).text_center()),
                    )
                    .child(buttons)
                    .into_any_element(),
            );
        }
        let opening = *session.state() == State::Opening;
        let is_empty = session.document().is_some_and(|doc| doc.clips.is_empty());
        if is_empty && !opening {
            let undo = session
                .undo_step()
                .is_some()
                .then(|| self.fix_button(Fix::Undo, cx));
            let words = self.words(None, fl!("studio-no-video").into(), cx);
            return Some(words.children(undo).into_any_element());
        }
        let waiting = !self.canvas.read(cx).has_picture() && self.playback_problem(cx).is_none();
        (opening || waiting).then(|| {
            let t = tokens(cx).clone();
            let words = fl!("studio-opening");
            centred()
                .child(Spinner::new().large().color(t.text_secondary))
                .child(
                    div()
                        .id("opening")
                        .accessible(Role::ProgressIndicator, words.clone())
                        .typeset(t.type_scale.footer)
                        .text_color(t.text_secondary)
                        .child(words),
                )
                .into_any_element()
        })
    }

    fn words(&self, icon: Option<IconName>, words: SharedString, cx: &Context<Self>) -> Div {
        let t = tokens(cx).clone();
        centred()
            .children(icon.map(|icon| Icon::new(icon).size(px(34.)).text_color(t.text_secondary)))
            .child(
                div()
                    .id("message")
                    .accessible(Role::Alert, words.clone())
                    .max_w(px(440.))
                    .text_center()
                    .text_size(px(13.))
                    .text_color(t.text_secondary)
                    .child(words),
            )
    }

    fn playback_problem(&self, cx: &Context<Self>) -> Option<SharedString> {
        self.playback.read(cx).problem(cx)
    }

    /// One at a time, the one that could lose work first.
    fn trouble(&self, cx: &Context<Self>) -> Option<Notice> {
        let session = self.session.read(cx);
        let wrong = |message, fixes: &[Fix]| {
            Some(Notice {
                message,
                misfit: None,
                is_wrong: true,
                is_busy: false,
                fixes: fixes.to_vec(),
            })
        };
        match session.save_state() {
            Some(state @ SaveState::Conflict) => {
                let message = self.problem.clone().or_else(|| state.message());
                return wrong(message?, &[Fix::UseTheirs, Fix::KeepMine]);
            }
            Some(SaveState::Failed(why)) => return wrong(why.clone(), &[Fix::SaveAgain]),
            _ => {}
        }
        if let State::ReadOnly(why) = session.state() {
            session.document()?;
            let fixes = match why {
                ReadOnly::Held(_) => vec![Fix::OpenAgain],
                ReadOnly::Newer { .. } => Vec::new(),
            };
            return Some(Notice {
                message: why.message(),
                misfit: None,
                is_wrong: false,
                is_busy: false,
                fixes,
            });
        }
        let has_opened = session.document().is_some();
        if let Some(bar) = self.sources.read(cx).bar(cx).filter(|_| has_opened) {
            return Some(Notice {
                message: bar.message,
                misfit: bar.misfit,
                is_wrong: true,
                is_busy: bar.is_busy,
                fixes: bar.fixes,
            });
        }
        if let Some(problem) = self.playback_problem(cx) {
            return wrong(problem, &[Fix::PlayAgain]);
        }
        match self.playback.read(cx).sound() {
            SoundState::Failed(why) => wrong(why.clone(), &[Fix::SoundAgain]),
            SoundState::Ready | SoundState::Preparing(_) => self.quiet(cx),
        }
    }

    fn quiet(&self, cx: &Context<Self>) -> Option<Notice> {
        let (message, fix) = if self.says_agent_changed(cx) {
            (fl!("studio-agent-changed"), Fix::TakeBack)
        } else if self.says_made_from() {
            (fl!("studio-made-from"), Fix::Dismiss)
        } else {
            return None;
        };
        Some(Notice {
            message: message.into(),
            misfit: None,
            is_wrong: false,
            is_busy: false,
            fixes: vec![fix],
        })
    }

    pub(super) fn notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let notice = self.trouble(cx)?;
        let t = tokens(cx).clone();
        let (icon, colour) = if notice.is_wrong {
            (IconName::TriangleAlert, t.destructive)
        } else if matches!(notice.fixes[..], [Fix::Dismiss | Fix::TakeBack]) {
            (IconName::Info, t.text_secondary)
        } else {
            (IconName::Lock, t.text_secondary)
        };
        let fixes: Vec<_> = notice
            .fixes
            .iter()
            .map(|fix| self.fix_button(*fix, cx).disabled(notice.is_busy))
            .collect();
        Some(
            div()
                .id("notice")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .min_h(px(48.))
                .px(px(16.))
                .py(px(8.))
                .bg(t.window)
                .border_b(t.metrics.hairline)
                .border_color(t.border)
                .child(Icon::new(icon).size(px(16.)).flex_none().text_color(colour))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .flex_1()
                        .min_w_0()
                        .typeset(t.type_scale.footer)
                        .text_color(t.text)
                        .child(
                            div()
                                .id("notice-words")
                                .accessible(Role::Alert, notice.message.clone())
                                .child(notice.message),
                        )
                        .children(notice.misfit.map(|words| misfit_line(words, cx))),
                )
                .children(fixes)
                .into_any_element(),
        )
    }
}
