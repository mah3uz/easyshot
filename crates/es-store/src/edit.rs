use crate::atomic::{json_bytes, replace_atomic};
use crate::error::{Error, Result, io};
use crate::json::{JsonFile, parse_envelope};
use es_model::studio::EditDocument;
use es_model::{Envelope, FormatKind};
use rustix::fs::OFlags;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

pub const EDIT: &str = "edit.json";
pub const LOCK: &str = "edit.lock";
const LOCK_FORMAT: &str = "easyshot.edit-lock";

#[derive(Debug, Clone, PartialEq)]
pub struct EditFile {
    pub document: EditDocument,
    pub newer: Option<u32>,
}

pub fn read(dir: &Path) -> Result<Option<EditFile>> {
    let file = JsonFile::open_existing(&dir.join(EDIT), FormatKind::Edit)?;
    Ok(file.map(|f| EditFile {
        newer: f.newer_version(),
        document: f.value,
    }))
}

/// Cheap enough to ask of every recording: nothing but the rev is read into memory.
pub fn has_edits(dir: &Path) -> bool {
    #[derive(Deserialize)]
    struct Rev {
        rev: u64,
    }
    let Ok(file) = File::open(dir.join(EDIT)) else {
        return false;
    };
    let read: serde_json::Result<Rev> = serde_json::from_reader(std::io::BufReader::new(file));
    read.is_ok_and(|read| read.rev > 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldBy {
    Window,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub by: HeldBy,
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
}

#[derive(Debug)]
pub enum LockAttempt {
    Taken(EditLock),
    Held(Option<Holder>),
}

#[derive(Debug)]
pub struct EditLock {
    pub(crate) dir: PathBuf,
    file: File,
}

impl EditLock {
    pub fn take(dir: &Path, by: HeldBy) -> Result<LockAttempt> {
        let path = dir.join(LOCK);
        // A recording folder can come from someone else: a link here must not lead to another file.
        let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(flags.bits() as i32)
            .open(&path)
            .map_err(io(&path))?;
        if !file.metadata().map_err(io(&path))?.is_file() {
            return Err(io(&path)(ErrorKind::InvalidInput.into()));
        }
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(LockAttempt::Held(holder(&file))),
            Err(TryLockError::Error(e)) => return Err(io(&path)(e)),
        }
        let lock = Self {
            dir: dir.to_path_buf(),
            file,
        };
        lock.still_held()?;
        lock.name_holder(by).map_err(io(&path))?;
        Ok(LockAttempt::Taken(lock))
    }

    pub fn read(&self) -> Result<Option<EditFile>> {
        self.still_held()?;
        read(&self.dir)
    }

    pub fn write(&self, document: &EditDocument) -> Result<()> {
        if let Some(version) = self.read()?.and_then(|f| f.newer) {
            return Err(Error::NewerVersion { version });
        }
        let bytes = json_bytes(&Envelope {
            version: document.format_version(),
            ..Envelope::new(FormatKind::Edit, document)
        })?;
        // JSON has no NaN: it is written as null, and the file would never open again.
        parse_envelope::<EditDocument>(FormatKind::Edit, &String::from_utf8_lossy(&bytes))?;
        replace_atomic(&self.dir.join(EDIT), &bytes)
    }

    /// Whoever removes or replaces the lock file lets a second holder in.
    pub(crate) fn still_held(&self) -> Result<()> {
        let path = self.dir.join(LOCK);
        let ours = self.file.metadata().map_err(io(&path))?;
        let there = path.symlink_metadata().map_err(io(&path))?;
        if (ours.dev(), ours.ino()) == (there.dev(), there.ino()) {
            Ok(())
        } else {
            Err(io(&path)(ErrorKind::NotFound.into()))
        }
    }

    fn name_holder(&self, by: HeldBy) -> std::io::Result<()> {
        let text = serde_json::to_vec(&Envelope {
            format: LOCK_FORMAT.into(),
            version: 1,
            body: Holder {
                by,
                since: OffsetDateTime::now_utc(),
            },
        })?;
        self.file.set_len(0)?;
        (&self.file).write_all(&text)
    }
}

impl Drop for EditLock {
    fn drop(&mut self) {
        let _ = self.file.set_len(0);
        // Closing is not enough while a child being started still has a copy of the open file.
        let _ = self.file.unlock();
    }
}

/// Only a hint: a program that was killed leaves its name behind, and the lock tells the rest.
pub fn named_holder(dir: &Path) -> Option<Holder> {
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(dir.join(LOCK))
        .ok()?;
    file.metadata().ok()?.is_file().then(|| holder(&file))?
}

fn holder(file: &File) -> Option<Holder> {
    let mut text = Vec::new();
    file.take(4096).read_to_end(&mut text).ok()?;
    let found: Envelope<Holder> = serde_json::from_slice(&text).ok()?;
    (found.format == LOCK_FORMAT).then_some(found.body)
}
