use crate::Error;
use crate::cache::{LaneError, Slot, Stamp, ffmpeg, folder, lock, name, sweep, take, write};
use crate::probe::starts;
use es_model::studio::Ticks;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const MAGIC: &[u8; 4] = b"ESPK";
const RATE: u32 = 48_000;
const BUCKETS_PER_SECOND: u32 = 100;
const BUCKET: u32 = RATE / BUCKETS_PER_SECOND;
const STEP: usize = 4;
const LEVELS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peak {
    pub low: i16,
    pub high: i16,
}

impl Peak {
    const EMPTY: Peak = Peak {
        low: i16::MAX,
        high: i16::MIN,
    };

    fn merge(&mut self, other: Peak) {
        self.low = self.low.min(other.low);
        self.high = self.high.max(other.high);
    }
}

#[derive(Default)]
struct State {
    levels: [Vec<Peak>; LEVELS],
    complete: bool,
    error: Option<LaneError>,
}

impl State {
    fn push(&mut self, peak: Peak) {
        let index = self.levels[0].len();
        let mut span = 1;
        for level in &mut self.levels {
            match level.get_mut(index / span) {
                Some(last) => last.merge(peak),
                None => level.push(peak),
            }
            span *= STEP;
        }
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    slot: Slot,
}

pub struct Peaks {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Peaks {
    pub const LEVELS: usize = LEVELS;

    pub fn span(level: usize) -> Ticks {
        let buckets = (STEP as i64).pow(level.min(LEVELS - 1) as u32);
        Ticks(buckets * Ticks::PER_SECOND / i64::from(BUCKETS_PER_SECOND))
    }

    pub fn open(
        source: &Path,
        track: usize,
        cache: &Path,
        ready: impl Fn() + Send + 'static,
    ) -> Result<Peaks, LaneError> {
        Self::open_with(Path::new("ffmpeg"), source, track, cache, ready)
    }

    pub fn open_with(
        program: &Path,
        source: &Path,
        track: usize,
        cache: &Path,
        ready: impl Fn() + Send + 'static,
    ) -> Result<Peaks, LaneError> {
        folder(cache)?;
        let shared = Arc::new(Shared::default());
        let worker = Worker {
            program: program.to_owned(),
            source: source.to_owned(),
            track,
            file: cache.join(format!("{}-{track}.peaks", name(source))),
            head: Stamp::of(source)?.header(MAGIC),
            shared: shared.clone(),
            ready: Box::new(ready),
        };
        let thread = std::thread::Builder::new()
            .name("es-peaks".to_owned())
            .spawn(move || worker.run())?;
        Ok(Peaks {
            shared,
            thread: Some(thread),
        })
    }

    pub fn len(&self, level: usize) -> usize {
        lock(&self.shared.state)
            .levels
            .get(level)
            .map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len(0) == 0
    }

    pub fn read(&self, level: usize, range: Range<usize>) -> Vec<Peak> {
        let state = lock(&self.shared.state);
        let Some(peaks) = state.levels.get(level) else {
            return Vec::new();
        };
        let end = range.end.min(peaks.len());
        peaks[range.start.min(end)..end].to_vec()
    }

    pub fn is_complete(&self) -> bool {
        lock(&self.shared.state).complete
    }

    pub fn error(&self) -> Option<LaneError> {
        lock(&self.shared.state).error.clone()
    }
}

impl Drop for Peaks {
    fn drop(&mut self) {
        self.shared.slot.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    program: PathBuf,
    source: PathBuf,
    track: usize,
    file: PathBuf,
    head: Vec<u8>,
    shared: Arc<Shared>,
    ready: Box<dyn Fn() + Send>,
}

impl Worker {
    fn run(self) {
        sweep(&self.file);
        if !self.load() {
            let made = self.make();
            if self.shared.slot.quit() {
                return;
            }
            let mut state = lock(&self.shared.state);
            match made {
                Ok(()) => state.complete = true,
                Err(error) => state.error = Some(error),
            }
            drop(state);
            (self.ready)();
            self.save();
        }
    }

    fn make(&self) -> Result<(), LaneError> {
        let (picture, _) = starts(&self.source).map_err(|e| match e {
            Error::Tool(..) => LaneError::NoFfmpeg,
            other => LaneError::Failed(other.to_string()),
        })?;
        let mut command = ffmpeg(&self.program, &self.source, &["-v", "error"]);
        let map = format!("0:a:{}", self.track);
        // Silence fills the gaps, so that a sample's place says its time after the first picture.
        let filter = format!(
            "asetpts=PTS-({picture:.6})/TB,\
             aresample=async=1:min_comp=0.00001:min_hard_comp=0.04:first_pts=0"
        );
        command
            .args(["-copyts", "-map", &map, "-vn", "-af", &filter, "-ac", "1"])
            .args(["-ar", &RATE.to_string(), "-f", "s16le", "pipe:1"]);
        let (mut peak, mut samples, mut low_byte) = (Peak::EMPTY, 0, None);
        let mut told = Instant::now();
        let ran = self.shared.slot.run(command, |chunk| {
            let mut state = lock(&self.shared.state);
            for &byte in chunk {
                let Some(low) = low_byte.take() else {
                    low_byte = Some(byte);
                    continue;
                };
                let sample = i16::from_le_bytes([low, byte]);
                peak.merge(Peak {
                    low: sample,
                    high: sample,
                });
                samples += 1;
                if samples == BUCKET {
                    state.push(peak);
                    (peak, samples) = (Peak::EMPTY, 0);
                }
            }
            drop(state);
            if told.elapsed() >= Duration::from_millis(100) {
                told = Instant::now();
                (self.ready)();
            }
        });
        if let Err(error) = ran {
            return Err(match error {
                LaneError::Failed(why) if why.contains("matches no streams") => {
                    LaneError::NoTrack(self.track)
                }
                other => other,
            });
        }
        if samples > 0 {
            lock(&self.shared.state).push(peak);
        }
        Ok(())
    }

    fn load(&self) -> bool {
        let Ok(bytes) = std::fs::read(&self.file) else {
            return false;
        };
        let Some(peaks) = bytes.strip_prefix(self.head.as_slice()).and_then(parse) else {
            return false;
        };
        let mut state = lock(&self.shared.state);
        for peak in peaks {
            state.push(peak);
        }
        state.complete = true;
        drop(state);
        (self.ready)();
        true
    }

    fn save(&self) {
        let body: Vec<u8> = {
            let state = lock(&self.shared.state);
            if !state.complete {
                return;
            }
            let count = (state.levels[0].len() as u64).to_le_bytes();
            let peaks = state.levels[0].iter();
            count
                .into_iter()
                .chain(peaks.flat_map(|p| [p.low, p.high].map(i16::to_le_bytes).concat()))
                .collect()
        };
        if let Err(error) = write(&self.file, &[&self.head, &body]) {
            lock(&self.shared.state).error = Some(error);
            (self.ready)();
        }
    }
}

fn parse(mut bytes: &[u8]) -> Option<Vec<Peak>> {
    let count = usize::try_from(u64::from_le_bytes(take(&mut bytes)?)).ok()?;
    if count.checked_mul(4)? != bytes.len() {
        return None;
    }
    (0..count)
        .map(|_| {
            let low = i16::from_le_bytes(take(&mut bytes)?);
            let high = i16::from_le_bytes(take(&mut bytes)?);
            Some(Peak { low, high })
        })
        .collect()
}
