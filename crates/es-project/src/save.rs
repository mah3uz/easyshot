use crate::error::{Error, Result, reading};
use crate::music;
use crate::transcribe::Heard;
use es_model::studio::{EditDocument, Transcript};
use es_store::edit::{EDIT, EditLock, HeldBy, LockAttempt};
use es_store::transcript::TRANSCRIPT;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ProjectFile {
    dir: PathBuf,
    rev: Option<u64>,
    lock: Option<EditLock>,
}

impl ProjectFile {
    pub(crate) fn new(dir: &Path, rev: Option<u64>) -> Self {
        Self {
            dir: dir.to_path_buf(),
            rev,
            lock: None,
        }
    }

    pub(crate) fn is_new(&self) -> bool {
        self.rev.is_none()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn lock(&mut self, by: HeldBy) -> Result<()> {
        if self.lock.is_some() {
            return Ok(());
        }
        match EditLock::take(&self.dir, by).map_err(Error::Store)? {
            LockAttempt::Taken(lock) => self.lock = Some(lock),
            LockAttempt::Held(holder) => return Err(Error::Locked(holder)),
        }
        Ok(())
    }

    pub fn is_locked(&self) -> bool {
        self.lock.is_some()
    }

    pub fn unlock(&mut self) {
        self.lock = None;
    }

    pub(crate) fn held(&self) -> Result<&EditLock> {
        self.lock.as_ref().ok_or(Error::NotLocked)
    }

    /// What is on disk now becomes what the next save may replace. Read as `open` reads it.
    pub fn reread(&mut self) -> Result<Option<EditDocument>> {
        let lock = self.lock.as_ref().ok_or(Error::NotLocked)?;
        let on_disk = lock.read().map_err(reading(EDIT))?;
        if let Some(version) = on_disk.as_ref().and_then(|f| f.newer) {
            let file = EDIT;
            return Err(Error::Newer { file, version });
        }
        let on_disk = on_disk.map(|f| f.document);
        self.rev = on_disk.as_ref().map(|d| d.rev);
        Ok(on_disk.map(|doc| music::as_piece(&self.dir, doc)))
    }

    pub fn save_transcript(&self, heard: &Heard) -> Result<()> {
        heard.save(self.lock.as_ref().ok_or(Error::NotLocked)?, &self.dir)
    }

    /// The transcript must have been read after the lock was taken.
    pub fn write_transcript(&self, transcript: &Transcript) -> Result<()> {
        let lock = self.held()?;
        lock.write_transcript(transcript)
            .map_err(reading(TRANSCRIPT))
    }

    pub fn save(&mut self, document: &EditDocument) -> Result<()> {
        let lock = self.lock.as_ref().ok_or(Error::NotLocked)?;
        document.check().map_err(Error::Invalid)?;
        let on_disk = lock.read().map_err(reading(EDIT))?;
        if let Some(version) = on_disk.as_ref().and_then(|f| f.newer) {
            let file = EDIT;
            return Err(Error::Newer { file, version });
        }
        let on_disk = on_disk.map(|f| f.document);
        let rev = on_disk.as_ref().map(|d| d.rev);
        if on_disk.as_ref() == Some(document) {
            self.rev = rev;
            return Ok(());
        }
        if rev != self.rev {
            return Err(Error::Conflict {
                expected: self.rev,
                on_disk: rev,
            });
        }
        // Another reader tells a changed file only by its rev.
        if rev.is_some_and(|rev| document.rev <= rev) {
            return Err(Error::RevNotRaised(document.rev));
        }
        lock.write(document).map_err(Error::Store)?;
        self.rev = Some(document.rev);
        Ok(())
    }
}
