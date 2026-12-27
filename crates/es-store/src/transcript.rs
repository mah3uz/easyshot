use crate::atomic::{json_bytes, replace_atomic};
use crate::edit::EditLock;
use crate::error::{Error, Result, io};
use crate::json::{JsonFile, parse_envelope};
use crate::models::is_at;
use crate::sources::check_space;
use es_model::studio::Transcript;
use es_model::{Envelope, FormatKind};
use rustix::fs::OFlags;
use std::fs::{DirBuilder, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub const TRANSCRIPT: &str = "transcript.json";
const CACHE: &str = "cache";
const WORK: &str = "transcribe";
const SOUND: &str = "sound.f32";

#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptFile {
    pub transcript: Transcript,
    pub newer: Option<u32>,
}

pub fn read(dir: &Path) -> Result<Option<TranscriptFile>> {
    let file =
        JsonFile::<Transcript>::open_existing(&dir.join(TRANSCRIPT), FormatKind::Transcript)?;
    let Some(file) = file else { return Ok(None) };
    let newer = file.newer_version();
    if newer.is_none() {
        file.value.check()?;
    }
    Ok(Some(TranscriptFile {
        transcript: file.value,
        newer,
    }))
}

impl EditLock {
    pub fn read_transcript(&self) -> Result<Option<TranscriptFile>> {
        self.still_held()?;
        read(&self.dir)
    }

    pub fn write_transcript(&self, transcript: &Transcript) -> Result<()> {
        if let Some(version) = self.read_transcript()?.and_then(|f| f.newer) {
            return Err(Error::NewerVersion { version });
        }
        transcript.check()?;
        let kind = FormatKind::Transcript;
        let bytes = json_bytes(&Envelope::new(kind, transcript))?;
        parse_envelope::<Transcript>(kind, &String::from_utf8_lossy(&bytes))?;
        replace_atomic(&self.dir.join(TRANSCRIPT), &bytes)
    }
}

/// The one transcription a project can have under way, and its private folder.
#[derive(Debug)]
pub struct Work {
    dir: PathBuf,
    lock: File,
}

impl Work {
    pub fn begin(project: &Path) -> Result<Option<Work>> {
        let cache = project.join(CACHE);
        make_dir(&cache)?;
        let dir = cache.join(WORK);
        loop {
            make_dir(&dir)?;
            let flags = OFlags::NOFOLLOW | OFlags::DIRECTORY;
            let opened = OpenOptions::new()
                .read(true)
                .custom_flags(flags.bits() as i32)
                .open(&dir);
            let lock = match opened {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                opened => opened.map_err(io(&dir))?,
            };
            match lock.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => return Ok(None),
                Err(TryLockError::Error(e)) => return Err(io(&dir)(e)),
            }
            // Its last holder may have removed it since it was opened.
            if !is_at(&lock, &dir)? {
                continue;
            }
            let work = Work { dir, lock };
            work.clear()?;
            return Ok(Some(work));
        }
    }

    pub fn sound(&self, size: u64) -> Result<Sound> {
        check_space(&self.dir, size)?;
        let path = self.dir.join(SOUND);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(io(&path))?;
        Ok(Sound {
            path,
            file,
            size,
            written: 0,
        })
    }

    fn clear(&self) -> Result<()> {
        for left in std::fs::read_dir(&self.dir).map_err(io(&self.dir))? {
            let left = left.map_err(io(&self.dir))?;
            let path = left.path();
            let is_dir = left.file_type().map_err(io(&path))?.is_dir();
            let removed = if is_dir {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            removed.map_err(io(&path))?;
        }
        Ok(())
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        // Closing is not enough while a child being started still has a copy of the open folder.
        let _ = self.lock.unlock();
    }
}

#[derive(Debug)]
pub struct Sound {
    path: PathBuf,
    file: File,
    size: u64,
    written: u64,
}

impl Sound {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn written(&self) -> u64 {
        self.written
    }

    pub fn append(&mut self, bytes: &[u8]) -> Result<()> {
        match self.file.write_all(bytes) {
            Ok(()) => {
                self.written += bytes.len() as u64;
                Ok(())
            }
            Err(e) if e.kind() == ErrorKind::StorageFull => {
                let needed = self.size.saturating_sub(self.written).max(1);
                check_space(&self.path, needed)?;
                Err(io(&self.path)(e))
            }
            Err(e) => Err(io(&self.path)(e)),
        }
    }
}

fn make_dir(dir: &Path) -> Result<()> {
    match DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(io(dir)(e)),
        _ => {}
    }
    // A project folder can come from someone else: a link here must not lead elsewhere.
    match dir.symlink_metadata() {
        Ok(found) if !found.is_dir() => Err(io(dir)(ErrorKind::NotADirectory.into())),
        Err(e) if e.kind() != ErrorKind::NotFound => Err(io(dir)(e)),
        _ => Ok(()),
    }
}
