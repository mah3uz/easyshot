use crate::cache::{LaneError, Slot, Stamp, ffmpeg, folder, lock, name, sweep, take, write};
use crate::probe::starts;
use es_model::studio::Ticks;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::SystemTime;

const MAGIC: &[u8; 4] = b"ESTH";
const LIMIT: u64 = 64 << 20;
const SAVE_EVERY: usize = 32;
const SAME: i64 = Ticks::PER_SECOND / 100;

#[derive(Debug, Clone)]
pub struct Thumb {
    pub time: Ticks,
    pub width: u32,
    pub height: u32,
    pub bgra: Arc<[u8]>,
    pub settled: bool,
}

struct Picture {
    time: Ticks,
    upto: Ticks,
    width: u32,
    height: u32,
    bgra: Arc<[u8]>,
}

impl Picture {
    fn covers(&self, t: Ticks, height: u32) -> bool {
        self.height == height && self.time.0 - SAME <= t.0 && t <= self.upto
    }
}

#[derive(Default)]
struct State {
    pictures: VecDeque<Picture>,
    bytes: u64,
    wanted: VecDeque<(Ticks, u32)>,
    failed: Vec<(Ticks, u32)>,
    error: Option<LaneError>,
}

impl State {
    fn add(&mut self, new: Picture) {
        let same = self.pictures.iter_mut().find(|p| {
            p.height == new.height && (p.time.0 - new.time.0).unsigned_abs() < SAME as u64
        });
        if let Some(old) = same {
            old.upto = old.upto.max(new.upto);
            return;
        }
        self.bytes += new.bgra.len() as u64;
        self.pictures.push_back(new);
        while self.bytes > LIMIT {
            let Some(old) = self.pictures.pop_front() else {
                break;
            };
            self.bytes -= old.bgra.len() as u64;
        }
    }

    fn thumb(&self, t: Ticks, height: u32) -> Option<Thumb> {
        let best = self.pictures.iter().min_by_key(|p| {
            let away = (p.time.0 - t.0).unsigned_abs();
            (p.height != height, !p.covers(t, height), away)
        })?;
        Some(Thumb {
            time: best.time,
            width: best.width,
            height: best.height,
            bgra: best.bgra.clone(),
            settled: best.covers(t, height),
        })
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    posted: Condvar,
    slot: Slot,
}

pub struct Thumbs {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Thumbs {
    pub fn open(
        source: &Path,
        rotation: u16,
        cache: &Path,
        ready: impl Fn() + Send + 'static,
    ) -> Result<Thumbs, LaneError> {
        Self::open_with(Path::new("ffmpeg"), source, rotation, cache, ready)
    }

    pub fn open_with(
        program: &Path,
        source: &Path,
        rotation: u16,
        cache: &Path,
        ready: impl Fn() + Send + 'static,
    ) -> Result<Thumbs, LaneError> {
        folder(cache)?;
        let shared = Arc::new(Shared::default());
        let mut head = Stamp::of(source)?.header(MAGIC);
        head.extend(u32::from(rotation).to_le_bytes());
        let worker = Worker {
            program: program.to_owned(),
            source: source.to_owned(),
            file: cache.join(format!("{}.thumbs", name(source))),
            head,
            rotation,
            shared: shared.clone(),
            ready: Box::new(ready),
            unsaved: 0,
            lead: None,
        };
        let thread = std::thread::Builder::new()
            .name("es-thumbs".to_owned())
            .spawn(move || worker.run())?;
        Ok(Thumbs {
            shared,
            thread: Some(thread),
        })
    }

    pub fn want(&self, times: &[Ticks], height: u32) -> Vec<Option<Thumb>> {
        let height = height.clamp(8, 1080);
        let mut state = lock(&self.shared.state);
        let state = &mut *state;
        state.wanted = times
            .iter()
            .map(|&t| (t.max(Ticks::ZERO), height))
            .filter(|&(t, h)| !state.pictures.iter().any(|p| p.covers(t, h)))
            .filter(|want| !state.failed.contains(want))
            .collect();
        self.shared.posted.notify_one();
        times
            .iter()
            .map(|&t| state.thumb(t.max(Ticks::ZERO), height))
            .collect()
    }

