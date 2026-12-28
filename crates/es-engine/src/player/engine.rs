use super::clock::Clock;
use super::composer::{Composer, Upright};
use super::reels::{Access, Pace, Reading, Reels};
use super::shared::{Event, Inbox, Shared, Transport};
use super::sound::{MakeSink, Sound};
use super::timeline::{Edit, Timeline};
use super::{PlayerError, Seek, Shown, State};
use es_compose::{FrameFormat, PictureProblem};
use es_media::{Frame, FrameIndex};
use es_model::studio::{SourceId, Ticks};
use es_studio::TimeMap;
use std::collections::HashMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::{Duration, Instant};

const SHORT_SIDE: u32 = 1080;
const RESTART_WHEN_BEHIND: Duration = Duration::from_millis(500);
const STEP: usize = 8;
/// Opening a file reads all of it, so it starts this long before its first clip plays.
const OPEN_AHEAD: Duration = Duration::from_secs(3);
const SHORTEST_WAIT: Duration = Duration::from_millis(1);

struct Still {
    edit: u64,
    frame: i64,
    source: SourceId,
    keyframe: bool,
    picture: Pin<Box<dyn Future<Output = es_media::Result<Frame>> + Send>>,
}

#[derive(Default)]
struct SoundFile {
    path: Option<PathBuf>,
    id: u64,
    opening: bool,
    error: Option<String>,
}

pub(super) struct Engine {
    shared: Arc<Shared>,
    folder: PathBuf,
    sink: MakeSink,
    edit: Option<Edit>,
    map: Option<TimeMap>,
    timeline: Option<Box<Timeline>>,
    edits: u64,
    short_side: u32,
    stale: bool,
    planning: bool,
    clock: Clock,
    playing: bool,
    dragging: bool,
    frame: i64,
    early_seek: Option<(i64, Seek)>,
    reels: Reels,
    held: HashMap<SourceId, (usize, Upright)>,
    still: Option<Still>,
    composer: Composer,
    drawn: Option<(u64, i64, bool)>,
    latest: Option<Arc<Shown>>,
    sound: SoundFile,
    drawing: Option<String>,
    left_out: Option<(PathBuf, PictureProblem)>,
    thread: Option<String>,
    waiting: bool,
    wake_at: Option<Instant>,
}

impl Engine {
    pub fn new(shared: Arc<Shared>, folder: PathBuf, sink: MakeSink) -> Engine {
        Engine {
            reels: Reels::new(shared.clone()),
            shared,
            folder,
            sink,
            edit: None,
            map: None,
            timeline: None,
            edits: 0,
            short_side: SHORT_SIDE,
            stale: false,
            planning: false,
            clock: Clock::new(),
            playing: false,
            dragging: false,
            frame: 0,
            early_seek: None,
            held: HashMap::new(),
            still: None,
            composer: Composer::leaving_out_pictures(),
            drawn: None,
            latest: None,
            sound: SoundFile::default(),
            drawing: None,
            left_out: None,
            thread: None,
            waiting: false,
            wake_at: None,
        }
    }

    pub fn run(mut self) {
        while let Some(inbox) = self.shared.wait(self.wake_at) {
            self.take(inbox);
            self.waiting = false;
            self.wake_at = None;
            self.plan();
            self.step();
            let state = self.state();
            self.shared.show(state, self.latest.clone());
        }
    }

