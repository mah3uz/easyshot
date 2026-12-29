mod missing;
mod view;
mod words;

pub(crate) use missing::Bar;
pub use missing::{Missing, What};

use crate::inspector::Inspector;
use crate::playback::Playback;
use crate::strings::fl;
use crate::timeline::{Found, Incoming, Landing, Spot, Timeline};
use crate::window::{Canvas, part_at};
use crate::{EditError, Item, SaveState, State, StudioEvent, StudioSession};
use es_model::PointerLevel;
use es_model::studio::SourceId;
use es_project::{
    At, Error, ImageFound, Keep, Project, ProjectFile, SoundFound, append, check_image, check_sound,
};
use es_render::picture::{PictureFile, PictureProblem};
use es_studio::ops::Editor;
use gpui::{
    App, AppContext, AsyncApp, Context, Entity, PathPromptOptions, Pixels, Point, SharedString,
    Subscription, Task, WeakEntity, Window,
};
use std::collections::HashSet;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Videos,
    Images,
    Sounds,
    Music,
    Replacement,
    OtherImage,
    LostVideo,
    LostImage,
    LostSound,
}

type Check<T> = fn(&Path, &Path) -> Result<T, Error>;
type Use<T> = Box<dyn FnOnce(&mut Timeline, &T, &mut Context<Timeline>) -> Result<(), EditError>>;
pub type Chooser = Rc<dyn Fn(Wanted, &mut App) -> Task<Vec<PathBuf>>>;