    pub fn error(&self) -> Option<LaneError> {
        lock(&self.shared.state).error.clone()
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        {
            let _state = lock(&self.shared.state);
            self.shared.slot.stop();
            self.shared.posted.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    program: PathBuf,
    source: PathBuf,
    file: PathBuf,
    head: Vec<u8>,
    rotation: u16,
    shared: Arc<Shared>,
    ready: Box<dyn Fn() + Send>,
    unsaved: usize,
    lead: Option<f64>,
}

impl Worker {
    fn run(mut self) {
        sweep(&self.file);
        self.load();
        while let Some((t, height)) = self.next() {
            let made = self.make(t, height);
            if self.shared.slot.quit() {
                break;
            }
            let mut state = lock(&self.shared.state);
            match made {
                Ok(picture) => {
                    state.add(picture);
                    self.unsaved += 1;
                }
                Err(error) => {
                    if error == LaneError::NoFfmpeg {
                        let rest = std::mem::take(&mut state.wanted);
                        state.failed.extend(rest);
                    }
                    state.failed.push((t, height));
                    state.error = Some(error);
                }
            }
            drop(state);
            (self.ready)();
            if self.unsaved >= SAVE_EVERY {
                self.save();
            }
        }
        self.save();
    }

    fn next(&mut self) -> Option<(Ticks, u32)> {
        loop {
            let mut state = lock(&self.shared.state);
            if self.shared.slot.quit() {
                return None;
            }
            while let Some((t, height)) = state.wanted.pop_front() {
                if !state.pictures.iter().any(|p| p.covers(t, height)) {
                    return Some((t, height));
                }
            }
            if self.unsaved > 0 {
                drop(state);
                self.save();
                continue;
            }
            drop(
                self.shared
                    .posted
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
        }
    }

    fn make(&mut self, t: Ticks, height: u32) -> Result<Picture, LaneError> {
        // ffmpeg seeks from the start of the file, which can be before the first picture.
        let lead = *self.lead.get_or_insert_with(|| {
            starts(&self.source).map_or(0.0, |(picture, file)| picture - file)
        });
        // A millisecond on, so that a time rounded down does not land on the keyframe before.
        let asked = t.to_seconds() + 0.001;
        let keyframe = ["-noaccurate_seek", "-skip_frame", "nokey"];
        match self.grab(asked, lead, &keyframe, height) {
            Ok(picture) if picture.time.0 <= t.0 + SAME => Ok(Picture {
                upto: t.max(picture.time),
                ..picture
            }),
            // An edit list can hide the keyframe before `t`: the first picture stands in.
            Ok(_) | Err(LaneError::Failed(_)) if !self.shared.slot.quit() => {
                let first = self.grab(0.0, lead, &[], height)?;
                Ok(Picture {
                    time: Ticks::ZERO,
                    upto: t,
                    ..first
                })
            }
            other => other,
        }
    }

    fn grab(
        &self,
        asked: f64,
        lead: f64,
        seek: &[&str],
        height: u32,
    ) -> Result<Picture, LaneError> {
        let at = format!("{:.6}", asked + lead);
        let mut before = vec!["-threads", "1", "-noautorotate"];
        before.extend(seek);
        before.extend(["-ss", &at]);
        let turn = match self.rotation {
            90 => "transpose=1,",
            180 => "hflip,vflip,",
            270 => "transpose=2,",
            _ => "",
        };
        // `setpts` keeps a frame from before the seek point from being discarded.
        let filter = format!("select=eq(n\\,0),showinfo,setpts=0,{turn}scale=-1:{height}");
        let mut command = ffmpeg(&self.program, &self.source, &before);
        command
            .args(["-map", "0:v:0", "-frames:v", "1", "-vf", &filter])
            .args(["-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1"]);
        let mut bgra = Vec::new();
        let log = self
            .shared
            .slot
            .run(command, |chunk| bgra.extend_from_slice(chunk))?;
        let row = height as usize * 4;
        let offset = log
            .split_once("pts_time:")
            .and_then(|(_, rest)| rest.split_whitespace().next()?.parse::<f64>().ok());
        let (Some(offset), false) = (offset, bgra.is_empty() || bgra.len() % row != 0) else {
            return Err(LaneError::Failed("no picture at that time".to_owned()));
        };
        // ffmpeg's printed times are only good to about a millisecond.
        let time = Ticks::from_millis((((asked + offset) * 1000.0).round() as i64).max(0));
        Ok(Picture {
            time,
            upto: time,
            width: (bgra.len() / row) as u32,
            height,
            bgra: bgra.into(),
        })
    }

    fn load(&self) {
        let Ok(bytes) = std::fs::read(&self.file) else {
            return;
        };
        let Some(pictures) = bytes.strip_prefix(self.head.as_slice()).and_then(parse) else {
            return;
        };
        let mut state = lock(&self.shared.state);
        for picture in pictures {
            state.add(picture);
        }
        drop(state);
        (self.ready)();
    }

    fn save(&mut self) {
        if std::mem::take(&mut self.unsaved) == 0 {
            return;
        }
        let records: Vec<(Vec<u8>, Arc<[u8]>)> = lock(&self.shared.state)
            .pictures
            .iter()
            .map(|p| {
                let mut head = p.time.0.to_le_bytes().to_vec();
                head.extend(p.upto.0.to_le_bytes());
                head.extend(p.width.to_le_bytes());
                head.extend(p.height.to_le_bytes());
                (head, p.bgra.clone())
            })
            .collect();
        let mut parts = vec![self.head.as_slice()];
        for (head, bgra) in &records {
            parts.extend([head.as_slice(), bgra]);
        }
        match write(&self.file, &parts) {
            Ok(()) => trim(&self.file, LIMIT),
            Err(error) => lock(&self.shared.state).error = Some(error),
        }
    }
}

fn parse(mut bytes: &[u8]) -> Option<Vec<Picture>> {
    let mut pictures = Vec::new();
    while !bytes.is_empty() {
        let time = Ticks(i64::from_le_bytes(take(&mut bytes)?));
        let upto = Ticks(i64::from_le_bytes(take(&mut bytes)?));
        let width = u32::from_le_bytes(take(&mut bytes)?);
        let height = u32::from_le_bytes(take(&mut bytes)?);
        let length = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        let (bgra, rest) = bytes.split_at_checked(length)?;
        bytes = rest;
        pictures.push(Picture {
            time,
            upto,
            width,
            height,
            bgra: bgra.into(),
        });
    }
    Some(pictures)
}

fn trim(keep: &Path, limit: u64) {
    let Some(entries) = keep.parent().and_then(|f| std::fs::read_dir(f).ok()) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "thumbs"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, size, path) in files {
        if total > limit && path != keep && std::fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn picture(second: i64, bytes: usize) -> Picture {
        let time = Ticks(second * Ticks::PER_SECOND);
        Picture {
            time,
            upto: time,
            width: 1,
            height: 1,
            bgra: vec![0; bytes].into(),
        }
    }

    #[test]
    fn the_oldest_pictures_in_memory_go_first() {
        let mut state = State::default();
        for second in 0..3 {
            state.add(picture(second, LIMIT as usize / 2));
        }
        let times: Vec<i64> = state.pictures.iter().map(|p| p.time.0).collect();
        assert_eq!(times, [Ticks::PER_SECOND, 2 * Ticks::PER_SECOND]);
        assert_eq!(state.bytes, LIMIT);
    }

    #[test]
    fn the_oldest_picture_files_go_when_the_folder_is_over_its_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        for (age, file) in ["new.thumbs", "old.thumbs", "older.thumbs", "other.peaks"]
            .iter()
            .enumerate()
        {
            let made = std::fs::File::create(path(file)).unwrap();
            made.set_len(100).unwrap();
            let when = SystemTime::now() - std::time::Duration::from_secs(60 * age as u64);
            made.set_modified(when).unwrap();
        }
        trim(&path("new.thumbs"), 200);
        assert!(path("new.thumbs").is_file() && path("old.thumbs").is_file());
        assert!(!path("older.thumbs").exists());
        assert!(path("other.peaks").is_file());
    }
}
