use crate::error::{Error, Result, first, reading};
use crate::save::ProjectFile;
use crate::sources::saved;
use crate::{first, sound};
use es_model::studio::{
    EditDocument, IdCounter, Source, SourceId, SourceTranscript, Ticks, Transcript,
    TranscriptSegment, TranscriptWord,
};
use es_model::{AudioTrack, RecordingCapture};
use es_store::edit::{self, EDIT, EditLock, HeldBy};
use es_store::recording::{self, CAPTURE};
use es_store::transcript::{self as file, TRANSCRIPT, Work};
use es_whisper::client::{Canceller, Client};
use es_whisper::{engine, worker};
use std::ffi::OsString;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const SOUND_SHARE: u32 = 10;
const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone)]
pub struct Options {
    pub model: PathBuf,
    /// A code such as `en`; none lets the model tell.
    pub language: Option<String>,
    pub worker: Worker,
}

#[derive(Debug, Clone)]
pub struct Worker {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl Worker {
    pub const COMMAND: &str = "transcribe-worker";

    pub fn this_app() -> Result<Worker> {
        // The kernel gives a path that is not there once the file was replaced.
        let program = std::env::current_exe().ok().filter(|p| p.is_file());
        Ok(Worker {
            program: program.ok_or(Error::AppReplaced)?,
            args: vec![Self::COMMAND.into()],
        })
    }
}

#[derive(Clone, Default)]
pub struct Cancel(Arc<CancelState>);

#[derive(Default)]
struct CancelState {
    cancelled: AtomicBool,
    worker: Mutex<Option<Canceller>>,
}

impl Cancel {
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.end_worker();
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.0.cancelled.load(Ordering::SeqCst) {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    fn follow(&self, worker: Canceller) {
        *self.0.worker.lock().unwrap_or_else(PoisonError::into_inner) = Some(worker);
        // A cancel just before found no worker to end.
        if self.check().is_err() {
            self.end_worker();
        }
    }

    fn end_worker(&self) {
        let worker = self.0.worker.lock();
        if let Some(worker) = worker.unwrap_or_else(PoisonError::into_inner).take() {
            worker.cancel();
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
}

fn stamp(file: &Path) -> Option<Stamp> {
    let about = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
    Some(Stamp {
        device: about.dev(),
        inode: about.ino(),
        size: about.len(),
        modified: (about.mtime(), about.mtime_nsec()),
    })
}

/// What a source's sound gave, not saved yet.
#[derive(Debug)]
pub struct Heard {
    source: Source,
    file: Stamp,
    saved_before: bool,
    model: String,
    transcript: es_whisper::Transcript,
}

impl Heard {
    pub fn has_words(&self) -> bool {
        let mut segments = self.transcript.segments.iter();
        segments.any(|s| !s.words.is_empty())
    }

    pub(crate) fn save(&self, lock: &EditLock, dir: &Path) -> Result<()> {
        let id = self.source.id;
        let document = lock.read().map_err(reading(EDIT))?;
        if let Some(version) = document.as_ref().and_then(|f| f.newer) {
            let file = EDIT;
            return Err(Error::Newer { file, version });
        }
        let same_source = match document {
            Some(file) => file.document.source(id).is_some_and(|now| {
                (&now.path, now.duration) == (&self.source.path, self.source.duration)
            }),
            None => !self.saved_before,
        };
        let same_file = stamp(&dir.join(&self.source.path)).as_ref() == Some(&self.file);
        if !same_source || !same_file {
            return Err(Error::SourceChanged(id));
        }
        let old = lock.read_transcript().map_err(reading(TRANSCRIPT))?;
        let mut transcript = old.map(current).transpose()?.unwrap_or_default();
        let new = self.words(&mut transcript.next_word);
        match transcript.sources.iter_mut().find(|s| s.source == id) {
            Some(old) => *old = new,
            None => transcript.sources.push(new),
        }
        lock.write_transcript(&transcript)
            .map_err(reading(TRANSCRIPT))
    }

    fn words(&self, ids: &mut IdCounter) -> SourceTranscript {
        let duration = self.source.duration;
        let mut word = |w: &es_whisper::Word| {
            let (start, end) = (w.start.max(Ticks::ZERO), w.end.min(duration));
            (start < end).then(|| TranscriptWord {
                id: ids.mint(),
                text: w.text.clone(),
                heard: None,
                start,
                end,
                confidence: w.confidence.clamp(0.0, 1.0),
            })
        };
        let segments = self.transcript.segments.iter();
        let segments = segments.map(|s| TranscriptSegment {
            words: s.words.iter().filter_map(&mut word).collect(),
        });
        SourceTranscript {
            source: self.source.id,
            duration,
            language: self.transcript.language.clone(),
            model: self.model.clone(),
            segments: segments.filter(|s| !s.words.is_empty()).collect(),
        }
    }
}

fn current(file: file::TranscriptFile) -> Result<Transcript> {
    match file.newer {
        Some(version) => Err(Error::Newer {
            file: TRANSCRIPT,
            version,
        }),
        None => Ok(file.transcript),
    }
}

pub fn transcript(dir: &Path) -> Result<Option<Transcript>> {
    let file = file::read(dir).map_err(reading(TRANSCRIPT))?;
    file.map(current).transpose()
}

fn document(dir: &Path) -> Result<(EditDocument, bool)> {
    if edit::read(dir).map_err(reading(EDIT))?.is_some() {
        let document = saved(dir)?;
        document.check().map_err(|e| Error::Damaged {
            file: EDIT,
            problem: first(&e),
        })?;
        return Ok((document, true));
    }
    let capture = recording::read::<RecordingCapture>(dir).map_err(reading(CAPTURE))?;
    let capture = capture.ok_or_else(|| Error::NotARecording(dir.to_path_buf()))?;
    if let Some(version) = capture.newer_version() {
        let file = CAPTURE;
        return Err(Error::Newer { file, version });
    }
    Ok((first::document(dir, &capture.value)?, false))
}

pub fn with_sound(document: &EditDocument) -> Vec<SourceId> {
    let sources = document.sources.iter().map(|s| s.id);
    sources
        .filter(|&id| document.audio.tracks.iter().any(|t| t.source == id))
        .collect()
}

pub fn not_transcribed(document: &EditDocument, transcript: &Transcript) -> Vec<SourceId> {
    let mut sources = with_sound(document);
    sources.retain(|&id| transcript.source(id).is_none());
    sources
}

pub fn corrected(transcript: &Transcript, these: &[SourceId]) -> usize {
    let sources = transcript.sources.iter();
    let sources = sources.filter(|s| these.contains(&s.source));
    let words = sources.flat_map(|s| s.segments.iter().flat_map(|g| &g.words));
    words.filter(|w| w.heard.is_some()).count()
}

fn tracks(document: &EditDocument, source: SourceId) -> Vec<u32> {
    let own = || document.audio.tracks.iter().filter(|t| t.source == source);
    let microphone = own().filter(|t| t.role == Some(AudioTrack::Mic));
    let microphone: Vec<u32> = microphone.map(|t| t.audio_index).collect();
    if microphone.is_empty() {
        own().map(|t| t.audio_index).collect()
    } else {
        microphone
    }
}

/// Needs no lock and writes nothing that stays: `ProjectFile::save_transcript` keeps the result.
pub fn hear(
    dir: &Path,
    source: SourceId,
    options: &Options,
    cancel: &Cancel,
    on_progress: &mut dyn FnMut(u8),
) -> Result<Heard> {
    let mut last = None;
    let mut progress = |percent: u32| {
        // The last percent is the save.
        let percent = percent.min(99) as u8;
        if last.is_none_or(|last| percent > last) {
            last = Some(percent);
            on_progress(percent);
        }
    };
    cancel.check()?;
    transcript(dir)?;
    if !options.model.is_file() {
        return Err(Error::ModelMissing(options.model.clone()));
    }
    let (document, saved_before) = document(dir)?;
    let found = document.source(source).cloned();
    let found = found.ok_or(Error::NoSuchSource(source))?;
    let movie = dir.join(&found.path);
    let stamped = stamp(&movie).ok_or_else(|| Error::MovieMissing(movie.clone()))?;
    let tracks = tracks(&document, source);
    if tracks.is_empty() {
        return Err(Error::NoSound(source));
    }

    let work = Work::begin(dir)?.ok_or(Error::AlreadyTranscribing)?;
    let mut sound = work.sound(sound::size(found.duration))?;
    progress(0);
    sound::extract(
        &movie,
        &tracks,
        found.duration,
        &mut sound,
        cancel,
        &mut |percent| progress(u32::from(percent) * SOUND_SHARE / 100),
    )?;
    if sound.written() == 0 {
        return Err(Error::NoSound(source));
    }
    let request = worker::Request {
        sound: sound.path().to_path_buf(),
        options: engine::Options {
            model: options.model.clone(),
            language: options.language.clone(),
            words: document.captions.word_list,
            threads: None,
        },
    };
    let Worker { program, args } = &options.worker;
    let client = Client::start(program, args, &request)?;
    cancel.follow(client.canceller());
    let transcript = client.wait(|percent| {
        progress(SOUND_SHARE + u32::from(percent) * (100 - SOUND_SHARE) / 100);
    })?;
    let model = options.model.file_stem().unwrap_or_default();
    Ok(Heard {
        source: found,
        file: stamped,
        saved_before,
        model: model.to_string_lossy().into_owned(),
        transcript,
    })
}

/// Takes the lock itself, for the save alone: the project must not be open for editing.
pub fn transcribe(
    dir: &Path,
    by: HeldBy,
    source: SourceId,
    options: &Options,
    cancel: &Cancel,
    on_progress: &mut dyn FnMut(u8),
) -> Result<()> {
    let mut project = ProjectFile::new(dir, None);
    // Found out now, not after the minutes of work.
    project.lock(by)?;
    project.unlock();
    let heard = hear(dir, source, options, cancel, on_progress)?;
    let until = Instant::now() + LOCK_WAIT;
    loop {
        cancel.check()?;
        match project.lock(by) {
            Err(Error::Locked(_)) if Instant::now() < until => std::thread::sleep(LOCK_POLL),
            locked => break locked?,
        }
    }
    project.save_transcript(&heard)?;
    on_progress(100);
    Ok(())
}