    fn take(&mut self, inbox: Inbox) {
        for event in inbox.events {
            self.event(event);
        }
        if let Some(pixels) = inbox.short_side {
            self.short_side = pixels;
            if let Some(edit) = self.edit.as_mut().filter(|e| e.short_side != pixels) {
                edit.short_side = pixels;
                self.stale = true;
            }
        }
        if let Some((doc, records)) = inbox.edit {
            for source in self.reels.set_files(&doc, &self.folder) {
                self.held.remove(&source);
                self.still.take_if(|still| still.source == source);
            }
            self.map = Some(TimeMap::new(&doc));
            self.edit = Some(Edit {
                doc,
                records,
                short_side: self.short_side,
            });
            self.stale = true;
            if let Some((frame, seek)) = self.early_seek.take() {
                self.seek(frame, seek);
            }
            if !self.clock.running() {
                let end = self.last_start();
                if self.clock.now() > end {
                    self.clock.move_to(end);
                }
            }
        }
        if let Some(wav) = inbox.sound {
            self.set_sound(wav);
        }
        if let Some(rate) = inbox.rate.filter(|&r| r != self.clock.rate()) {
            self.clock.set_rate(rate.clamp(1, 4));
        }
        for transport in inbox.transport {
            match transport {
                Transport::Play => self.play(),
                Transport::Pause => {
                    self.playing = false;
                    self.clock.hold();
                }
                Transport::Seek(frame, seek) => self.seek(frame, seek),
            }
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Planned(timeline) => {
                self.planning = false;
                self.timeline = Some(timeline);
                self.edits += 1;
            }
            Event::Opened {
                source,
                path,
                decoder,
            } => self.reels.opened(source, path, decoder),
            Event::Sound { id, sound } => {
                if id != self.sound.id {
                    self.shared.close(sound);
                    return;
                }
                self.sound.opening = false;
                match sound {
                    Ok(sound) => self.swap_sound(Some(sound)),
                    Err(error) => self.lose_sound(error),
                }
            }
            Event::SoundEnded(id) if id == self.sound.id => self.clock.sound_ended(),
            Event::SoundFailed(id, error) if id == self.sound.id => self.lose_sound(error),
            Event::SoundEnded(_) | Event::SoundFailed(..) => {}
        }
    }

    fn set_sound(&mut self, wav: Option<PathBuf>) {
        if wav == self.sound.path && self.sound.error.is_none() {
            return;
        }
        self.sound = SoundFile {
            path: wav.clone(),
            id: self.sound.id + 1,
            opening: wav.is_some(),
            error: None,
        };
        let Some(wav) = wav else {
            self.swap_sound(None);
            return;
        };
        let (id, sink) = (self.sound.id, self.sink.clone());
        let started = self.shared.background(move |shared| {
            Some(Event::Sound {
                id,
                sound: Sound::open(&wav, id, &sink, shared),
            })
        });
        if let Err(error) = started {
            self.lose_sound(error.to_string());
        }
    }

    fn swap_sound(&mut self, sound: Option<Sound>) {
        if let Some(old) = self.clock.set_sound(sound) {
            self.shared.close(old);
        }
    }

    fn lose_sound(&mut self, error: String) {
        tracing::warn!(error, "the sound is not played");
        self.sound.id += 1;
        self.sound.opening = false;
        self.sound.error = Some(error);
        self.swap_sound(None);
    }

    fn play(&mut self) {
        self.reels.forget_failures();
        self.composer.retry();
        self.dragging = false;
        if !self.playing && self.map.is_some() && self.clock.now() >= self.last_start() {
            self.clock.move_to(Ticks::ZERO);
        }
        self.playing = true;
    }

    fn seek(&mut self, frame: i64, seek: Seek) {
        let Some(map) = &self.map else {
            self.early_seek = Some((frame, seek));
            return;
        };
        let last = (map.frames() - 1).max(0);
        let at = map.fps().frame_start(frame.clamp(0, last));
        self.clock.move_to(at);
        self.dragging = seek == Seek::Drag;
    }

    fn last_start(&self) -> Ticks {
        self.map.as_ref().map_or(Ticks::ZERO, |map| {
            map.fps().frame_start((map.frames() - 1).max(0))
        })
    }

    fn plan(&mut self) {
        let Some(edit) = self.edit.as_ref().filter(|_| self.stale && !self.planning) else {
            return;
        };
        let (edit, folder) = (edit.clone(), self.folder.clone());
        let started = self
            .shared
            .background(move |_| Some(Event::Planned(Box::new(Timeline::new(&edit, &folder)))));
        self.stale = false;
        self.planning = started.is_ok();
        self.thread = started.err().map(|e| e.to_string());
    }

