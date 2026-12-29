mod job;
mod look;
mod making;
mod save;
mod script;
mod speech;
mod words;

pub use job::Now;
pub(super) use look::CaptionInk;
pub(crate) use look::captions_shown;
pub use save::{Saver, Subtitles};
pub use script::Script;
pub(crate) use script::{Text, WordRun, cuts, frame_from};
pub use speech::{Asked, Speech};

use super::rows::{column, reason};
use super::{Inspector, Tab};
use crate::export::Ended;
use crate::strings::fl;
use crate::timeline::CaptionsWanted;
use es_model::studio::{EditDocument, SourceId, Transcript};
use es_project::{corrected, not_transcribed, with_sound};
use es_store::Paths;
use es_studio::ops::CaptionsEnable;
use es_ui::components::{Segment, Segmented, rows};
use es_ui::tokens::Tokens;
use es_whisper::models::{Model, State};
use futures::FutureExt;
use futures::channel::oneshot;
use gpui::{
    AnyElement, App, AppContext, AsyncApp, Context, Entity, IntoElement, ParentElement,
    SharedString, Styled, Task, WeakEntity, Window,
};
use job::{Order, Stop, Trouble};
use speech::OnThisComputer;
use std::io;
use std::rc::Rc;
use std::sync::Arc;

struct Listening {
    now: Option<Now>,
    stop: Stop,
    ended: Ended,
    _task: Task<()>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.press();
    }
}

struct Said {
    words: SharedString,
    is_wrong: bool,
}

pub(super) struct Captions {
    speech: Arc<dyn Speech>,
    saver: Saver,
    models: [State; Model::ALL.len()],
    model: Option<Model>,
    /// Until one is chosen here, the document's.
    language: Option<Option<String>>,
    listening: Option<Listening>,
    is_making_again: bool,
    said: Option<Said>,
    shows_words: bool,
    script: Entity<Script>,
}

impl Captions {
    pub fn new(paths: &Paths, script: Entity<Script>) -> Self {
        Captions {
            speech: Arc::new(OnThisComputer(paths.clone())),
            saver: Rc::new(save::ask_where),
            models: [State::Absent; Model::ALL.len()],
            model: None,
            language: None,
            listening: None,
            is_making_again: false,
            said: None,
            shows_words: false,
            script,
        }
    }

    fn state(&self, model: Model) -> State {
        self.models[model as usize]
    }

    fn model(&self) -> Model {
        let is_there = |model: &Model| self.state(*model) == State::Ready;
        let there = || Model::PREFERRED.into_iter().find(is_there);
        self.model.or_else(there).unwrap_or_default()
    }
}

impl Inspector {
    pub fn set_speech(&mut self, speech: Arc<dyn Speech>, cx: &mut Context<Self>) {
        self.captions.speech = speech;
        self.look_for_models();
        cx.notify();
    }

    pub(super) fn look_for_models(&mut self) {
        let speech = &self.captions.speech;
        self.captions.models = Model::ALL.map(|model| speech.state(model));
    }

    pub fn set_quality(&mut self, model: Model, cx: &mut Context<Self>) {
        self.captions.model = Some(model);
        cx.notify();
    }

    pub fn set_language(&mut self, language: Option<String>, cx: &mut Context<Self>) {
        self.captions.language = Some(language);
        cx.notify();
    }

    pub fn captions_now(&self) -> Option<Now> {
        self.captions.listening.as_ref()?.now
    }

    pub fn is_listening(&self) -> bool {
        self.captions.listening.is_some()
    }

    pub fn captions_said(&self) -> Option<&SharedString> {
        self.captions.said.as_ref().map(|said| &said.words)
    }

    pub fn is_making_again(&self) -> bool {
        self.captions.is_making_again
    }

    pub fn make_again(&mut self, asks: bool, cx: &mut Context<Self>) {
        self.captions.is_making_again = asks;
        self.captions.said = None;
        self.look_for_models();
        self.scroll_to_top();
        cx.notify();
    }

    pub fn script(&self) -> &Entity<Script> {
        &self.captions.script
    }

    pub fn show_words(&mut self, shows: bool, cx: &mut Context<Self>) {
        self.captions.shows_words = shows;
        self.scroll_to_top();
        cx.notify();
    }

