use super::Script;
use crate::strings::fl;
use es_model::studio::WordId;
use es_studio::correct_run;
use gpui::{App, AppContext, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use std::ops::Range;

pub(super) struct Typing {
    pub words: Range<usize>,
    ids: Vec<WordId>,
    pub field: Entity<InputState>,
    _typed: Subscription,
}

impl Script {
    /// The field stands in the place of the words, so they have to be beside each other.
    pub(super) fn can_correct(&self, cx: &App) -> bool {
        let words = self.chosen().unwrap_or(self.head..self.head + 1);
        let is_there = words.end <= self.text.words.len();
        self.can_edit(cx) && is_there && self.text.is_one_paragraph(&words)
    }

    pub fn typing(&self) -> Option<&Entity<InputState>> {
        self.typing.as_ref().map(|typing| &typing.field)
    }

    pub fn start_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        self.read_again(cx);
        if !self.can_correct(cx) {
            return;
        }
        let words = self.chosen().unwrap_or(self.head..self.head + 1);
        let mut said = String::new();
        for (i, word) in self.text.words[words.clone()].iter().enumerate() {
            said.push_str(&word.text);
            if word.has_space_after && i + 1 < words.len() {
                said.push(' ');
            }
        }
        let field = cx.new(|cx| InputState::new(window, cx).default_value(said));
        let typed =
            cx.subscribe_in(
                &field,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => {
                        this.keep_typed(cx);
                        window.focus(&this.focus, cx);
                    }
                    InputEvent::Blur => this.keep_typed(cx),
                    InputEvent::Change | InputEvent::Focus => {}
                },
            );
        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        self.typing = Some(Typing {
            ids: self.text.ids(words.clone()),
            words,
            field,
            _typed: typed,
        });
        self.follows = false;
        cx.notify();
    }

    pub fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        let text = typing.field.read(cx).value();
        let label = fl!("studio-step-words-correct", words = typing.ids.len());
        self.correct(label, |t| correct_run(t, &typing.ids, &text), cx);
        cx.notify();
    }

    pub(super) fn stop_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typing = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn correct(
        &mut self,
        label: String,
        correct: impl FnOnce(&mut es_model::studio::Transcript) -> es_studio::Undo,
        cx: &mut Context<Self>,
    ) {
        let done = self
            .session
            .update(cx, |session, cx| session.correct(label, correct, cx));
        if let Err(error) = done {
            tracing::warn!(%error, "the words were not corrected");
        }
        self.is_old = true;
    }

    /// An edit from elsewhere can move the words under the field, or take them out of the video.
    pub(super) fn find_typed_words(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = &mut self.typing else {
            return;
        };
        let first = self.text.place(typing.ids[0]);
        let words = first.map(|first| first..first + typing.ids.len());
        let words = words.filter(|words| {
            words.end <= self.text.words.len() && self.text.ids(words.clone()) == typing.ids
        });
        match words {
            Some(words) => typing.words = words,
            None => {
                let this = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |this, cx| this.keep_typed(cx));
                });
            }
        }
    }
}