#[derive(Debug, Clone)]
pub struct Adding {
    pub name: String,
    pub number: usize,
    pub of: usize,
    is_cancelled: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnderFiles {
    Images,
    Free,
    Videos,
}

pub struct Sources {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    canvas: Entity<Canvas>,
    timeline: Entity<Timeline>,
    inspector: Entity<Inspector>,
    chooser: Chooser,
    adding: Option<Adding>,
    refused: Vec<SharedString>,
    under_files: Option<UnderFiles>,
    named: Vec<Missing>,
    missing: Vec<Missing>,
    looking: Option<Task<()>>,
    is_relinking: bool,
    misfit: Option<SharedString>,
    _subscriptions: [Subscription; 5],
}

fn ask_for_files(wanted: Wanted, cx: &mut App) -> Task<Vec<PathBuf>> {
    let prompt = match wanted {
        Wanted::Videos => fl!("studio-choose-videos"),
        Wanted::Images => fl!("studio-choose-images"),
        Wanted::Sounds => fl!("studio-choose-sounds"),
        Wanted::Music => fl!("studio-choose-music"),
        Wanted::Replacement => fl!("studio-choose-sound"),
        Wanted::OtherImage => fl!("studio-choose-image"),
        Wanted::LostVideo => fl!("studio-choose-lost-video"),
        Wanted::LostImage => fl!("studio-choose-lost-image"),
        Wanted::LostSound => fl!("studio-choose-lost-sound"),
    };
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: matches!(wanted, Wanted::Videos | Wanted::Images | Wanted::Sounds),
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

enum Read {
    Video(SourceId),
    Image(ImageFound),
    Sound(SoundFound),
}

/// By what is in it, also when it is a picture that cannot be used.
fn is_an_image(file: &Path) -> bool {
    use PictureProblem::{Damaged, Moving, TooLarge};
    match PictureFile::open(file) {
        Ok(_) => true,
        Err(why) => matches!(why, Damaged | Moving | TooLarge),
    }
}

fn read(project: &mut Project, file: &Path, wanted: Wanted) -> Result<Read, Error> {
    let sound = |project: &Project| check_sound(project.file.dir(), file).map(Read::Sound);
    if wanted == Wanted::Sounds {
        return sound(project);
    }
    if wanted == Wanted::Images || is_an_image(file) {
        return check_image(project.file.dir(), file).map(Read::Image);
    }
    let mut goes_on = |_, _| ControlFlow::Continue(());
    match append(project, file, Keep::Link, At::End, &mut goes_on) {
        Ok(done) => Ok(Read::Video(done.source)),
        Err(Error::SoundOnly(_)) => sound(project),
        Err(error) => Err(error),
    }
}

/// Every video goes into a copy of the document first, so that all files come into the real one as one step.
async fn check(
    this: &WeakEntity<Sources>,
    mut project: Project,
    files: Vec<PathBuf>,
    wanted: Wanted,
    is_cancelled: &AtomicBool,
    cx: &mut AsyncApp,
) -> Checked {
    let (mut added, mut refused) = (Vec::new(), Vec::new());
    for (i, file) in files.into_iter().enumerate() {
        if is_cancelled.load(Ordering::Relaxed) {
            break;
        }
        let name = words::name(&file);
        let _ = this.update(cx, |this, cx| this.now_adding(i, name.clone(), cx));
        let work = cx.background_spawn(async move {
            let done = read(&mut project, &file, wanted);
            (project, done)
        });
        let (back, done) = work.await;
        project = back;
        match done {
            Ok(done) => added.push(done),
            Err(error) => {
                tracing::warn!(%error, "a file was not added");
                refused.push(words::refusal(name, &error));
            }
        }
    }
    let doc = project.editor.document();
    let tracks = |id| doc.audio.tracks.iter().filter(|t| t.source == id).count();
    let found = added.into_iter().filter_map(|read| match read {
        Read::Video(id) => Some(Found::Video {
            source: doc.source(id)?.clone(),
            sound_tracks: tracks(id),
        }),
        Read::Image(image) => Some(Found::Image(image)),
        Read::Sound(sound) => Some(Found::Sound(sound)),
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
        canvas: Entity<Canvas>,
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
            cx.subscribe(&timeline, |this, _, event, cx| this.asked(event, cx)),
            cx.subscribe(&inspector, |this, _, event, cx| this.asked(event, cx)),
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
            canvas,
            timeline,
            inspector,
            chooser: Rc::new(ask_for_files),
            adding: None,
            refused: Vec::new(),
            under_files: None,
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
        let missing: HashSet<_> = self.missing.iter().filter_map(|m| m.what.lost()).collect();
        let why = self.why_no_more(cx);
        self.timeline
            .update(cx, |t, cx| t.follow_files(missing, why, cx));
        cx.notify();
    }

    fn asked(&mut self, event: &Incoming, cx: &mut Context<Self>) {
        match event {
            Incoming::Videos(spot) => self.choose_videos(*spot, cx),
            Incoming::Images(frame) => self.choose(Wanted::Images, Spot::End, *frame, cx),
            Incoming::Sounds(frame) => self.choose(Wanted::Sounds, Spot::End, *frame, cx),
            Incoming::Music => self.choose_music(cx),
            Incoming::Dropped(files, spot, frame) => {
                let landing = Landing {
                    spot: *spot,
                    frame: *frame,
                    on_picture: None,
                };
                self.take(files.clone(), Wanted::Videos, landing, cx);
            }
            Incoming::Replacement(item) => self.choose_replacement(*item, cx),
        }
    }

    pub fn choose_videos(&mut self, spot: Spot, cx: &mut Context<Self>) {
        self.choose(Wanted::Videos, spot, None, cx);
    }

    pub fn choose_images(&mut self, cx: &mut Context<Self>) {
        self.choose(Wanted::Images, Spot::End, None, cx);
    }

    pub fn choose_sounds(&mut self, cx: &mut Context<Self>) {
        self.choose(Wanted::Sounds, Spot::End, None, cx);
    }

    fn choose(&mut self, wanted: Wanted, spot: Spot, frame: Option<i64>, cx: &mut Context<Self>) {
        if self.why_no_more(cx).is_some() {
            return;
        }
        let landing = Landing {
            spot,
            frame: frame.unwrap_or_else(|| self.playback.read(cx).frame()),
            on_picture: None,
        };
        let choosing = (self.chooser)(wanted, cx);
        cx.spawn(async move |this, cx| {
            let files = choosing.await;
            let _ = this.update(cx, |this, cx| this.take(files, wanted, landing, cx));
        })
        .detach();
    }

    fn choose_replacement(&mut self, item: Item, cx: &mut Context<Self>) {
        if let Item::Image(_) = item {
            let replace: Use<ImageFound> =
                Box::new(move |t, image, cx| t.replace_image(item, image, cx));
            return self.choose_one(Wanted::OtherImage, check_image, replace, cx);
        }
        let can_be = self
            .timeline
            .update(cx, |t, cx| t.can_be_replaced(item, cx));
        if can_be {
            let replace: Use<SoundFound> =
                Box::new(move |t, sound, cx| t.replace_sound(item, sound, cx));
            self.choose_one(Wanted::Replacement, check_sound, replace, cx);
        }
    }

    pub fn choose_music(&mut self, cx: &mut Context<Self>) {
        self.choose_one(
            Wanted::Music,
            check_sound,
            Box::new(Timeline::add_music),
            cx,
        );
    }

    fn choose_one<T: Send + 'static>(
        &mut self,
        wanted: Wanted,
        check: Check<T>,
        then: Use<T>,
        cx: &mut Context<Self>,
    ) {
        if self.why_no_more(cx).is_some() {
            return;
        }
        let choosing = (self.chooser)(wanted, cx);
        cx.spawn(async move |this, cx| {
            let file = choosing.await.into_iter().next();
            let _ = this.update(cx, |this, cx| {
                if let Some(file) = file {
                    this.use_one(file, check, then, cx);
                }
            });
        })
        .detach();
    }

    fn use_one<T: Send + 'static>(
        &mut self,
        file: PathBuf,
        check: Check<T>,
        then: Use<T>,
        cx: &mut Context<Self>,
    ) {
        let Some(is_cancelled) = self.start(std::slice::from_ref(&file), cx) else {
            return;
        };
        let (name, dir) = (
            words::name(&file),
            self.session.read(cx).dir().to_path_buf(),
        );
        let checking = cx.background_spawn(async move { check(&dir, &file) });
        cx.spawn(async move |this, cx| {
            let checked = checking.await;
            let _ = this.update(cx, |this, cx| {
                if is_cancelled.load(Ordering::Relaxed) {
                    return;
                }
                this.adding = None;
                match checked {
                    Ok(found) => {
                        let used = this.timeline.update(cx, |t, cx| then(t, &found, cx));
                        if let Err(error) = used {
                            this.refused.push(words::not_used(name, &error));
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, "a file was not used");
                        this.refused.push(words::refusal(name, &error));
                    }
                }
                this.tell_timeline(cx);
            });
        })
        .detach();
    }

    pub fn add(&mut self, files: Vec<PathBuf>, spot: Spot, cx: &mut Context<Self>) {
        let landing = Landing {
            spot,
            frame: self.playback.read(cx).frame(),
            on_picture: None,
        };
        self.take(files, Wanted::Videos, landing, cx);
    }

    fn drop_on_picture(&mut self, files: Vec<PathBuf>, at: Point<Pixels>, cx: &mut Context<Self>) {
        let picture = self.canvas.read(cx).place();
        let landing = Landing {
            spot: Spot::End,
            frame: self.playback.read(cx).frame(),
            on_picture: picture.map(|picture| part_at(picture, at)),
        };
        self.take(files, Wanted::Videos, landing, cx);
    }

    fn start(&mut self, files: &[PathBuf], cx: &mut Context<Self>) -> Option<Arc<AtomicBool>> {
        let first = files.first()?;
        self.refused.clear();
        if let Some(why) = self.why_no_more(cx) {
            self.refused.push(why);
            cx.notify();
            return None;
        }
        let is_cancelled = Arc::new(AtomicBool::new(false));
        self.adding = Some(Adding {
            name: words::name(first),
            number: 1,
            of: files.len(),
            is_cancelled: is_cancelled.clone(),
        });
        self.tell_timeline(cx);
        Some(is_cancelled)
    }

    fn take(
        &mut self,
        files: Vec<PathBuf>,
        wanted: Wanted,
        landing: Landing,
        cx: &mut Context<Self>,
    ) {
        let Some(is_cancelled) = self.start(&files, cx) else {
            return;
        };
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
            let checked = check(&this, project, files, wanted, &is_cancelled, cx).await;
            let (found, refused) = (checked.found, checked.refused);
            if !is_cancelled.load(Ordering::Relaxed) {
                let _ = this.update(cx, |this, cx| this.checked(&found, refused, landing, cx));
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
        landing: Landing,
        cx: &mut Context<Self>,
    ) {
        self.adding = None;
        self.refused = refused;
        if !found.is_empty() {
            let added = self
                .timeline
                .update(cx, |t, cx| t.add_found(found, landing, cx));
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
