mod missing;
mod view;
mod words;

pub(crate) use missing::Bar;
pub use missing::{Missing, What};

use crate::inspector::Inspector;
use crate::playback::Playback;
use crate::strings::fl;
use crate::timeline::{Found, Incoming, Spot, Timeline};
use crate::{SaveState, State, StudioEvent, StudioSession};
use es_model::PointerLevel;
use es_project::{At, Error, Keep, Project, ProjectFile, append};
use es_studio::ops::Editor;
use gpui::{
    App, AppContext, AsyncApp, Context, Entity, PathPromptOptions, SharedString, Subscription,
    Task, WeakEntity, Window,
};
use std::collections::HashSet;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Videos,
    LostVideo,
}

pub type Chooser = Rc<dyn Fn(Wanted, &mut App) -> Task<Vec<PathBuf>>>;

#[derive(Debug, Clone)]
pub struct Adding {
    pub name: String,
    pub number: usize,
    pub of: usize,
    is_cancelled: Arc<AtomicBool>,
}

pub struct Sources {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    timeline: Entity<Timeline>,
    inspector: Entity<Inspector>,
    chooser: Chooser,
    adding: Option<Adding>,
    refused: Vec<SharedString>,
    is_under_files: bool,
    named: Vec<Missing>,
    missing: Vec<Missing>,
    looking: Option<Task<()>>,
    is_relinking: bool,
    misfit: Option<SharedString>,
    _subscriptions: [Subscription; 4],
}

fn ask_for_files(wanted: Wanted, cx: &mut App) -> Task<Vec<PathBuf>> {
    let prompt = match wanted {
        Wanted::Videos => fl!("studio-choose-videos"),
        Wanted::LostVideo => fl!("studio-choose-lost-video"),
    };
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: wanted == Wanted::Videos,
        prompt: Some(prompt.into()),
    });
    cx.background_spawn(async move {
        let chosen = chosen.await.ok().and_then(Result::ok).flatten();
        chosen.unwrap_or_default()
    })
}

struct Checked {
    file: ProjectFile,
    found: Vec<Found>,
    refused: Vec<SharedString>,
}

/// Every file goes into a copy of the document first, so that all of them come into the real one as one step.
async fn check(
    this: &WeakEntity<Sources>,
    mut project: Project,
    videos: Vec<PathBuf>,
    is_cancelled: &AtomicBool,
    cx: &mut AsyncApp,
) -> Checked {
    let (mut added, mut refused) = (Vec::new(), Vec::new());
    for (i, video) in videos.into_iter().enumerate() {
        if is_cancelled.load(Ordering::Relaxed) {
            break;
        }
        let name = words::name(&video);
        let _ = this.update(cx, |this, cx| this.now_adding(i, name.clone(), cx));
        let work = cx.background_spawn(async move {
            let mut goes_on = |_, _| ControlFlow::Continue(());
            let done = append(&mut project, &video, Keep::Link, At::End, &mut goes_on);
            (project, done)
        });
        let (back, done) = work.await;
        project = back;
        match done {
            Ok(done) => added.push(done.source),
            Err(error) => {
                tracing::warn!(%error, "a video was not added");
                refused.push(words::refusal(name, &error));
            }
        }
    }
    let doc = project.editor.document();
    let tracks = |id| doc.audio.tracks.iter().filter(|t| t.source == id).count();
    let sources = added.into_iter().filter_map(|id| doc.source(id));
    let found = sources.map(|source| Found {
        source: source.clone(),
        sound_tracks: tracks(source.id),
    });
    Checked {
        found: found.collect(),
        refused,
        file: project.file,
    }
}