    pub(crate) fn do_for_captions(
        &mut self,
        wanted: &CaptionsWanted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show(Tab::Captions, cx);
        self.captions.is_making_again = false;
        self.show_words(matches!(wanted, CaptionsWanted::Typing(_)), cx);
        match wanted {
            CaptionsWanted::Typing(run) => self.captions.script.update(cx, |script, cx| {
                script.choose_run(run, cx);
                script.start_typing(window, cx);
            }),
            CaptionsWanted::Subtitles(kind) => {
                self.scroll.scroll_to_bottom();
                self.save_subtitles(*kind, cx);
            }
        }
    }

    pub(super) fn choose_words_of_the_selected(&self, cx: &mut Context<Self>) {
        let run = self.timeline.read(cx).words_selected(cx);
        if let Some(run) = run.filter(|_| self.tab == Tab::Captions) {
            let script = &self.captions.script;
            script.update(cx, |script, cx| script.choose_run(&run, cx));
        }
    }

    pub(crate) fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let script = &self.captions.script;
        script.update(cx, |script, cx| script.keep_typed(cx));
    }

    pub(super) fn look_or_words(&self, cx: &mut Context<Self>) -> AnyElement {
        let names = [fl!("studio-script-look"), fl!("studio-captions-words")];
        Segmented::new(
            "captions-shown",
            fl!("studio-script-shown"),
            names.map(Segment::text),
        )
        .selected(usize::from(self.captions.shows_words))
        .on_select(cx.processor(|this, i: usize, _, cx| this.show_words(i == 1, cx)))
        .into_any_element()
    }

    fn has_words_open(&self, cx: &App) -> bool {
        let captions = &self.captions;
        let is_open = self.tab == Tab::Captions && captions.shows_words;
        is_open && !captions.is_making_again && self.transcript(cx).is_some()
    }

    pub(crate) fn find_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_words_open(cx) {
            let script = &self.captions.script;
            script.update(cx, |script, cx| script.start_finding(window, cx));
        }
    }

    /// It scrolls by itself, so it takes the place of all the rows.
    pub(super) fn script_pane(&self, t: &Tokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_words_open(cx) {
            return None;
        }
        let head = column(rows::GAP)
            .flex_none()
            .p(t.metrics.inspector_padding)
            .child(self.look_or_words(cx))
            .children(self.why_not(cx).map(|why| reason(why, t)));
        let pane = column(gpui::px(0.)).flex_1().min_h_0().child(head);
        Some(pane.child(self.script().clone()).into_any_element())
    }

    pub(super) fn transcript<'a>(&self, cx: &'a App) -> Option<&'a Transcript> {
        self.session.read(cx).transcript()
    }

    pub(super) fn has_captions(&self, document: &EditDocument, cx: &App) -> bool {
        self.can_edit(cx) && document.captions.enabled && self.transcript(cx).is_some()
    }

    fn language(&self, document: &EditDocument) -> Option<String> {
        let chosen = self.captions.language.clone();
        chosen.unwrap_or_else(|| document.captions.language.clone())
    }

    fn not_heard(&self, document: &EditDocument, cx: &App) -> Vec<SourceId> {
        let transcript = self.transcript(cx);
        transcript.map_or_else(Vec::new, |t| not_transcribed(document, t))
    }

    fn corrections(&self, document: &EditDocument, cx: &App) -> usize {
        let transcript = self.transcript(cx);
        transcript.map_or(0, |t| corrected(t, &with_sound(document)))
    }

    pub fn make_captions(&mut self, cx: &mut Context<Self>) {
        if let Some(document) = self.document(cx) {
            self.listen(with_sound(&document), true, cx);
        }
    }

    pub fn listen_to_the_rest(&mut self, cx: &mut Context<Self>) {
        if let Some(document) = self.document(cx) {
            self.listen(self.not_heard(&document, cx), false, cx);
        }
    }

    fn listen(&mut self, sources: Vec<SourceId>, is_all: bool, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let can_listen = self.can_edit(cx) && self.captions.speech.can_listen();
        if self.is_listening() || sources.is_empty() || !can_listen {
            return;
        }
        let asked = Asked {
            model: self.captions.model(),
            language: self.language(&document),
        };
        let order = Order {
            speech: self.captions.speech.clone(),
            project: self.session.read(cx).dir().to_path_buf(),
            sources,
            asked: asked.clone(),
        };
        let stop = Stop::default();
        let stopping = stop.clone();
        let (end, ended) = oneshot::channel();
        let task = cx.spawn(async move |this, cx| {
            let result = work(&this, order, is_all, stopping, cx).await;
            let _ = this.update(cx, |this, cx| {
                this.listened(&result, is_all.then_some(asked.language), cx);
            });
            let _ = end.send(());
        });
        self.captions.said = None;
        self.captions.listening = Some(Listening {
            now: None,
            stop,
            ended: ended.shared(),
            _task: task,
        });
        cx.notify();
    }

    fn listened(
        &mut self,
        result: &Result<bool, Trouble>,
        language: Option<Option<String>>,
        cx: &mut Context<Self>,
    ) {
        self.captions.listening = None;
        self.look_for_models();
        let said = match result {
            Ok(true) => None,
            Ok(false) => words::trouble(&Trouble::NoWords),
            Err(trouble) => {
                tracing::info!(?trouble, "no captions were made");
                words::trouble(trouble)
            }
        };
        self.captions.said = said.map(|words| Said {
            words,
            is_wrong: true,
        });
        if let (Ok(_), Some(language)) = (result, language) {
            self.captions.is_making_again = false;
            self.captions.language = None;
            self.show_new_captions(language, cx);
        }
        cx.notify();
    }

    fn show_new_captions(&mut self, language: Option<String>, cx: &mut Context<Self>) {
        let shown = self.document(cx);
        let is_so = shown.is_some_and(|d| d.captions.enabled && d.captions.language == language);
        if !is_so {
            let op = CaptionsEnable {
                enabled: true,
                language: Some(language),
            };
            self.change(fl!("studio-step-captions-make"), op, cx);
        }
    }

    /// Resolves once nothing of the work is left.
    pub fn stop_captions(&mut self, cx: &mut Context<Self>) -> Option<Ended> {
        let listening = self.captions.listening.as_ref()?;
        listening.stop.press();
        cx.notify();
        Some(listening.ended.clone())
    }
}

