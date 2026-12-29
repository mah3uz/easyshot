use super::{Inspector, Now, words};
use crate::export::bytes;
use crate::inspector::rows::{
    DIMMED, choice_row, column, drop_button, group, note, reason, refused, title,
};
use crate::progress::{Progress, cancel_button};
use crate::strings::fl;
use es_model::studio::EditDocument;
use es_project::with_sound;
use es_ui::components::{ButtonKind, EditorButton, HasMenu, Menu, MenuEntry, Segment, Segmented};
use es_ui::tokens::Tokens;
use es_whisper::models::{Model, State};
use gpui::{
    Anchor, AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, div, px,
};

fn named(model: Model) -> (String, String) {
    match model {
        Model::Fast => (
            fl!("studio-captions-fast"),
            fl!("studio-captions-fast-help"),
        ),
        Model::Standard => (
            fl!("studio-captions-standard"),
            fl!("studio-captions-standard-help"),
        ),
        Model::Best => (
            fl!("studio-captions-best"),
            fl!("studio-captions-best-help"),
        ),
    }
}

impl Inspector {
    fn to_download(&self) -> Option<String> {
        let model = self.captions.model();
        match self.captions.state(model) {
            State::Ready => None,
            State::Absent => Some(bytes(model.size())),
            State::Partial { bytes: there } => Some(bytes(model.size().saturating_sub(there))),
        }
    }

    pub(super) fn quality(
        &self,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = self.captions.model();
        let size = |model: Model| match self.captions.state(model) {
            State::Ready => fl!("studio-captions-model-there"),
            _ => bytes(model.size()),
        };
        let segments = Model::ALL.map(|model| {
            let (name, _) = named(model);
            Segment::text(name).help(size(model))
        });
        let choice = Segmented::new("captions-quality", fl!("studio-captions-quality"), segments)
            .selected(chosen as usize)
            .disabled(!can_change)
            .on_select(cx.processor(|this, i: usize, _, cx| {
                this.set_quality(Model::ALL[i], cx);
            }));
        let sizes = Model::ALL.map(|model| note(size(model), t).flex_1().text_center());
        let sizes = div().flex().children(sizes);
        choice_row(choice, t)
            .child(sizes)
            .child(note(named(chosen).1, t))
            .into_any_element()
    }

