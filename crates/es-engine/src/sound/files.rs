use super::{Error, Result};
use crate::tool;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::Duration;

const PREFIX: &str = "sound-";
const DIGITS: usize = 32;

pub(super) fn is_ours(name: &str) -> bool {
    let rest = name
        .strip_prefix(PREFIX)
        .and_then(|n| n.split_at_checked(DIGITS));
    rest.is_some_and(|(key, end)| {
        key.bytes().all(|b| b.is_ascii_hexdigit())
            && (end == ".wav" || end == ".f32" || end.ends_with(".part"))
    })
}

pub(super) fn is_partial(name: &str) -> bool {
    is_ours(name) && name.ends_with(".part")
}

pub(super) fn remove(work: &Path, unwanted: impl Fn(&str) -> bool) {
    for entry in fs::read_dir(work).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(&unwanted)
            && let Err(e) = fs::remove_file(entry.path())
        {
            tracing::warn!("{} was not removed: {e}", entry.path().display());
        }
    }
}

pub(super) struct Lock {
    _file: File,
}

impl Lock {
    pub fn take(work: &Path, cancel: &AtomicBool) -> Result<Lock> {
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).write(true);
        let file = options.open(work.join("sound.lock"))?;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Lock { _file: file }),
                Err(TryLockError::WouldBlock) => {
                    tool::check(cancel)?;
                    thread::sleep(Duration::from_millis(50));
                }
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
    }
}

pub(super) struct Partial {
    pub name: String,
    path: PathBuf,
}

impl Partial {
    pub fn create(work: &Path, name: &str) -> Result<Partial> {
        // An ffmpeg that outlived a killed run may still write under that run's name.
        let name = format!("{name}.{}.part", std::process::id());
        let path = work.join(&name);
        File::create_new(&path)?;
        Ok(Partial { name, path })
    }

    pub fn with(work: &Path, name: &str, bytes: &[u8]) -> Result<Partial> {
        let partial = Partial::create(work, name)?;
        let mut file = OpenOptions::new().write(true).open(&partial.path)?;
        file.write_all(bytes)?;
        Ok(partial)
    }

    pub fn keep(self, name: &str) -> Result<()> {
        // Its name says that it is whole, also after a power cut.
        File::open(&self.path)?.sync_all()?;
        Ok(fs::rename(&self.path, self.path.with_file_name(name))?)
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) struct Key(Sha256);

impl Key {
    pub fn new(version: &str) -> Key {
        let mut key = Key(Sha256::new());
        key.add(version);
        key
    }

    pub fn add(&mut self, part: impl AsRef<[u8]>) {
        self.0.update((part.as_ref().len() as u64).to_le_bytes());
        self.0.update(part);
    }

    pub fn add_file(&mut self, folder: &Path, path: &Path) -> Result<()> {
        // As written in the document, so that a moved project keeps its files.
        self.add(path.as_os_str().as_encoded_bytes());
        let path = &folder.join(path);
        let found = match fs::metadata(path) {
            Ok(m) if m.is_file() => m,
            Ok(_) => return Err(Error::Missing(path.to_owned())),
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                return Err(Error::Missing(path.to_owned()));
            }
            Err(e) => return Err(e.into()),
        };
        let (size, seconds, nanos) = (found.size(), found.mtime(), found.mtime_nsec());
        self.add(format!("{size} {seconds} {nanos}"));
        Ok(())
    }

    pub fn name(self, extension: &str) -> String {
        let digits: String = self.0.finalize()[..DIGITS / 2]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("{PREFIX}{digits}.{extension}")
    }
}