    fn step(&mut self) {
        let Some(map) = &self.map else {
            return;
        };
        let (fps, length) = (map.fps(), map.frames());
        if length == 0 {
            self.playing = false;
            self.frame = 0;
            self.clock.move_to(Ticks::ZERO);
            self.still = None;
            self.latest = None;
            self.drawn = None;
            return;
        }
        if self.clock.running() && self.clock.now() >= fps.frame_start(length) {
            self.playing = false;
            self.clock.move_to(fps.frame_start(length - 1));
        }
        let frame = fps.frame_at(self.clock.now()).clamp(0, length - 1);
        self.frame = frame;
        self.waiting = true;
        let source = self.moment(frame).map(|(source, _)| source);
        // While a new timeline is planned, the old one can lack this frame or name a source that is gone.
        if let Some(source) = source.filter(|&s| self.reels.file(s).is_some()) {
            if self.playing && !self.dragging {
                self.roll(frame, source);
            } else {
                self.rest(frame, source);
                if !(self.waiting || self.dragging || self.planning || self.stale) {
                    self.prime(frame, source);
                }
            }
        }
        if self.clock.running() {
            let wait = self.clock.until(fps.frame_start(frame + 1));
            self.wake_at = Some(Instant::now() + wait.max(SHORTEST_WAIT));
        }
    }

    fn moment(&self, frame: i64) -> Option<(SourceId, Ticks)> {
        let (_, time) = self.timeline.as_ref()?.map.source_at(frame)?;
        Some((time.source, time.at))
    }

    fn rest(&mut self, frame: i64, source: SourceId) {
        loop {
            let index = match self.reels.access(source) {
                Access::Ready(index) => index,
                Access::Opening => return,
                Access::Failed => return self.draw(frame, source, true),
            };
            let Some((_, at)) = self.moment(frame) else {
                return;
            };
            let nearest = index.nearest(at);
            let want = if self.dragging {
                index.keyframe_near(at)
            } else {
                nearest
            };
            let is_drawn = |exact| self.drawn == Some((self.edits, frame, exact));
            if is_drawn(true) || (self.dragging && is_drawn(false)) {
                self.waiting = false;
                return;
            }
            let held = self.held.get(&source).map(|h| h.0);
            if held == Some(nearest) || held == Some(want) {
                return self.draw(frame, source, held == Some(nearest));
            }
            if self.still.is_none() {
                let at = index.time(want).unwrap_or_default();
                let Some(pending) = self.reels.still(source, at, self.dragging) else {
                    return;
                };
                self.still = Some(Still {
                    edit: self.edits,
                    frame,
                    source,
                    keyframe: self.dragging,
                    picture: Box::pin(pending.recv()),
                });
            }
            let Some(still) = &mut self.still else {
                return;
            };
            let Poll::Ready(result) = self.reels.poll(still.picture.as_mut()) else {
                return;
            };
            let Some(still) = self.still.take() else {
                return;
            };
            match result {
                Ok(picture) => {
                    let got = picture.index;
                    self.hold(still.source, picture);
                    let current = still.edit == self.edits && still.keyframe == self.dragging;
                    if current && (still.frame == frame || self.dragging) {
                        let exact = !still.keyframe
                            || self
                                .moment(still.frame)
                                .is_some_and(|(of, at)| of == source && index.nearest(at) == got);
                        self.draw(still.frame, still.source, exact);
                        if still.frame == frame {
                            return;
                        }
                    }
                }
                Err(es_media::Error::Superseded) => {}
                Err(error) => self.reels.fail(still.source, error),
            }
        }
    }

    fn roll(&mut self, frame: i64, source: SourceId) {
        self.still = None;
        match self.reels.access(source) {
            Access::Opening => return,
            Access::Failed => self.draw(frame, source, true),
            Access::Ready(index) => {
                let Some((want, pace)) = self.pace(frame, &index) else {
                    return;
                };
                match self.reels.read(source, want, &pace) {
                    Reading::Ready(picture) => {
                        self.hold(source, picture);
                        self.draw(frame, source, true);
                    }
                    Reading::Failed => self.draw(frame, source, true),
                    Reading::Late => {
                        if self.held.get(&source).is_some_and(|h| h.0 == want) {
                            self.draw(frame, source, true);
                            self.waiting = !self.clock.running();
                        }
                        if !self.clock.running() {
                            return;
                        }
                    }
                }
            }
        }
        if self.sound.opening && !self.clock.running() {
            self.waiting = true;
            return;
        }
        self.clock.start();
        self.prime(frame, source);
    }