    pub(super) fn languages(
        &self,
        document: &EditDocument,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = self.language(document);
        let shown = words::language(chosen.as_deref());
        let label = fl!("studio-captions-language");
        let button = drop_button("captions-language", label.clone(), shown, false, t);
        let this = cx.weak_entity();
        let menu = move |_: &mut gpui::App| {
            let choice = |code: Option<&'static str>| {
                let this = this.clone();
                MenuEntry::new(words::language(code))
                    .checked(chosen.as_deref() == code)
                    .on_click(move |_, _, cx| {
                        let language = code.map(str::to_owned);
                        let _ = this.update(cx, |this, cx| this.set_language(language, cx));
                    })
            };
            let all = words::LANGUAGES.map(Some);
            Menu::new().item(choice(None)).items(all.map(choice))
        };
        let button = match can_change {
            true => button.tab_index(0).drop_menu(Anchor::TopLeft, menu),
            false => button.opacity(DIMMED).into_any_element(),
        };
        group(label, t).child(button).into_any_element()
    }

    pub(super) fn progress(&self, t: &Tokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let listening = self.captions.listening.as_ref()?;
        let now = listening.now;
        let progress = Progress {
            is_stopping: listening.stop.is_pressed(),
            done: now.map_or(0., Now::done),
            words: match now {
                _ if listening.stop.is_pressed() => fl!("studio-export-stopping"),
                Some(Now::Downloading { .. }) => fl!("studio-captions-downloading"),
                Some(Now::Listening(_)) => fl!("studio-captions-listening"),
                None => fl!("studio-captions-starting"),
            },
        };
        let below = match now {
            Some(Now::Downloading { bytes: there, of }) => fl!(
                "studio-captions-downloaded",
                there = bytes(there),
                of = bytes(of)
            ),
            _ => fl!("studio-captions-go-on"),
        };
        let spoken = match progress.share() {
            Some(share) => format!("{} {share}", progress.words),
            None => progress.words.clone(),
        };
        let cancel = cancel_button("captions-cancel", fl!("studio-captions-cancel")).on_click(
            cx.listener(|this, _, _, cx| {
                this.stop_captions(cx);
            }),
        );
        let bar = progress.bar("captions-progress", spoken, cancel, t);
        let row = column(t.metrics.row_spacing);
        Some(row.child(bar).child(note(below, t)).into_any_element())
    }

    pub(super) fn said(&self, t: &Tokens) -> Option<AnyElement> {
        let said = self.captions.said.as_ref()?;
        Some(match said.is_wrong {
            true => refused(said.words.clone(), t),
            false => reason(said.words.clone(), t),
        })
    }

    fn why_no_captions(&self, document: &EditDocument) -> Option<String> {
        if with_sound(document).is_empty() {
            Some(fl!("studio-captions-no-sound"))
        } else if !self.captions.speech.can_listen() {
            Some(fl!("studio-captions-processor"))
        } else {
            None
        }
    }

    pub(super) fn making_rows(
        &self,
        document: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let is_again = self.captions.is_making_again;
        let mut rows = Vec::new();
        if is_again {
            let corrected = self.corrections(document, cx);
            let loses = match corrected {
                0 => fl!("studio-captions-again-loses"),
                words => fl!("studio-captions-again-loses-words", words = words),
            };
            let head = column(t.metrics.row_spacing)
                .child(title(fl!("studio-captions-again-title"), t))
                .child(note(loses, t));
            rows.push(head.into_any_element());
        } else {
            rows.push(note(fl!("studio-captions-about"), t).into_any_element());
        }
        if let Some(progress) = self.progress(t, cx) {
            rows.push(progress);
            return rows;
        }
        let why = self.why_no_captions(document);
        let can_make = self.can_edit(cx) && why.is_none();
        rows.extend(why.map(|why| reason(why, t)));
        rows.push(self.quality(can_make, t, cx));
        rows.push(self.languages(document, can_make, t, cx));
        let label = match self.to_download() {
            Some(size) => fl!("studio-captions-download-and-make", size = size),
            None => fl!("studio-captions-make"),
        };
        let make = EditorButton::new("captions-make")
            .kind(ButtonKind::Prominent)
            .label(label)
            .disabled(!can_make)
            .on_click(cx.listener(|this, _, _, cx| this.make_captions(cx)));
        let cancel = is_again.then(|| {
            EditorButton::new("captions-again-cancel")
                .kind(ButtonKind::Bordered)
                .label(fl!("studio-cancel"))
                .on_click(cx.listener(|this, _, _, cx| this.make_again(false, cx)))
        });
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(make)
            .children(cancel);
        let end = column(t.metrics.row_spacing)
            .child(buttons)
            .children(self.said(t));
        rows.push(end.into_any_element());
        rows
    }

    pub(super) fn not_heard_row(
        &self,
        document: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sources = self.not_heard(document, cx);
        if sources.is_empty() {
            return None;
        }
        let names = sources.iter().filter_map(|id| document.source(*id));
        let names: Vec<_> = names
            .map(|s| s.path.file_name().unwrap_or_default().to_string_lossy())
            .collect();
        let words = fl!("studio-captions-not-heard", names = names.join(", "));
        let label = match self.to_download() {
            Some(size) => fl!("studio-captions-download-and-listen", size = size),
            None => fl!("studio-captions-listen"),
        };
        let can_listen = self.can_edit(cx) && self.captions.speech.can_listen();
        let listen = EditorButton::new("captions-listen")
            .kind(ButtonKind::Bordered)
            .label(label)
            .disabled(!can_listen)
            .on_click(cx.listener(|this, _, _, cx| this.listen_to_the_rest(cx)));
        let row = column(t.metrics.row_spacing).child(reason(words, t));
        Some(row.child(div().flex().child(listen)).into_any_element())
    }
}
