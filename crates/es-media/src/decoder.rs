use crate::chain::{Chain, hardware_available};
use crate::index::stream_time;
use crate::probe::{Streams, streams};
use crate::{ColorRange, Error, FrameIndex, Result};
use es_model::studio::Ticks;
use gstreamer as gst;
use gstreamer_video as gst_video;
use gstreamer_video::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

const RING: usize = 8;
/// Pulling this many frames is quicker than a seek, which decodes from a keyframe.
const STEP: usize = 8;

type Mapped = gst_video::VideoFrame<gst_video::video_frame::Readable>;

#[derive(Clone)]
pub struct Frame {
    pub time: Ticks,
    pub index: usize,
    pub range: ColorRange,
    video: Arc<Mapped>,
}

impl Frame {
    pub fn width(&self) -> u32 {
        self.video.width()
    }

    pub fn height(&self) -> u32 {
        self.video.height()
    }

    pub fn y(&self) -> &[u8] {
        self.video.plane_data(0).unwrap_or_default()
    }

    pub fn uv(&self) -> &[u8] {
        self.video.plane_data(1).unwrap_or_default()
    }

    pub fn y_stride(&self) -> usize {
        self.video.plane_stride()[0] as usize
    }

    pub fn uv_stride(&self) -> usize {
        self.video.plane_stride()[1] as usize
    }
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Frame {} at {}", self.index, self.time)
    }
}

pub struct Pending(async_channel::Receiver<Result<Frame>>);

impl Pending {
    pub fn wait(self) -> Result<Frame> {
        self.0.recv_blocking().unwrap_or(Err(Error::Superseded))
    }

    pub async fn recv(self) -> Result<Frame> {
        self.0.recv().await.unwrap_or(Err(Error::Superseded))
    }
}

pub struct Playback(async_channel::Receiver<Result<Frame>>);

impl Playback {
    pub fn next_blocking(&self) -> Option<Result<Frame>> {
        self.0.recv_blocking().ok()
    }

    pub async fn recv(&self) -> Option<Result<Frame>> {
        self.0.recv().await.ok()
    }
}

enum Want {
    Exact(Ticks),
    Keyframe(Ticks),
    Play(Ticks),
}

type Request = (Want, async_channel::Sender<Result<Frame>>);

#[derive(Default)]
struct Mailbox {
    next: Option<Request>,
    playing: Option<async_channel::Sender<Result<Frame>>>,
}

#[derive(Default)]
pub(crate) struct Shared {
    mailbox: Mutex<Mailbox>,
    posted: Condvar,
    quit: AtomicBool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Mailbox> {
        self.mailbox.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn quit(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }
}

pub struct Decoder {
    pub(crate) shared: Arc<Shared>,
    index: Arc<FrameIndex>,
    hardware: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    #[cfg(test)]
    pub(crate) pipeline: Arc<Mutex<gst::glib::WeakRef<gst::Pipeline>>>,
}

impl Decoder {
    pub fn open(path: &Path) -> Result<Decoder> {
        Self::start(path, true)
    }

    pub fn open_software(path: &Path) -> Result<Decoder> {
        Self::start(path, false)
    }

    fn start(path: &Path, hardware: bool) -> Result<Decoder> {
        let streams = streams(path)?;
        let index = Arc::new(FrameIndex::build(path)?);
        let hardware = Arc::new(AtomicBool::new(hardware && hardware_available(&streams)));
        let shared = Arc::new(Shared::default());
        let worker = Worker {
            path: path.to_owned(),
            streams,
            index: index.clone(),
            hardware: hardware.clone(),
            shared: shared.clone(),
            chain: None,
            current: None,
            at: None,
            #[cfg(test)]
            pipeline: Arc::default(),
        };
        #[cfg(test)]
        let pipeline = worker.pipeline.clone();
        let thread = std::thread::Builder::new()
            .name("es-decode".to_owned())
            .spawn(move || worker.run())
            .map_err(|e| Error::Decode(e.to_string()))?;
        Ok(Decoder {
            shared,
            index,
            hardware,
            thread: Some(thread),
            #[cfg(test)]
            pipeline,
        })
    }