/// `false` when no words were found, which is kept only for sound that nobody listened to before.
async fn work(
    this: &WeakEntity<Inspector>,
    order: Order,
    is_all: bool,
    stop: Stop,
    cx: &mut AsyncApp,
) -> Result<bool, Trouble> {
    let gone = |_| Trouble::Stopped;
    let session = this
        .read_with(cx, |this, _| this.session.clone())
        .map_err(gone)?;
    // A video that was just added is not in the file until it is saved.
    let saved = session.update(cx, |session, cx| {
        session.save_now(cx);
        session.lend(cx)
    });
    let file = saved.await.ok_or(Trouble::Stopped)?;
    session.update(cx, |session, cx| session.give_back(file, cx));

    let (tell, told) = async_channel::unbounded();
    let stopping = stop.clone();
    let thread = std::thread::Builder::new()
        .name("es-captions".to_owned())
        .spawn(move || job::run(&order, &tell, &stopping))
        .map_err(Trouble::Thread)?;
    while let Ok(now) = told.recv().await {
        let _ = this.update(cx, |this, cx| {
            if let Some(listening) = &mut this.captions.listening {
                listening.now = Some(now);
                cx.notify();
            }
        });
    }
    let crashed = |_| Err(Trouble::Thread(io::Error::other("the thread crashed")));
    let ending = cx.background_spawn(async move { thread.join().unwrap_or_else(crashed) });
    let heard = ending.await?;
    if stop.is_pressed() {
        return Err(Trouble::Stopped);
    }
    let has_words = heard.iter().any(|heard| heard.has_words());
    if is_all && !has_words {
        return Err(Trouble::NoWords);
    }
    let lent = session.update(cx, |session, cx| session.lend(cx));
    let file = lent.await.ok_or(Trouble::Stopped)?;
    let saving = cx.background_spawn(async move {
        let kept = heard
            .iter()
            .try_for_each(|heard| file.save_transcript(heard));
        (file, kept)
    });
    let (file, kept) = saving.await;
    session.update(cx, |session, cx| session.give_back(file, cx));
    let read = this.update(cx, |this, cx| {
        this.playback
            .update(cx, |playback, cx| playback.read_again(cx))
    });
    if let Some(read) = read.map_err(gone)? {
        let _ = read.await;
    }
    kept?;
    Ok(has_words)
}
