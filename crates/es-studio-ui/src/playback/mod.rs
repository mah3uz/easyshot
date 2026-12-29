mod picture;
mod sound;

pub use picture::{Quality, place};
pub(crate) use sound::CACHE;
pub use sound::{SOUND_DELAY, SoundState};

use crate::strings::fl;
use crate::window::{Canvas, CanvasEvent};
use crate::{Changes, StudioEvent, StudioSession};
use es_compose::PictureProblem;
use es_engine::player::{Output, Player, PlayerError, Records, Seek, Shown, State};
use es_model::studio::{EditDocument, FrameRate, Ticks, VideoFit};
use es_studio::TimeMap;
use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::Shared;
use gpui::{
    App, AppContext, Context, DevicePixels, Entity, EventEmitter, RenderImage, SharedString, Size,
    Subscription, Task,
};
use sound::Making;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SPEEDS: [u32; 3] = [1, 2, 4];
/// While an edge is dragged, pictures of the old size are stretched instead of planning each new size.
const RESIZE_REST: Duration = Duration::from_millis(120);
/// The player's answer to a seek can be missed when it plays on at once.
const AIM_LASTS: Duration = Duration::from_secs(1);

const NOT_IN_THE_PICTURE: Changes = Changes::AUDIO
    .union(Changes::MARKERS)
    .union(Changes::COVER_FRAME)
    .union(Changes::EXPORT)
    .union(Changes::RANGE);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackEvent {
    Changed,
    Moved,
    RecordsRead,
}

/// Where the last seek went, shown until the player says it is there, so that quick presses add up.
struct Aim {
    frame: i64,
    since: Instant,
}

