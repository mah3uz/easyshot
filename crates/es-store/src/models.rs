use crate::atomic::{ensure_private_dir, sync_dir};
use crate::error::{Result, io};
use crate::paths::Paths;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Seek, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const BLOCK: usize = 1 << 20;

pub fn file(paths: &Paths, name: &str) -> PathBuf {
    paths.speech_models_dir().join(name)
}

fn part_file(paths: &Paths, name: &str) -> PathBuf {
    file(paths, &format!("{name}.part"))
}

pub fn size(paths: &Paths, name: &str) -> Result<Option<u64>> {
    size_of(&file(paths, name))
}

pub fn part_size(paths: &Paths, name: &str) -> Result<Option<u64>> {
    size_of(&part_file(paths, name))
}

fn size_of(path: &Path) -> Result<Option<u64>> {
    match std::fs::metadata(path) {
        Ok(found) => Ok(Some(found.len())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(path)(e)),
    }
}

pub fn matches(paths: &Paths, name: &str, sha256: &str) -> Result<bool> {
    let path = file(paths, name);
    match File::open(&path) {
        Ok(file) => Ok(hash(&path, &file, || true)?.is_some_and(|found| found == sha256)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io(&path)(e)),
    }
}

pub fn remove(paths: &Paths, name: &str) -> Result<bool> {
    let part = part_file(paths, name);
    let claim = claim(&part, false)?;
    if matches!(claim, Claim::Busy) {
        return Ok(false);
    }
    let path = file(paths, name);
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(&path)(e)),
        _ => {}
    }
    if let Claim::Held(_lock) = claim {
        std::fs::remove_file(&part).map_err(io(&part))?;
    }
    Ok(true)
}

enum Claim {
    Held(File),
    Busy,
    Missing,
}

fn claim(path: &Path, create: bool) -> Result<Claim> {
    loop {
        let opened = OpenOptions::new()
            .read(true)
            .append(true)
            .create(create)
            .mode(0o600)
            .open(path);
        let file = match opened {
            Err(e) if e.kind() == ErrorKind::NotFound && !create => return Ok(Claim::Missing),
            opened => opened.map_err(io(path))?,
        };
        match file.try_lock() {
            // Its last holder may have renamed it since it was opened, and it is then the finished model.
            Ok(()) if is_at(&file, path)? => return Ok(Claim::Held(file)),
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(Claim::Busy),
            Err(TryLockError::Error(e)) => return Err(io(path)(e)),
        }
    }
}

pub(crate) fn is_at(file: &File, path: &Path) -> Result<bool> {
    let ours = file.metadata().map_err(io(path))?;
    match std::fs::metadata(path) {
        Ok(there) => Ok((there.dev(), there.ino()) == (ours.dev(), ours.ino())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io(path)(e)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Ready,
    WrongHash,
    Stopped,
}

#[derive(Debug)]
pub struct Part {
    file: File,
    path: PathBuf,
    target: PathBuf,
    size: u64,
}

impl Part {
    pub fn open(paths: &Paths, name: &str) -> Result<Option<Self>> {
        ensure_private_dir(&paths.speech_models_dir())?;
        let path = part_file(paths, name);
        let Claim::Held(file) = claim(&path, true)? else {
            return Ok(None);
        };
        let size = file.metadata().map_err(io(&path))?.len();
        Ok(Some(Self {
            file,
            path,
            target: self::file(paths, name),
            size,
        }))
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn free_space(&self) -> Result<u64> {
        let disk = rustix::fs::fstatvfs(&self.file).map_err(|e| io(&self.path)(e.into()))?;
        Ok(disk.f_bavail.saturating_mul(disk.f_frsize))
    }

    pub fn append(&mut self, bytes: &[u8]) -> Result<()> {
        self.file.write_all(bytes).map_err(io(&self.path))?;
        self.size += bytes.len() as u64;
        Ok(())
    }

    pub fn restart(&mut self) -> Result<()> {
        self.file.set_len(0).map_err(io(&self.path))?;
        self.size = 0;
        Ok(())
    }

    pub fn discard(self) -> Result<()> {
        std::fs::remove_file(&self.path).map_err(io(&self.path))
    }

    pub fn finish(self, sha256: &str, keep_going: impl FnMut() -> bool) -> Result<Finish> {
        let Some(found) = hash(&self.path, &self.file, keep_going)? else {
            return Ok(Finish::Stopped);
        };
        if found != sha256 {
            self.discard()?;
            return Ok(Finish::WrongHash);
        }
        self.file.sync_all().map_err(io(&self.path))?;
        std::fs::rename(&self.path, &self.target).map_err(io(&self.target))?;
        if let Some(dir) = self.target.parent() {
            sync_dir(dir)?;
        }
        Ok(Finish::Ready)
    }
}

fn hash(
    path: &Path,
    mut file: &File,
    mut keep_going: impl FnMut() -> bool,
) -> Result<Option<String>> {
    file.rewind().map_err(io(path))?;
    let mut sha = Sha256::new();
    let mut block = vec![0; BLOCK];
    loop {
        if !keep_going() {
            return Ok(None);
        }
        match file.read(&mut block) {
            Ok(0) => break,
            Ok(read) => sha.update(&block[..read]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(io(path)(e)),
        }
    }
    Ok(Some(
        sha.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_that_became_the_model_is_no_longer_a_part() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("model.part");
        std::fs::write(&part, b"whole").unwrap();
        let late = File::open(&part).unwrap();
        assert!(is_at(&late, &part).unwrap());

        std::fs::rename(&part, dir.path().join("model")).unwrap();
        assert!(!is_at(&late, &part).unwrap());
        std::fs::write(&part, b"").unwrap();
        assert!(!is_at(&late, &part).unwrap());
    }

    #[test]
    fn a_download_that_starts_while_another_finishes_never_writes_into_the_model() {
        const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::rooted(root.path());
        std::thread::scope(|scope| {
            let late = scope.spawn(|| {
                for _ in 0..20_000 {
                    if let Some(mut part) = Part::open(&paths, "model").unwrap() {
                        part.append(b"x").unwrap();
                        part.discard().unwrap();
                    }
                }
            });
            while !late.is_finished() {
                if let Some(mut part) = Part::open(&paths, "model").unwrap() {
                    part.append(b"abc").unwrap();
                    assert_eq!(part.finish(ABC, || true).unwrap(), Finish::Ready);
                }
                assert_ne!(size(&paths, "model").unwrap(), Some(4));
            }
        });
        assert!(matches(&paths, "model", ABC).unwrap());
    }
}