    fn pace(&self, frame: i64, index: &FrameIndex) -> Option<(usize, Pace)> {
        let map = &self.timeline.as_ref()?.map;
        let (_, clip) = map.clip_at(frame)?;
        let at = map.source_at(frame)?.1.at;
        let want = index.nearest(at);
        if !self.clock.running() {
            return Some((
                want,
                Pace {
                    start: want,
                    allowed: STEP,
                    patient: false,
                },
            ));
        }
        let speed = u128::from(clip.speed.percent()) * u128::from(self.clock.rate());
        let after = |time: Duration| {
            let ticks = time.as_nanos() * speed * 9 / 10_000_000;
            index.nearest(at + Ticks(ticks as i64))
        };
        let last = index.nearest(map.source_at(clip.output().end - 1)?.1.at);
        let latency = self.reels.latency();
        let pace = Pace {
            start: after(latency + latency / 4).min(last).max(want),
            allowed: (after(RESTART_WHEN_BEHIND) - want).max(STEP),
            patient: true,
        };
        Some((want, pace))
    }

    fn prime(&mut self, frame: i64, playing: SourceId) {
        let Some(map) = self.timeline.as_ref().map(|t| &t.map) else {
            return;
        };
        let Some((clip_number, clip)) = map.clip_at(frame) else {
            return;
        };
        let later = &map.clips()[clip_number + 1..];
        let Some(next) = later.first() else {
            return;
        };
        let ahead = OPEN_AHEAD.as_secs_f64() * f64::from(self.clock.rate()) * map.fps().as_f64();
        for clip in later {
            if clip.first_frame > frame + ahead as i64 {
                break;
            }
            self.reels.access(clip.span.source);
        }
        let (last, first) = (clip.output().end - 1, next.first_frame);
        let (Some((_, last)), Some((source, first))) = (self.moment(last), self.moment(first))
        else {
            return;
        };
        if self.reels.file(source).is_none() {
            return;
        }
        let Access::Ready(index) = self.reels.access(source) else {
            return;
        };
        let (last, first) = (index.nearest(last), index.nearest(first));
        if source == playing && (last..=last + STEP).contains(&first) {
            return;
        }
        self.reels.prime(source, first);
    }

    fn hold(&mut self, source: SourceId, picture: Frame) {
        let index = picture.index;
        if self.held.get(&source).is_some_and(|h| h.0 == index) {
            return;
        }
        let rotation = self.reels.file(source).map_or(0, |f| f.rotation);
        self.held
            .insert(source, (index, Upright::new(picture, rotation)));
    }

    fn draw(&mut self, frame: i64, source: SourceId, exact: bool) {
        self.waiting = false;
        let now = Some((self.edits, frame, exact));
        if self.drawn == now {
            return;
        }
        let Some(timeline) = &self.timeline else {
            return;
        };
        let black = Upright::black();
        let picture = match self.held.get(&source) {
            Some((_, picture)) if self.reels.failed(source).is_none() => picture,
            _ => &black,
        };
        let plan = timeline.planner.plan(frame);
        self.drawn = now;
        match self
            .composer
            .draw(&plan, &[(source, picture)], FrameFormat::Bgra)
        {
            Ok(drawn) => {
                self.drawing = None;
                self.left_out = self.composer.left_out().cloned();
                self.latest = Some(Arc::new(Shown {
                    frame,
                    width: drawn.width,
                    height: drawn.height,
                    bgra: drawn.data,
                    exact,
                }));
            }
            Err(error) => {
                tracing::warn!(%error, frame, "a frame cannot be drawn");
                self.drawing = Some(error.to_string());
            }
        }
    }

    fn state(&self) -> State {
        State {
            playing: self.playing,
            frame: self.frame,
            length: self.map.as_ref().map_or(0, TimeMap::frames),
            busy: self.waiting || self.planning || self.stale,
            error: self.error(),
        }
    }

    fn error(&self) -> Option<PlayerError> {
        let here = self.moment(self.frame).map(|(source, _)| source);
        let source = here
            .and_then(|source| Some((source, self.reels.failed(source)?)))
            .or_else(|| {
                self.reels
                    .failures()
                    .map(|(id, e)| (*id, e))
                    .min_by_key(|f| f.0)
            })
            .map(|(source_id, error)| PlayerError::Source {
                source_id,
                error: error.clone(),
            });
        source
            .or_else(|| self.drawing.clone().map(PlayerError::Drawing))
            .or_else(|| {
                let (path, why) = self.left_out.clone()?;
                Some(PlayerError::Picture { path, why })
            })
            .or_else(|| self.sound.error.clone().map(PlayerError::Sound))
            .or_else(|| self.thread.clone().map(PlayerError::Thread))
    }
}