pub struct Playback {
    session: Entity<StudioSession>,
    canvas: Entity<Canvas>,
    output: Output,
    player: Option<Player>,
    stopping: Option<Shared<Task<()>>>,
    state: State,
    aim: Option<Aim>,
    /// `Some(was_playing)` while the position is dragged.
    drag: Option<bool>,
    speed: u32,
    quality: Quality,
    room: Size<DevicePixels>,
    short_side: u32,
    resizing: Option<Task<()>>,
    records: Option<Arc<Records>>,
    whole: bool,
    uncropped: bool,
    given: Option<Arc<EditDocument>>,
    reading: Option<Task<()>>,
    copied: Option<Arc<Shown>>,
    copying: Option<Task<()>>,
    sound: SoundState,
    making: Option<Making>,
    /// `Some(true)` once a change waits for the end of the drag that made it.
    held: Option<bool>,
    wav: Option<PathBuf>,
    listening: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<PlaybackEvent> for Playback {}

impl Playback {
    pub(crate) fn new(
        session: Entity<StudioSession>,
        canvas: Entity<Canvas>,
        output: Output,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| {
                if let StudioEvent::DocumentChanged(changes) = event {
                    this.document_changed(*changes, cx);
                }
            }),
            cx.subscribe(&canvas, |this, _, event: &CanvasEvent, cx| {
                let CanvasEvent::Resized(room) = *event;
                this.resized(room, cx);
            }),
            cx.on_release(|this: &mut Self, cx| {
                if let Some(player) = this.player.take() {
                    cx.background_spawn(async move { drop(player) }).detach();
                }
            }),
        ];
        let mut this = Playback {
            session,
            canvas,
            output,
            player: None,
            stopping: None,
            state: State::default(),
            aim: None,
            drag: None,
            speed: 1,
            quality: Quality::default(),
            room: Size::default(),
            short_side: 0,
            resizing: None,
            records: None,
            whole: false,
            uncropped: false,
            given: None,
            reading: None,
            copied: None,
            copying: None,
            sound: SoundState::Ready,
            making: None,
            held: None,
            wav: None,
            listening: None,
            _subscriptions: subscriptions,
        };
        this.start(cx);
        this
    }

    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        if self.player.is_some() {
            return;
        }
        let (wake, woken) = async_channel::bounded(1);
        let folder = self.session.read(cx).dir().to_path_buf();
        let player = Player::new(folder, self.output, move || {
            let _ = wake.try_send(());
        });
        player.set_rate(self.speed);
        self.player = Some(player);
        self.stopping = None;
        self.short_side = 0;
        self.listening = Some(cx.spawn(async move |this, cx| {
            while woken.recv().await.is_ok() {
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        }));
        if self.document(cx).is_some() {
            self.document_changed(Changes::all(), cx);
        }
    }

    /// Ends when the player's threads have, so that the app can exit after it.
    pub(crate) fn stop(&mut self, cx: &mut Context<Self>) -> Shared<Task<()>> {
        self.making = None;
        let player = self.player.take();
        self.stopping
            .get_or_insert_with(|| cx.background_spawn(async move { drop(player) }).shared())
            .clone()
    }

    /// For a picture that is back: a player keeps what it drew without it.
    pub(crate) fn start_again(&mut self, cx: &mut Context<Self>) {
        let frame = self.frame();
        self.making = None;
        if let Some(player) = self.player.take() {
            cx.background_spawn(async move { drop(player) }).detach();
        }
        self.start(cx);
        self.seek(frame, Seek::Exact, cx);
    }

    fn document(&self, cx: &App) -> Option<Arc<EditDocument>> {
        self.session.read(cx).document().cloned()
    }

    fn fps(&self, cx: &App) -> FrameRate {
        self.document(cx).map_or(FrameRate::FPS_30, |doc| doc.fps)
    }

    fn document_changed(&mut self, changes: Changes, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        if changes.contains(Changes::WORDS) {
            self.take_words(cx);
        }
        if changes.intersects(Changes::SOURCES) || self.records.is_none() {
            drop(self.read_records(document, cx));
        } else if !NOT_IN_THE_PICTURE.contains(changes) {
            self.show_document(cx);
        }
        if changes.intersects(Changes::SOURCES | Changes::CLIPS) {
            self.set_wav(None);
        }
        if changes.intersects(Changes::SOURCES | Changes::CLIPS | Changes::AUDIO) {
            let wait = if changes == Changes::all() {
                Duration::ZERO
            } else {
                SOUND_DELAY
            };
            self.make_sound(wait, cx);
        }
    }

    fn read_records(
        &mut self,
        document: Arc<EditDocument>,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<()> {
        let folder = self.session.read(cx).dir().to_path_buf();
        let reading = cx.background_spawn(async move { es_project::records(&folder, &document) });
        let (tell, told) = oneshot::channel();
        self.reading = Some(cx.spawn(async move |this, cx| {
            let mut records = reading.await;
            let _ = this.update(cx, |this, cx| {
                let read = records.transcript.take();
                records.transcript = this.session.update(cx, |s, _| s.heard(read));
                this.records = Some(Arc::new(records));
                this.show_document(cx);
                cx.emit(PlaybackEvent::RecordsRead);
            });
            let _ = tell.send(());
        }));
        told
    }

    fn take_words(&mut self, cx: &App) {
        if let Some(records) = &self.records {
            self.records = Some(Arc::new(Records {
                sources: records.sources.clone(),
                transcript: self.session.read(cx).transcript().cloned(),
            }));
        }
    }

    /// For a transcript that is new. Ends when it is in the picture.
    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) -> Option<oneshot::Receiver<()>> {
        Some(self.read_records(self.document(cx)?, cx))
    }

    pub fn records(&self) -> Option<&Arc<Records>> {
        self.records.as_ref()
    }

    fn show_document(&mut self, cx: &mut Context<Self>) {
        let (Some(document), Some(records)) = (self.document(cx), self.records.clone()) else {
            return;
        };
        let given = self.given(&document);
        self.fit_to(&given);
        if let Some(player) = &self.player {
            // The player tells its own later, and a seek past the old end must not wait for it.
            self.state.length = TimeMap::new(&document).frames();
            self.given = Some(given.clone());
            player.set_document(given, records);
            cx.notify();
        }
    }

    pub(crate) fn show_whole(&mut self, whole: bool, cx: &mut Context<Self>) {
        if self.whole != whole {
            self.whole = whole;
            self.show_document(cx);
        }
    }

    pub(crate) fn show_uncropped(&mut self, uncropped: bool, cx: &mut Context<Self>) {
        if self.uncropped != uncropped {
            self.uncropped = uncropped;
            self.show_document(cx);
            cx.emit(PlaybackEvent::Changed);
        }
    }

    pub(crate) fn is_uncropped(&self) -> bool {
        self.uncropped
    }

    fn given(&self, document: &Arc<EditDocument>) -> Arc<EditDocument> {
        if self.uncropped {
            return Arc::new(picture::uncropped(document));
        }
        if !self.whole {
            return document.clone();
        }
        let mut whole = EditDocument::clone(document);
        whole.zoom.enabled = false;
        whole.style.fit = VideoFit::Fit;
        Arc::new(whole)
    }

    pub(crate) fn in_the_player(&self) -> Option<(Arc<EditDocument>, Arc<Records>)> {
        Some((self.given.clone()?, self.records.clone()?))
    }

    fn resized(&mut self, room: Size<DevicePixels>, cx: &mut Context<Self>) {
        self.room = room;
        if self.short_side == 0 {
            self.fit(cx);
            return;
        }
        self.resizing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESIZE_REST).await;
            let _ = this.update(cx, |this, cx| this.fit(cx));
        }));
    }

    fn fit(&mut self, cx: &mut Context<Self>) {
        if let Some(document) = self.document(cx) {
            let given = self.given(&document);
            self.fit_to(&given);
        }
    }

    fn fit_to(&mut self, document: &EditDocument) {
        let Some(player) = &self.player else {
            return;
        };
        if self.room.width.0 <= 0 || self.room.height.0 <= 0 {
            return;
        }
        let short_side = self.quality.short_side(document, self.room);
        if short_side != self.short_side {
            self.short_side = short_side;
            player.set_short_side(short_side);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(player) = &self.player else {
            return;
        };
        let (state, latest) = (player.state(), player.latest());
        let second = (self.fps(cx).as_f64() * f64::from(self.speed)).ceil() as i64;
        let at = self.frame();
        self.aim.take_if(|aim| {
            let on = if state.playing { second } else { 1 };
            (aim.frame..aim.frame + on).contains(&state.frame) || aim.since.elapsed() > AIM_LASTS
        });
        let before = std::mem::replace(&mut self.state, state);
        let only_moved = State {
            frame: self.state.frame,
            busy: self.state.busy,
            ..before
        } == self.state;
        if !only_moved {
            cx.emit(PlaybackEvent::Changed);
        } else if self.frame() != at {
            cx.emit(PlaybackEvent::Moved);
        }
        self.show(latest, cx);
    }

    fn show(&mut self, latest: Option<Arc<Shown>>, cx: &mut Context<Self>) {
        let Some(latest) = latest else {
            self.copied = None;
            self.copying = None;
            self.canvas.update(cx, |canvas, cx| canvas.show(None, cx));
            return;
        };
        let same = |shown: &Arc<Shown>| Arc::ptr_eq(shown, &latest);
        if self.copying.is_some() || self.copied.as_ref().is_some_and(same) {
            return;
        }
        self.copied = Some(latest.clone());
        let copy = cx.background_spawn(async move { picture::copy(&latest) });
        self.copying = Some(cx.spawn(async move |this, cx| {
            let image: Option<Arc<RenderImage>> = copy.await;
            let _ = this.update(cx, |this, cx| {
                this.copying = None;
                let first = !this.canvas.read(cx).has_picture();
                this.canvas.update(cx, |canvas, cx| canvas.show(image, cx));
                if first {
                    cx.emit(PlaybackEvent::Changed);
                }
                // One that came while this one was copied is next; those between are skipped.
                let latest = this.player.as_ref().and_then(Player::latest);
                this.show(latest, cx);
            });
        }));
    }

    pub fn is_playing(&self) -> bool {
        self.state.playing || self.drag == Some(true)
    }

    pub fn frame(&self) -> i64 {
        self.aim.as_ref().map_or(self.state.frame, |aim| aim.frame)
    }

    pub fn frames(&self) -> i64 {
        self.state.length
    }

    pub fn has_video(&self) -> bool {
        self.player.is_some() && self.state.length > 0
    }

    pub fn time(&self, cx: &App) -> Ticks {
        self.fps(cx).frame_start(self.frame())
    }

    pub fn length(&self, cx: &App) -> Ticks {
        self.fps(cx).frame_start(self.state.length)
    }

    pub fn shown(&self) -> Option<&Arc<Shown>> {
        self.copied.as_ref()
    }

    pub fn speed(&self) -> u32 {
        self.speed
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    pub fn sound(&self) -> &SoundState {
        &self.sound
    }

    pub fn play(&mut self, cx: &mut Context<Self>) {
        self.set_playing(true, cx);
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        self.set_playing(false, cx);
    }

    pub fn play_or_pause(&mut self, cx: &mut Context<Self>) {
        self.set_playing(!self.is_playing(), cx);
    }

    fn set_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        let Some(player) = self.player.as_ref().filter(|_| self.state.length > 0) else {
            return;
        };
        if let Some(was_playing) = &mut self.drag {
            *was_playing = playing;
        } else if playing {
            player.play();
        } else {
            player.pause();
        }
        self.state.playing = playing && self.drag.is_none();
        cx.emit(PlaybackEvent::Changed);
    }

    pub fn play_faster(&mut self, cx: &mut Context<Self>) {
        let speed = if self.is_playing() {
            let faster = SPEEDS.into_iter().find(|s| *s > self.speed);
            faster.unwrap_or(self.speed)
        } else {
            SPEEDS[0]
        };
        self.set_speed(speed, cx);
        self.play(cx);
    }

    pub fn set_speed(&mut self, speed: u32, cx: &mut Context<Self>) {
        self.speed = speed;
        if let Some(player) = &self.player {
            player.set_rate(speed);
        }
        cx.emit(PlaybackEvent::Changed);
    }

    pub fn set_quality(&mut self, quality: Quality, cx: &mut Context<Self>) {
        self.quality = quality;
        self.fit(cx);
        cx.emit(PlaybackEvent::Changed);
    }

    pub fn seek(&mut self, frame: i64, seek: Seek, cx: &mut Context<Self>) {
        let Some(player) = self.player.as_ref().filter(|_| self.state.length > 0) else {
            return;
        };
        let frame = frame.clamp(0, self.state.length - 1);
        player.seek(frame, seek);
        self.aim = Some(Aim {
            frame,
            since: Instant::now(),
        });
        cx.emit(PlaybackEvent::Moved);
    }

    pub fn step(&mut self, frames: i64, cx: &mut Context<Self>) {
        if self.is_playing() {
            self.pause(cx);
        }
        self.seek(self.frame() + frames, Seek::Exact, cx);
    }

    pub fn skip(&mut self, seconds: i64, cx: &mut Context<Self>) {
        let to = self.time(cx) + Ticks(seconds * Ticks::PER_SECOND);
        self.seek(self.fps(cx).nearest_frame(to), Seek::Exact, cx);
    }

    pub fn go_to_start(&mut self, cx: &mut Context<Self>) {
        self.seek(0, Seek::Exact, cx);
    }

    pub fn go_to_end(&mut self, cx: &mut Context<Self>) {
        self.seek(self.state.length - 1, Seek::Exact, cx);
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn drag_to(&mut self, frame: i64, cx: &mut Context<Self>) {
        if !self.has_video() {
            return;
        }
        if self.drag.is_none() {
            let was_playing = self.state.playing;
            self.pause(cx);
            self.drag = Some(was_playing);
        }
        if frame != self.frame() || self.aim.is_none() {
            self.seek(frame, Seek::Drag, cx);
        }
    }

    pub fn end_drag(&mut self, cx: &mut Context<Self>) {
        let Some(was_playing) = self.drag.take() else {
            return;
        };
        self.seek(self.frame(), Seek::Exact, cx);
        if was_playing {
            self.play(cx);
        }
        cx.emit(PlaybackEvent::Changed);
    }

    pub(crate) fn problem(&self, cx: &App) -> Option<SharedString> {
        let error = self.state.error.as_ref()?;
        let message = match error {
            PlayerError::Source { source_id, error } => {
                let document = self.document(cx);
                let source = document.as_ref().and_then(|doc| doc.source(*source_id));
                let path = source.map(|s| s.path.display().to_string());
                let name = path.unwrap_or_default();
                match error {
                    es_media::Error::NotFound(_) => fl!("studio-file-missing", name = name),
                    es_media::Error::Damaged(_) => fl!("studio-file-damaged", name = name),
                    error => {
                        let reason = error.to_string();
                        fl!("studio-file-unplayable", name = name, reason = reason)
                    }
                }
            }
            PlayerError::Picture { path, why } => {
                let name = path.file_name().unwrap_or(path.as_os_str());
                let name = name.display().to_string();
                match why {
                    PictureProblem::File(ErrorKind::NotFound) => {
                        fl!("studio-file-missing", name = name)
                    }
                    why => fl!("studio-not-used", name = name, reason = why.to_string()),
                }
            }
            PlayerError::Sound(reason) => fl!("studio-sound-unplayable", reason = reason.clone()),
            PlayerError::Drawing(reason) | PlayerError::Thread(reason) => {
                fl!("studio-picture-unplayable", reason = reason.clone())
            }
        };
        Some(message.into())
    }

    /// Playing makes the player open its files again; the pause and the seek keep the place.
    pub(crate) fn try_again(&mut self, cx: &mut Context<Self>) {
        let Some(player) = &self.player else {
            return;
        };
        player.set_sound(self.wav.clone());
        player.play();
        if !self.state.playing {
            player.pause();
            self.seek(self.frame(), Seek::Exact, cx);
        }
    }
}
