use super::shared::{Event, Shared};
use es_media::{Decoder, Error, Frame, FrameIndex, Pending, Playback};
use es_model::studio::{EditDocument, SourceId, Ticks};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

const FIRST_LATENCY: Duration = Duration::from_millis(100);

#[derive(PartialEq)]
pub(super) struct File {
    path: PathBuf,
    pub rotation: u16,
}

pub(super) enum Access {
    Ready(Arc<FrameIndex>),
    Opening,
    Failed,
}

pub(super) enum Reading {
    Ready(Frame),
    Late,
    Failed,
}

pub(super) struct Pace {
    pub start: usize,
    pub allowed: usize,
    /// While the clock runs, a stream never starts again before its first frame came: a slow file would never get there.
    pub patient: bool,
}

type Next = Pin<Box<dyn Future<Output = (Playback, Option<es_media::Result<Frame>>)> + Send>>;

fn receive(playback: Playback) -> Next {
    Box::pin(async move {
        let frame = playback.recv().await;
        (playback, frame)
    })
}

struct Stream {
    wanted: usize,
    from: usize,
    asked: Option<Instant>,
    last: Option<Frame>,
    next: Option<Frame>,
    receiving: Option<Next>,
}

impl Stream {
    fn delivered(&self) -> bool {
        self.last.is_some() || self.next.is_some()
    }

    fn behind(&self, want: usize, pace: &Pace) -> Option<usize> {
        let Some(last) = &self.last else {
            if (self.wanted..=self.from).contains(&want) {
                return Some(0);
            }
            let behind = want.checked_sub(self.from)?;
            let wait = pace.patient && self.next.is_none();
            return (wait || behind <= pace.allowed).then_some(behind);
        };
        let behind = want.checked_sub(last.index)?;
        (behind <= pace.allowed).then_some(behind)
    }

    fn read(&mut self, want: usize, cx: &mut Context<'_>) -> Poll<es_media::Result<Frame>> {
        loop {
            if let Some(next) = self.next.take_if(|f| f.index <= want) {
                self.last = Some(next);
            }
            match &self.last {
                Some(last) if last.index == want || self.next.is_some() => {
                    return Poll::Ready(Ok(last.clone()));
                }
                None if self.next.is_some() => return Poll::Pending,
                _ => {}
            }
            if self.receiving.is_none() {
                return match &self.last {
                    Some(last) => Poll::Ready(Ok(last.clone())),
                    None => Poll::Ready(Err(Error::Decode("no frame arrived".to_owned()))),
                };
            }
            std::task::ready!(self.receive(cx))?;
        }
    }

    fn receive(&mut self, cx: &mut Context<'_>) -> Poll<es_media::Result<()>> {
        if let Some(receiving) = &mut self.receiving {
            let (playback, frame) = std::task::ready!(receiving.as_mut().poll(cx));
            self.receiving = None;
            if let Some(frame) = frame {
                self.next = Some(frame?);
                self.receiving = Some(receive(playback));
            }
        }
        Poll::Ready(Ok(()))
    }
}

struct Reel {
    id: u64,
    source: SourceId,
    decoder: Decoder,
    stream: Option<Stream>,
    /// A decoder's first start is far slower than the next ones.
    warm: bool,
}

impl Reel {
    fn play(&mut self, wanted: usize, from: usize) -> &mut Stream {
        let at = self.decoder.index().time(from).unwrap_or_default();
        self.stream.insert(Stream {
            wanted,
            from,
            asked: None,
            last: None,
            next: None,
            receiving: Some(receive(self.decoder.play(at))),
        })
    }
}

pub(super) struct Reels {
    shared: Arc<Shared>,
    waker: Waker,
    files: HashMap<SourceId, File>,
    reels: Vec<Reel>,
    opening: HashSet<(SourceId, PathBuf)>,
    failed: HashMap<SourceId, Error>,
    rolling: Option<u64>,
    latency: Duration,
    opened: u64,
}

impl Reels {
    pub fn new(shared: Arc<Shared>) -> Reels {
        Reels {
            waker: Waker::from(shared.clone()),
            shared,
            files: HashMap::new(),
            reels: Vec::new(),
            opening: HashSet::new(),
            failed: HashMap::new(),
            rolling: None,
            latency: FIRST_LATENCY,
            opened: 0,
        }
    }

    pub fn file(&self, source: SourceId) -> Option<&File> {
        self.files.get(&source)
    }

    pub fn failed(&self, source: SourceId) -> Option<&Error> {
        self.failed.get(&source)
    }

    pub fn failures(&self) -> impl Iterator<Item = (&SourceId, &Error)> {
        self.failed.iter()
    }

    pub fn forget_failures(&mut self) {
        self.failed.clear();
    }

    pub fn latency(&self) -> Duration {
        self.latency
    }

    pub fn set_files(&mut self, doc: &EditDocument, folder: &Path) -> Vec<SourceId> {
        let files = doc.sources.iter().map(|s| {
            let file = File {
                path: folder.join(&s.path),
                rotation: s.rotation,
            };
            (s.id, file)
        });
        let old = std::mem::replace(&mut self.files, files.collect());
        let changed: Vec<_> = old
            .into_iter()
            .filter(|(source, file)| self.files.get(source) != Some(file))
            .map(|(source, _)| source)
            .collect();
        for &source in &changed {
            self.failed.remove(&source);
            self.retire(source);
        }
        changed
    }

