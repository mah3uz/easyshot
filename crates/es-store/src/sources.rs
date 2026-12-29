use crate::atomic::{TEMP_PREFIX, ensure_private_dir};
use crate::error::{Error, Result, io};
use crate::media::FOLDER_SUFFIX;
use crate::naming::{exists, unique_path};
use std::fs::{DirBuilder, File};
use std::io::{ErrorKind, Read, Write};
use std::ops::ControlFlow;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

pub const SOURCES: &str = "sources";
const CHUNK: usize = 1 << 20;
const MAX_STEM_BYTES: usize = 200;

pub fn create_project(recordings_dir: &Path, name: &str) -> Result<PathBuf> {
    ensure_private_dir(recordings_dir)?;
    let mut stem = name.replace(['/', '\0'], "-");
    while stem.len() > MAX_STEM_BYTES {
        stem.pop();
    }
    let stem = match stem.trim_matches(['.', ' ']) {
        "" => "video",
        stem => stem,
    };
    let folder = format!("{stem}.{FOLDER_SUFFIX}");
    loop {
        let path = unique_path(&folder, recordings_dir, "-", exists);
        match DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(io(&path)(e)),
        }
    }
}

pub fn copy_in(
    project: &Path,
    file: &Path,
    progress: &mut dyn FnMut(u64, u64) -> ControlFlow<()>,
) -> Result<PathBuf> {
    let dir = project.join(SOURCES);
    let mut from = File::open(file).map_err(io(file))?;
    let size = from.metadata().map_err(io(file))?.len();
    match DirBuilder::new().mode(0o700).create(&dir) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(io(&dir)(e)),
        _ => {}
    }
    // A project folder can come from someone else: a link here must not lead elsewhere.
    if !dir.symlink_metadata().map_err(io(&dir))?.is_dir() {
        return Err(io(&dir)(ErrorKind::NotADirectory.into()));
    }
    let copied = copy(&mut from, file, size, &dir, progress);
    if copied.is_err() {
        let _ = std::fs::remove_dir(&dir);
    }
    copied.map(|name| Path::new(SOURCES).join(name))
}

pub(crate) fn check_space(dir: &Path, needed: u64) -> Result<()> {
    let disk = rustix::fs::statvfs(dir).map_err(|e| io(dir)(e.into()))?;
    let free = disk.f_bavail.saturating_mul(disk.f_frsize);
    if needed > free {
        return Err(Error::NoSpace { needed, free });
    }
    Ok(())
}

fn copy(
    from: &mut File,
    file: &Path,
    size: u64,
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64) -> ControlFlow<()>,
) -> Result<std::ffi::OsString> {
    check_space(dir, size)?;
    let mut part = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .tempfile_in(dir)
        .map_err(io(dir))?;
    let mut chunk = vec![0; CHUNK];
    let mut done = 0;
    loop {
        if progress(done, size).is_break() {
            return Err(Error::Cancelled);
        }
        let n = from.read(&mut chunk).map_err(io(file))?;
        if n == 0 {
            break;
        }
        part.write_all(&chunk[..n]).map_err(io(dir))?;
        done += n as u64;
    }
    part.as_file().sync_all().map_err(io(dir))?;
    let name = file.file_name().unwrap_or("video".as_ref());
    let name = name.to_string_lossy();
    loop {
        let path = unique_path(&name, dir, "-", exists);
        match part.persist_noclobber(&path) {
            Ok(_) => {
                File::open(dir)
                    .and_then(|d| d.sync_all())
                    .map_err(io(dir))?;
                return Ok(path.file_name().unwrap_or_default().to_owned());
            }
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => part = e.file,
            Err(e) => return Err(io(&path)(e.error)),
        }
    }
}

pub fn remove_copy(project: &Path, copy: &Path) {
    if copy.starts_with(SOURCES) {
        let _ = std::fs::remove_file(project.join(copy));
        let _ = std::fs::remove_dir(project.join(SOURCES));
    }
}

pub fn same_contents(a: &Path, b: &Path) -> Result<bool> {
    let (mut left, mut right) = (File::open(a).map_err(io(a))?, File::open(b).map_err(io(b))?);
    let (l, r) = (
        left.metadata().map_err(io(a))?,
        right.metadata().map_err(io(b))?,
    );
    if (l.dev(), l.ino()) == (r.dev(), r.ino()) {
        return Ok(true);
    }
    if l.len() != r.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0; CHUNK], vec![0; CHUNK]);
    let mut remaining = l.len();
    while remaining > 0 {
        let n = remaining.min(CHUNK as u64) as usize;
        left.read_exact(&mut x[..n]).map_err(io(a))?;
        right.read_exact(&mut y[..n]).map_err(io(b))?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
        remaining -= n as u64;
    }
    Ok(true)
}
