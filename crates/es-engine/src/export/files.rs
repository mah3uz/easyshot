use super::{Error, Result};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const PREFIX: &str = ".easyshot-export-";
const TRIES: u32 = 1000;

/// Its lock ends with the process, however that ends, and so tells a live run from a leftover.
pub(super) struct Held {
    pub path: PathBuf,
    lock: File,
}

impl Held {
    pub fn file(folder: &Path) -> Result<Held> {
        Held::make(folder, ".part", |path| File::create_new(path))
    }

    pub fn folder(folder: &Path) -> Result<Held> {
        Held::make(folder, "", |path| {
            fs::create_dir(path)?;
            File::open(path)
        })
    }

    fn make(folder: &Path, end: &str, make: impl Fn(&Path) -> io::Result<File>) -> Result<Held> {
        for n in 0..TRIES {
            let path = folder.join(format!("{PREFIX}{}-{n}{end}", std::process::id()));
            let lock = match make(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) if e.kind() == ErrorKind::NotFound && folder.is_dir() => continue,
                Err(e) => return Err(e.into()),
            };
            match lock.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => continue,
                // A disk without locks: a sweep cannot take one either, so it removes nothing.
                Err(TryLockError::Error(error)) => tracing::warn!(%error, "no lock"),
            }
            // Until the lock, another run could take this one for a leftover.
            if is_at(&lock, &path) {
                return Ok(Held { path, lock });
            }
        }
        Err(io::Error::from(ErrorKind::AlreadyExists).into())
    }

    pub fn handle(&self) -> io::Result<File> {
        self.lock.try_clone()
    }

    pub fn place(&self, target: &Path) -> Result<()> {
        let exists = || Error::Exists(target.to_owned());
        match renameat_with(CWD, &self.path, CWD, target, RenameFlags::NOREPLACE) {
            Ok(()) => {}
            Err(Errno::EXIST) => return Err(exists()),
            Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => link(&self.path, target)?,
            Err(e) => return Err(io::Error::from(e).into()),
        }
        let folder = target.parent().map(File::open);
        if let Some(Err(error)) = folder.map(|f| f.and_then(|f| f.sync_all())) {
            tracing::warn!(%error, "the folder of the new file was not flushed");
        }
        Ok(())
    }
}

/// For a disk whose rename cannot refuse to replace a file, such as NFS.
fn link(from: &Path, target: &Path) -> Result<()> {
    fs::hard_link(from, target).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => Error::Exists(target.to_owned()),
        _ => e.into(),
    })
}

impl Drop for Held {
    fn drop(&mut self) {
        remove(&self.lock, &self.path);
    }
}

fn is_at(file: &File, path: &Path) -> bool {
    let id = |m: fs::Metadata| (m.dev(), m.ino());
    match (file.metadata(), fs::symlink_metadata(path)) {
        (Ok(file), Ok(there)) => id(file) == id(there),
        _ => false,
    }
}

fn remove(locked: &File, path: &Path) {
    if !is_at(locked, path) {
        return;
    }
    let removed = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(e) = removed {
        tracing::warn!("{} was not removed: {e}", path.display());
    }
}

fn is_ours(name: &str) -> bool {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    name.strip_prefix(PREFIX)
        .map(|rest| rest.strip_suffix(".part").unwrap_or(rest))
        .and_then(|rest| rest.split_once('-'))
        .is_some_and(|(process, n)| number(process) && number(n))
}

pub(super) fn sweep(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let plain = entry.file_type().is_ok_and(|t| t.is_file() || t.is_dir());
        if !plain || !entry.file_name().to_str().is_some_and(is_ours) {
            continue;
        }
        if let Ok(left) = File::open(entry.path())
            && left.try_lock().is_ok()
        {
            remove(&left, &entry.path());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_sweep_takes_leftovers_and_neither_live_files_nor_those_of_others() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        fs::write(at(".easyshot-export-12-0.part"), b"left").unwrap();
        fs::create_dir(at(".easyshot-export-12-3")).unwrap();
        fs::write(at(".easyshot-export-12-3/sound.wav"), b"left").unwrap();
        let others = [
            ".easyshot-export-.part",
            ".easyshot-export-mine-1.part",
            "video.mp4",
        ];
        for name in others {
            fs::write(at(name), b"kept").unwrap();
        }
        let (file, folder) = (
            Held::file(dir.path()).unwrap(),
            Held::folder(dir.path()).unwrap(),
        );
        sweep(dir.path());
        assert!(file.path.exists() && folder.path.exists());
        assert_eq!(names(dir.path()).len(), others.len() + 2);
        drop((file, folder));
        assert_eq!(names(dir.path()), others);
    }

    #[test]
    fn a_file_swept_before_its_lock_is_made_again() {
        let dir = tempfile::tempdir().unwrap();
        let made = std::cell::Cell::new(0);
        let held = Held::make(dir.path(), ".part", |path| {
            let file = File::create_new(path)?;
            if made.replace(made.get() + 1) == 0 {
                sweep(dir.path());
            }
            Ok(file)
        });
        assert!(held.unwrap().path.exists());
        assert_eq!(made.get(), 2);
    }

    #[test]
    fn runs_that_start_while_others_sweep_keep_their_files() {
        let dir = tempfile::tempdir().unwrap();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..300 {
                        sweep(dir.path());
                        let file = Held::file(dir.path()).unwrap();
                        let folder = Held::folder(dir.path()).unwrap();
                        assert!(is_at(&file.lock, &file.path));
                        assert!(is_at(&folder.lock, &folder.path));
                    }
                });
            }
        });
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn a_file_put_in_place_never_replaces_one() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("video.mp4");
        fs::write(&target, b"first").unwrap();
        let placed = Held::file(dir.path()).unwrap().place(&target);
        assert!(matches!(placed, Err(Error::Exists(path)) if path == target));
        let part = Held::file(dir.path()).unwrap();
        assert!(matches!(link(&part.path, &target), Err(Error::Exists(_))));
        drop(part);
        assert_eq!(fs::read(&target).unwrap(), b"first");
        assert_eq!(names(dir.path()), ["video.mp4"]);

        let part = Held::file(dir.path()).unwrap();
        fs::write(&part.path, b"second").unwrap();
        part.place(&dir.path().join("other.mp4")).unwrap();
        assert_eq!(names(dir.path()), ["other.mp4", "video.mp4"]);
    }
}
