mod job;
mod panel;
mod view;
mod words;

pub use job::Now;
pub(crate) use words::{bytes, sentence};

use crate::playback::CACHE;
use crate::strings::fl;
use crate::window::StudioWindow;
use crate::{State, StudioEvent, StudioSession};
use es_app::share::{PopoverHost, WindowPopover};
use es_engine::export::{self, Done, Error, Step, chapters, outcome};
use es_media::{Encoder, working_encoders};
use es_model::studio::{EditDocument, ExportFormat, ExportSettings};
use es_store::{Paths, naming};
use es_studio::ops::{Batch, ExportSet};
use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::Shared;
use gpui::{
    AppContext, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Task, WeakEntity, Window,
};
use gpui_component::input::InputState;
use job::Order;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub type Ended = Shared<oneshot::Receiver<()>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareRequested(pub PathBuf);

impl EventEmitter<ShareRequested> for Export {}

/// Dropping it stops the export.
struct Running {
    doc: Arc<EditDocument>,
    now: Now,
    cancel: Arc<AtomicBool>,
    ended: Ended,
    _task: Task<()>,
}

impl Running {
    fn is_stopping(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct Finished {
    done: Done,
    /// Only for a video that YouTube takes, and only a list that it takes.
    chapters: Option<String>,
    copied: bool,
}

enum Phase {
    Choosing,
    Running(Running),
    Finished(Finished),
    Failed(SharedString),
}

pub struct Export {
    studio: WeakEntity<StudioWindow>,
    session: Entity<StudioSession>,
    paths: Paths,
    encoders: Option<Vec<Encoder>>,
    finding: Option<Task<()>>,
    phase: Phase,
    is_open: bool,
    waits: bool,
    /// Opened by an export that ended, so the focus stays where the user has it.
    came_by_itself: bool,
    /// For a project that cannot be changed.
    own: Option<ExportSettings>,
    /// The rev this visit's last change made; while it is current, the next change joins its undo step.
    visit: Option<u64>,
    focus: FocusHandle,
    name: Option<Entity<InputState>>,
    share: Option<WindowPopover>,
    _subscription: Subscription,
}

impl Export {
    pub(crate) fn new(
        studio: WeakEntity<StudioWindow>,
        session: Entity<StudioSession>,
        paths: Paths,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(&session, |this, _, event: &StudioEvent, cx| {
            match event {
                StudioEvent::DocumentChanged(_) if !this.is_open => this.forget_result(),
                StudioEvent::DocumentChanged(_) => {}
                StudioEvent::StateChanged => this.own = None,
                _ => return,
            }
            cx.notify();
        });
        Export {
            studio,
            session,
            paths,
            encoders: None,
            finding: None,
            phase: Phase::Choosing,
            is_open: false,
            waits: false,
            came_by_itself: false,
            own: None,
            visit: None,
            focus: cx.focus_handle(),
            name: None,
            share: None,
            _subscription: subscription,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn now(&self) -> Option<Now> {
        match &self.phase {
            Phase::Running(running) => Some(running.now),
            _ => None,
        }
    }

    pub fn done(&self) -> Option<&Done> {
        match &self.phase {
            Phase::Finished(finished) => Some(&finished.done),
            _ => None,
        }
    }

    pub fn failure(&self) -> Option<&SharedString> {
        match &self.phase {
            Phase::Failed(why) => Some(why),
            _ => None,
        }
    }

    pub fn can_open(&self, cx: &Context<Self>) -> bool {
        let document = self.session.read(cx).document();
        self.now().is_none() && !self.waits && document.is_some_and(|doc| !doc.clips.is_empty())
    }

    pub(crate) fn wait_for_the_crop(&mut self, waits: bool, cx: &mut Context<Self>) {
        if self.waits != waits {
            self.waits = waits;
            if waits && self.is_open {
                self.close(cx);
            }
            cx.notify();
        }
    }

    fn document(&self, cx: &Context<Self>) -> Option<EditDocument> {
        let mut doc = EditDocument::clone(self.session.read(cx).document()?);
        if let Some(own) = &self.own {
            doc.export = own.clone();
        }
        Some(doc)
    }

    pub fn settings(&self, cx: &Context<Self>) -> Option<ExportSettings> {
        let saved = || Some(self.session.read(cx).document()?.export.clone());
        self.own.clone().or_else(saved)
    }

    pub(crate) fn has_focus(&self, window: &Window) -> bool {
        self.is_open && self.focus.is_focused(window)
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open {
            self.close(cx);
        } else if self.can_open(cx) {
            self.name_field(window, cx);
            self.find_encoders(cx);
            self.came_by_itself = false;
            self.is_open = true;
            cx.notify();
        }
    }

    pub fn set_share(&mut self, host: WindowPopover, cx: &mut Context<Self>) {
        self.share = Some(host);
        cx.notify();
    }

    pub fn share(&mut self, cx: &mut Context<Self>) {
        if self.share.is_some()
            && let Some(path) = self.done().map(|done| done.path.clone())
        {
            cx.emit(ShareRequested(path));
        }
    }

    pub(crate) fn is_sharing(&self) -> bool {
        self.share.as_ref().is_some_and(WindowPopover::is_open)
    }

    fn stop_sharing(&self, cx: &mut Context<Self>) {
        if let Some(host) = &self.share {
            host.close(cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.stop_sharing(cx);
        self.is_open = false;
        self.own = None;
        if self.visit.take().is_some() {
            self.session.update(cx, |s, _| s.end_drag());
        }
        cx.notify();
    }

    fn name_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let name = self.session.read(cx).name();
        let make = || cx.new(|cx| InputState::new(window, cx).default_value(name));
        self.name.get_or_insert_with(make).clone()
    }

    pub fn set_name(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = name.to_owned();
        self.name_field(window, cx)
            .update(cx, |field, cx| field.set_value(name, window, cx));
    }

    pub fn focus_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.name_field(window, cx);
        window.focus(&field.focus_handle(cx), cx);
    }

    fn find_encoders(&mut self, cx: &mut Context<Self>) {
        if self.encoders.is_some() || self.finding.is_some() {
            return;
        }
        let finding = cx.background_spawn(async { working_encoders() });
        self.finding = Some(cx.spawn(async move |this, cx| {
            let found = finding.await;
            let _ = this.update(cx, |this, cx| this.set_encoders(found, cx));
        }));
    }

    pub fn set_encoders(&mut self, found: Vec<Encoder>, cx: &mut Context<Self>) {
        self.encoders = Some(found);
        self.finding = None;
        cx.notify();
    }

    /// `true` until it is known, so that nothing is shown as missing for a moment.
    pub fn can_make(&self, format: ExportFormat) -> bool {
        let Some(found) = &self.encoders else {
            return true;
        };
        let has = |encoder| found.contains(&encoder);
        match format {
            ExportFormat::Mp4 => has(Encoder::X264) || has(Encoder::NvencH264),
            ExportFormat::WebmAv1 => has(Encoder::SvtAv1),
            ExportFormat::WebmVp9 => has(Encoder::Vp9),
            ExportFormat::Gif => true,
        }
    }

    pub fn set(&mut self, settings: ExportSettings, cx: &mut Context<Self>) {
        if self.settings(cx).as_ref() == Some(&settings) {
            return;
        }
        if let State::ReadOnly(_) = self.session.read(cx).state() {
            self.own = Some(settings);
            cx.notify();
            return;
        }
        let batch = Batch {
            label: Some(fl!("studio-step-export")),
            ..Batch::new([ExportSet::from(&settings).into()])
        };
        let visit = self.visit;
        let changed = self.session.update(cx, |session, cx| {
            if session.document().map(|doc| doc.rev) != visit {
                session.end_drag();
            }
            session.drag(&batch, cx)?;
            Ok::<_, crate::EditError>(session.document().map(|doc| doc.rev))
        });
        match changed {
            Ok(rev) => self.visit = rev,
            Err(error) => tracing::warn!(%error, "the export settings were not changed"),
        }
        cx.notify();
    }

    fn file_name(&self, format: ExportFormat, cx: &Context<Self>) -> String {
        let ext = words::extension(format);
        let typed = self.name.as_ref().map(|field| field.read(cx).value());
        let project = self.session.read(cx).name();
        typed
            .and_then(|name| naming::typed_name(&name, ext))
            .or_else(|| naming::typed_name(&project, ext))
            .unwrap_or_else(|| format!("easyshot.{ext}"))
    }

    pub fn can_start(&self, cx: &Context<Self>) -> bool {
        let doc = self.document(cx);
        let ready = matches!(self.phase, Phase::Choosing) && self.can_open(cx);
        ready && doc.is_some_and(|doc| self.can_make(doc.export.format) && outcome(&doc).is_ok())
    }

    pub fn start(&mut self, cx: &mut Context<Self>) {
        if !self.can_start(cx) {
            return;
        }
        let Some(doc) = self.document(cx) else {
            return;
        };
        let folder = self.session.read(cx).dir().to_path_buf();
        let order = Order {
            name: self.file_name(doc.export.format, cx),
            doc: doc.clone(),
            work: folder.join(CACHE),
            folder,
            videos: self.paths.videos_dir(),
            encoders: self.encoders.clone(),
            first_chapter: fl!("studio-export-first-chapter"),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tell, told) = async_channel::unbounded();
        let thread = std::thread::Builder::new()
            .name("es-export".to_owned())
            .spawn(move || job::run(&order, tell, &stop));
        let (end, ended) = oneshot::channel();
        let task = cx.spawn(async move |this, cx| {
            while let Ok(now) = told.recv().await {
                let _ = this.update(cx, |this, cx| this.told(now, cx));
            }
            let crashed = |_| Err(io::Error::other("the export crashed").into());
            let ending = cx.background_spawn(async move {
                let thread = thread.map_err(Error::from)?;
                thread.join().unwrap_or_else(crashed)
            });
            let result = ending.await;
            let _ = this.update(cx, |this, cx| this.ended(result, cx));
            let _ = end.send(());
        });
        self.phase = Phase::Running(Running {
            doc: Arc::new(doc),
            now: Now {
                step: Step::Sound,
                whole: 0.0,
            },
            cancel,
            ended: ended.shared(),
            _task: task,
        });
        self.close(cx);
    }

    fn told(&mut self, now: Now, cx: &mut Context<Self>) {
        if let Phase::Running(running) = &mut self.phase
            && running.now != now
        {
            running.now = now;
            cx.notify();
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Phase::Running(running) = &self.phase {
            running.cancel.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    pub(crate) fn is_stopping(&self) -> bool {
        matches!(&self.phase, Phase::Running(running) if running.is_stopping())
    }

    /// Resolves once the thread is gone and has taken its unfinished files with it.
    pub(crate) fn ending(&self) -> Option<Ended> {
        match &self.phase {
            Phase::Running(running) => Some(running.ended.clone()),
            _ => None,
        }
    }

    fn ended(&mut self, result: export::Result<Done>, cx: &mut Context<Self>) {
        let Phase::Running(running) = &self.phase else {
            return;
        };
        let doc = running.doc.clone();
        self.phase = match result {
            Ok(done) => Phase::Finished(Finished {
                chapters: chapters(&doc, &fl!("studio-export-first-chapter"))
                    .ok()
                    .filter(|made| made.enough && doc.export.format != ExportFormat::Gif)
                    .map(|made| made.text),
                done,
                copied: false,
            }),
            Err(Error::Cancelled) => Phase::Choosing,
            Err(error) => {
                tracing::warn!(%error, "the video was not exported");
                Phase::Failed(words::sentence(&error, &doc).into())
            }
        };
        let studio = self.studio.upgrade();
        if !studio.is_some_and(|studio| studio.read(cx).is_asking()) {
            self.show_result(cx);
        }
        cx.notify();
    }

    pub(crate) fn show_result(&mut self, cx: &mut Context<Self>) {
        if matches!(self.phase, Phase::Finished(_) | Phase::Failed(_)) {
            self.came_by_itself = true;
            self.is_open = true;
            cx.notify();
        }
    }

    fn forget_result(&mut self) {
        if matches!(self.phase, Phase::Finished(_) | Phase::Failed(_)) {
            self.phase = Phase::Choosing;
        }
    }

    pub fn choose_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_result();
        self.stop_sharing(cx);
        self.is_open = false;
        self.toggle(window, cx);
        if self.is_open {
            window.focus(&self.focus, cx);
        }
    }

    fn show_in_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(done) = self.done() {
            cx.reveal_path(&done.path);
        }
    }

    pub fn copy_chapters(&mut self, cx: &mut Context<Self>) {
        if let Phase::Finished(finished) = &mut self.phase
            && let Some(chapters) = &finished.chapters
        {
            cx.write_to_clipboard(ClipboardItem::new_string(chapters.clone()));
            finished.copied = true;
            cx.notify();
        }
    }

    /// `false` when Enter belongs to the control that has the focus.
    pub(crate) fn on_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let field = self.name.as_ref().map(|field| field.focus_handle(cx));
        let typing = field.is_some_and(|field| field.is_focused(window));
        let is_ours = typing || self.focus.is_focused(window);
        if is_ours {
            self.start(cx);
        }
        is_ours
    }
}
