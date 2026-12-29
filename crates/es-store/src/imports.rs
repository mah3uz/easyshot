use crate::atomic::TEMP_PREFIX;
use crate::edit::{self, EDIT, EditLock, HeldBy, LOCK, LockAttempt};
use crate::error::{Result, io};
use crate::media::FOLDER_SUFFIX;
use crate::naming::exists;
use crate::recording::{CAPTURE, PROJECT};
use crate::sources::SOURCES;
use es_model::studio::SourceKind;
use std::path::{Path, PathBuf};

/// Skips an import that is still running: it holds its lock.
pub fn sweep(recordings_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(recordings_dir) else {
        return Vec::new();
    };
    let stopped = entries.flatten().filter(|entry| {
        let dir = entry.path();
        entry.file_type().is_ok_and(|t| t.is_dir())
            && dir.extension().is_some_and(|e| e == FOLDER_SUFFIX)
            && !exists(&dir.join(CAPTURE))
            && exists(&dir.join(LOCK))
    });
    let mut removed = Vec::new();
    for dir in stopped.map(|entry| entry.path()) {
        let gone = match EditLock::take(&dir, HeldBy::Window) {
            Ok(LockAttempt::Taken(lock)) => discard(&lock),
            Ok(LockAttempt::Held(_)) => continue,
            Err(error) => Err(error),
        };
        match gone {
            Ok(true) => removed.push(dir),
            Ok(false) => tracing::warn!(dir = %dir.display(), "a stopped import is kept"),
            Err(error) => {
                tracing::warn!(%error, dir = %dir.display(), "a stopped import is not removed")
            }
        }
    }
    removed
}

/// False, with nothing removed, when the folder holds anything the import may not have made.
pub fn discard(lock: &EditLock) -> Result<bool> {
    lock.still_held()?;
    let dir = &lock.dir;
    let Some(files) = made_by_import(dir)? else {
        return Ok(false);
    };
    for file in files {
        std::fs::remove_file(&file).map_err(io(&file))?;
    }
    let sources = dir.join(SOURCES);
    if exists(&sources) {
        std::fs::remove_dir(&sources).map_err(io(&sources))?;
    }
    // Last: a folder without its lock file is not known as an import at the next start.
    let lock = dir.join(LOCK);
    std::fs::remove_file(&lock).map_err(io(&lock))?;
    std::fs::remove_dir(dir).map_err(io(dir))?;
    Ok(true)
}

fn made_by_import(dir: &Path) -> Result<Option<Vec<PathBuf>>> {
    let mut made = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(io(dir))? {
        let entry = entry.map_err(io(dir))?;
        let kind = entry.file_type().map_err(io(dir))?;
        let name = entry.file_name();
        if kind.is_file() && (name == EDIT || name == PROJECT || is_part(&name)) {
            made.push(entry.path());
        } else if kind.is_dir() && name == SOURCES {
            let sources = entry.path();
            for part in std::fs::read_dir(&sources).map_err(io(&sources))? {
                let part = part.map_err(io(&sources))?;
                let is_file = part.file_type().map_err(io(&sources))?.is_file();
                if !is_file || !is_part(&part.file_name()) {
                    return Ok(None);
                }
                made.push(part.path());
            }
        } else if !(kind.is_file() && name == LOCK) {
            return Ok(None);
        }
    }
    let is_as_imported = edit::read(dir)?.is_none_or(|file| {
        let document = file.document;
        file.newer.is_none()
            && document.rev == 0
            && matches!(&document.sources[..], [s] if s.kind == SourceKind::Imported)
    });
    Ok(is_as_imported.then_some(made))
}

fn is_part(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| n.starts_with(TEMP_PREFIX))
}