impl Sources {
    pub(crate) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        timeline: Entity<Timeline>,
        inspector: Entity<Inspector>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| match event {
                StudioEvent::StateChanged => {
                    this.misfit = None;
                    this.look(cx);
                    this.tell_timeline(cx);
                }
                StudioEvent::DocumentChanged(_) => this.look_for_new_names(cx),
                StudioEvent::SaveStateChanged => this.tell_timeline(cx),
                StudioEvent::SelectionChanged | StudioEvent::Problem(_) => {}
            }),
            cx.subscribe(&timeline, |this, _, event: &Incoming, cx| match event {
                Incoming::Wanted(spot) => this.choose_videos(*spot, cx),
                Incoming::Dropped(files, spot) => this.add(files.clone(), *spot, cx),
            }),
            cx.observe(&inspector, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.look(cx);
                }
            }),
        ];
        Sources {
            session,
            playback,
            timeline,
            inspector,
            chooser: Rc::new(ask_for_files),
            adding: None,
            refused: Vec::new(),
            is_under_files: false,
            named: Vec::new(),
            missing: Vec::new(),
            looking: None,
            is_relinking: false,
            misfit: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn set_chooser(&mut self, chooser: Chooser) {
        self.chooser = chooser;
    }

    pub fn adding(&self) -> Option<&Adding> {
        self.adding.as_ref()
    }

    pub fn refused(&self) -> &[SharedString] {
        &self.refused
    }

    pub fn why_no_more(&self, cx: &App) -> Option<SharedString> {
        let session = self.session.read(cx);
        match session.state() {
            State::Ready => {}
            State::Opening => return Some(fl!("studio-opening").into()),
            State::ReadOnly(why) => return Some(why.message()),
            State::Failed(why) => return Some(why.clone()),
        }
        if let Some(state @ SaveState::Conflict) = session.save_state() {
            return state.message();
        }
        let is_busy = self.adding.is_some() || self.is_relinking;
        is_busy.then(|| fl!("studio-adding-wait").into())
    }

    fn tell_timeline(&mut self, cx: &mut Context<Self>) {
        let of_source = |m: &Missing| match m.what {
            What::Source(id) => Some(id),
            _ => None,
        };
        let missing: HashSet<_> = self.missing.iter().filter_map(of_source).collect();
        let why = self.why_no_more(cx);
        self.timeline
            .update(cx, |t, cx| t.follow_sources(missing, why, cx));
        cx.notify();
    }

    pub fn choose_videos(&mut self, spot: Spot, cx: &mut Context<Self>) {
        if self.why_no_more(cx).is_some() {
            return;
        }
        let choosing = (self.chooser)(Wanted::Videos, cx);
        cx.spawn(async move |this, cx| {
            let videos = choosing.await;
            let _ = this.update(cx, |this, cx| this.add(videos, spot, cx));
        })
        .detach();
    }

    pub fn add(&mut self, videos: Vec<PathBuf>, spot: Spot, cx: &mut Context<Self>) {
        let Some(first) = videos.first() else {
            return;
        };
        self.refused.clear();
        if let Some(why) = self.why_no_more(cx) {
            self.refused.push(why);
            cx.notify();
            return;
        }
        let is_cancelled = Arc::new(AtomicBool::new(false));
        self.adding = Some(Adding {
            name: words::name(first),
            number: 1,
            of: videos.len(),
            is_cancelled: is_cancelled.clone(),
        });
        self.tell_timeline(cx);
        let session = self.session.clone();
        let lending = session.update(cx, |session, cx| session.lend(cx));
        cx.spawn(async move |this, cx| {
            let Some(file) = lending.await else {
                let _ = this.update(cx, |this, cx| this.cancel_adding(cx));
                return;
            };
            let editor = session.read_with(cx, |session, _| {
                Editor::new(
                    session
                        .document()
                        .map(|d| (**d).clone())
                        .unwrap_or_default(),
                )
            });
            let editor = match editor {
                Ok(editor) => editor,
                Err(errors) => {
                    let why = words::not_added(&Error::Invalid(errors));
                    session.update(cx, |session, cx| session.give_back(file, cx));
                    let _ = this.update(cx, |this, cx| {
                        this.cancel_adding(cx);
                        this.refused.push(why);
                    });
                    return;
                }
            };
            let project = Project {
                editor,
                file,
                pointer: PointerLevel::None,
                cursor_in_video: false,
                warnings: Vec::new(),
            };
            let checked = check(&this, project, videos, &is_cancelled, cx).await;
            let (found, refused) = (checked.found, checked.refused);
            if !is_cancelled.load(Ordering::Relaxed) {
                let _ = this.update(cx, |this, cx| this.checked(&found, refused, spot, cx));
            }
            session.update(cx, |session, cx| session.give_back(checked.file, cx));
        })
        .detach();
    }

    fn now_adding(&mut self, index: usize, name: String, cx: &mut Context<Self>) {
        if let Some(adding) = &mut self.adding {
            adding.number = index + 1;
            adding.name = name;
            cx.notify();
        }
    }

    fn checked(
        &mut self,
        found: &[Found],
        refused: Vec<SharedString>,
        spot: Spot,
        cx: &mut Context<Self>,
    ) {
        self.adding = None;
        self.refused = refused;
        if !found.is_empty() {
            let added = self
                .timeline
                .update(cx, |t, cx| t.add_clips(found, spot, cx));
            if let Err(error) = added {
                self.refused.push(words::not_added(&error));
            }
        }
        self.tell_timeline(cx);
    }

    /// The file being read is let go when its check ends; nothing of it reaches the project.
    pub fn cancel_adding(&mut self, cx: &mut Context<Self>) {
        if let Some(adding) = self.adding.take() {
            adding.is_cancelled.store(true, Ordering::Relaxed);
            self.tell_timeline(cx);
        }
    }

    pub fn forget_refused(&mut self, cx: &mut Context<Self>) {
        self.refused.clear();
        cx.notify();
    }
}