    pub fn index(&self) -> &Arc<FrameIndex> {
        &self.index
    }

    pub fn uses_hardware(&self) -> bool {
        self.hardware.load(Ordering::Relaxed)
    }

    fn post(&self, want: Want, capacity: usize) -> async_channel::Receiver<Result<Frame>> {
        let (tx, rx) = async_channel::bounded(capacity);
        let mut mailbox = self.shared.lock();
        if let Some(playing) = mailbox.playing.take() {
            playing.close();
        }
        mailbox.next = Some((want, tx));
        self.shared.posted.notify_one();
        rx
    }

    pub fn frame_at(&self, t: Ticks) -> Pending {
        Pending(self.post(Want::Exact(t), 1))
    }

    pub fn keyframe_near(&self, t: Ticks) -> Pending {
        Pending(self.post(Want::Keyframe(t), 1))
    }

    pub fn play(&self, t: Ticks) -> Playback {
        Playback(self.post(Want::Play(t), RING))
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        {
            let mut mailbox = self.shared.lock();
            self.shared.quit.store(true, Ordering::Relaxed);
            if let Some(playing) = mailbox.playing.take() {
                playing.close();
            }
            mailbox.next = None;
            self.shared.posted.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    path: PathBuf,
    streams: Streams,
    index: Arc<FrameIndex>,
    hardware: Arc<AtomicBool>,
    shared: Arc<Shared>,
    chain: Option<Chain>,
    current: Option<Frame>,
    at: Option<usize>,
    #[cfg(test)]
    pipeline: Arc<Mutex<gst::glib::WeakRef<gst::Pipeline>>>,
}

impl Worker {
    fn run(mut self) {
        // Built before the first request is taken, so requests made meanwhile replace each other.
        if let Err(error) = self.chain() {
            self.recover(&error);
        }
        while let Some((want, reply)) = self.take() {
            match want {
                Want::Exact(t) => {
                    let _ = reply.try_send(self.attempt(|w| w.exact(w.index.at_or_before(t))));
                }
                Want::Keyframe(t) => {
                    let _ = reply.try_send(self.attempt(|w| w.keyframe(w.index.keyframe_near(t))));
                }
                Want::Play(t) => {
                    self.play(self.index.at_or_before(t), &reply);
                    // The mailbox still holds a sender, so dropping ours would not end it.
                    reply.close();
                }
            }
        }
    }

    fn take(&self) -> Option<Request> {
        let mut mailbox = self.shared.lock();
        loop {
            if self.shared.quit() {
                return None;
            }
            if let Some((want, reply)) = mailbox.next.take() {
                if matches!(want, Want::Play(_)) {
                    mailbox.playing = Some(reply.clone());
                }
                return Some((want, reply));
            }
            mailbox = self
                .shared
                .posted
                .wait(mailbox)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn chain(&mut self) -> Result<&Chain> {
        if self.chain.is_none() {
            let hardware = self.hardware.load(Ordering::Relaxed);
            let chain = Chain::open(&self.path, &self.streams, hardware)?;
            #[cfg(test)]
            if let Ok(weak) = self.pipeline.lock() {
                weak.set(Some(&chain.pipeline));
            }
            self.chain = Some(chain);
        }
        self.chain
            .as_ref()
            .ok_or_else(|| Error::Decode("no pipeline".to_owned()))
    }

    fn recover(&mut self, error: &Error) -> bool {
        self.chain = None;
        self.at = None;
        let was_hardware = self.hardware.swap(false, Ordering::Relaxed);
        if was_hardware {
            tracing::warn!(
                %error,
                file = %self.path.display(),
                "NVIDIA decoding failed, decoding in software"
            );
        }
        was_hardware
    }

    fn attempt<T>(&mut self, mut work: impl FnMut(&mut Self) -> Result<T>) -> Result<T> {
        match work(self) {
            Err(Error::Superseded) => Err(Error::Superseded),
            Err(error) if self.recover(&error) => work(self),
            result => result,
        }
    }

    fn pull(&mut self) -> Result<Option<Frame>> {
        let shared = self.shared.clone();
        let Some(sample) = self.chain()?.pull(|| shared.quit())? else {
            return Ok(None);
        };
        let frame = self.read(&sample)?;
        self.at = Some(frame.index);
        self.current = Some(frame.clone());
        Ok(Some(frame))
    }

    fn read(&self, sample: &gst::Sample) -> Result<Frame> {
        let fail = |what: &str| Error::Decode(what.to_owned());
        let ns = stream_time(sample).ok_or_else(|| fail("a frame without a time"))?;
        let index = self.index.frame_of_stream_ns(ns);
        let info = sample
            .caps()
            .and_then(|c| gst_video::VideoInfo::from_caps(c).ok())
            .ok_or_else(|| fail("a frame without a format"))?;
        // `VideoInfo` replaces a colorimetry with an unknown matrix, range included.
        let range = match sample
            .caps()
            .and_then(|c| c.structure(0)?.get::<&str>("colorimetry").ok())
            .and_then(|c| c.parse::<gst_video::VideoColorimetry>().ok())
            .map(|c| c.range())
        {
            Some(gst_video::VideoColorRange::Range0_255) => ColorRange::Full,
            _ => ColorRange::Limited,
        };
        let buffer = sample
            .buffer_owned()
            .ok_or_else(|| fail("an empty frame"))?;
        let video = Mapped::from_buffer_readable(buffer, &info)
            .map_err(|_| fail("a frame that cannot be read"))?;
        Ok(Frame {
            time: self.index.time(index).unwrap_or_default(),
            index,
            range,
            video: Arc::new(video),
        })
    }

    fn seek(&mut self, target: usize, keyframe: bool) -> Result<Frame> {
        // Just past the frame: its own time can be a rounding before it.
        let ns = self.index.stream_ns(target) + 1_000_000;
        self.at = None;
        self.chain()?.seek(ns, keyframe)?;
        self.pull()?
            .ok_or_else(|| Error::Decode("no frame after a seek".to_owned()))
    }

    fn exact(&mut self, target: usize) -> Result<Frame> {
        if let Some(frame) = self.current.as_ref().filter(|f| f.index == target) {
            return Ok(frame.clone());
        }
        match self.at {
            Some(at) if at < target && target - at <= STEP => loop {
                match self.pull()? {
                    Some(frame) if frame.index < target => {}
                    Some(frame) => return Ok(frame),
                    None => return self.seek(target, false),
                }
            },
            _ => self.seek(target, false),
        }
    }

    fn keyframe(&mut self, target: usize) -> Result<Frame> {
        if let Some(frame) = self.current.as_ref().filter(|f| f.index == target) {
            return Ok(frame.clone());
        }
        self.seek(target, true)
    }

    fn play(&mut self, start: usize, ring: &async_channel::Sender<Result<Frame>>) {
        let mut next = self.attempt(|w| w.exact(start)).map(Some);
        // `current` may answer the first frame while the pipeline is elsewhere.
        if self.at != Some(start) && next.is_ok() {
            next = self.attempt(|w| w.seek(start, false)).map(Some);
        }
        loop {
            let frame = match next {
                Ok(Some(frame)) => frame,
                Ok(None) | Err(Error::Superseded) => return,
                Err(error) => {
                    let _ = ring.send_blocking(Err(error));
                    return;
                }
            };
            let index = frame.index;
            if ring.send_blocking(Ok(frame)).is_err() || index + 1 >= self.index.len() {
                return;
            }
            next = self.attempt(|w| {
                if w.at != Some(index) {
                    w.seek(index + 1, false).map(Some)
                } else {
                    w.pull()
                }
            });
        }
    }
}