    fn retire(&mut self, source: SourceId) {
        let old: Vec<_> = self
            .reels
            .extract_if(.., |reel| reel.source == source)
            .collect();
        if !old.is_empty() {
            self.shared.close(old);
        }
    }

    pub fn fail(&mut self, source: SourceId, error: Error) {
        tracing::warn!(%error, %source, "a source cannot be shown");
        self.failed.insert(source, error);
        self.retire(source);
    }

    pub fn access(&mut self, source: SourceId) -> Access {
        if self.failed.contains_key(&source) {
            return Access::Failed;
        }
        if let Some(reel) = self.reels.iter().find(|r| r.source == source) {
            return Access::Ready(reel.decoder.index().clone());
        }
        self.open(source);
        if self.failed.contains_key(&source) {
            Access::Failed
        } else {
            Access::Opening
        }
    }

    fn open(&mut self, source: SourceId) {
        let Some(path) = self.files.get(&source).map(|f| f.path.clone()) else {
            return;
        };
        if !self.opening.insert((source, path.clone())) {
            return;
        }
        let file = path.clone();
        let started = self.shared.background(move |_| {
            Some(Event::Opened {
                source,
                decoder: Decoder::open(&file),
                path: file,
            })
        });
        if let Err(error) = started {
            self.opening.remove(&(source, path));
            self.fail(source, Error::Decode(error.to_string()));
        }
    }

    pub fn opened(&mut self, source: SourceId, path: PathBuf, decoder: es_media::Result<Decoder>) {
        let wanted = self.files.get(&source).is_some_and(|f| f.path == path);
        self.opening.remove(&(source, path));
        match decoder {
            Ok(decoder) if wanted => {
                self.opened += 1;
                self.reels.push(Reel {
                    id: self.opened,
                    source,
                    decoder,
                    stream: None,
                    warm: false,
                });
            }
            Ok(decoder) => self.shared.close(decoder),
            Err(error) if wanted => self.fail(source, error),
            Err(_) => {}
        }
    }

    fn usual(&self, source: SourceId) -> Option<u64> {
        let of_source = || self.reels.iter().filter(|r| r.source == source);
        of_source()
            .find(|r| Some(r.id) == self.rolling)
            .or_else(|| of_source().next())
            .map(|r| r.id)
    }

    pub fn still(&mut self, source: SourceId, at: Ticks, keyframe: bool) -> Option<Pending> {
        let id = self.usual(source)?;
        let reel = self.reels.iter_mut().find(|r| r.id == id)?;
        self.rolling = Some(id);
        reel.stream = None;
        reel.warm = true;
        Some(if keyframe {
            reel.decoder.keyframe_near(at)
        } else {
            reel.decoder.frame_at(at)
        })
    }

    pub fn poll<T>(&self, future: Pin<&mut (dyn Future<Output = T> + Send)>) -> Poll<T> {
        future.poll(&mut Context::from_waker(&self.waker))
    }

    pub fn read(&mut self, source: SourceId, want: usize, pace: &Pace) -> Reading {
        let is_rolling = |r: &Reel| r.source == source && Some(r.id) == self.rolling;
        let quick = self.reels.iter().any(|r| is_rolling(r) && r.warm);
        let covering = self
            .reels
            .iter()
            .filter(|r| r.source == source && (r.warm || is_rolling(r) || !quick))
            .filter_map(|r| {
                let behind = r.stream.as_ref()?.behind(want, pace)?;
                Some((behind, Some(r.id) != self.rolling, r.id))
            })
            .min()
            .map(|(_, _, id)| id);
        let Some(id) = covering.or_else(|| self.usual(source)) else {
            return Reading::Late;
        };
        let Some(reel) = self.reels.iter_mut().find(|r| r.id == id) else {
            return Reading::Late;
        };
        self.rolling = Some(id);
        if covering.is_none() {
            reel.play(want, pace.start).asked = pace.patient.then(Instant::now);
        }
        let Some(stream) = &mut reel.stream else {
            return Reading::Late;
        };
        let read = stream.read(want, &mut Context::from_waker(&self.waker));
        if stream.delivered() {
            if let Some(asked) = stream.asked.take().filter(|_| reel.warm) {
                self.latency = asked.elapsed();
            }
            reel.warm = true;
        }
        match read {
            Poll::Ready(Ok(frame)) => Reading::Ready(frame),
            Poll::Ready(Err(error)) => {
                self.fail(source, error);
                Reading::Failed
            }
            Poll::Pending => Reading::Late,
        }
    }

    pub fn prime(&mut self, source: SourceId, start: usize) {
        let mut spare = None;
        for reel in self.reels.iter_mut().filter(|r| r.source == source) {
            let ready = reel.stream.as_mut();
            if let Some(stream) = ready.filter(|s| s.from == start && s.last.is_none()) {
                if stream.next.is_none()
                    && let Poll::Ready(result) =
                        stream.receive(&mut Context::from_waker(&self.waker))
                {
                    reel.warm = true;
                    if let Err(error) = result {
                        self.fail(source, error);
                    }
                }
                return;
            }
            if Some(reel.id) != self.rolling {
                spare = Some(reel);
            }
        }
        match spare {
            Some(reel) => {
                reel.play(start, start);
            }
            None => self.open(source),
        }
    }
}
