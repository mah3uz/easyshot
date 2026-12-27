use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LaneError {
    #[error("{0} is not a file")]
    NotFound(PathBuf),
    #[error("the file has no sound track {0}")]
    NoTrack(usize),
    #[error("ffmpeg is not installed")]
    NoFfmpeg,
    #[error("no space left on the disk")]
    NoSpace,
    #[error("{0}")]
    Failed(String),
}

impl From<std::io::Error> for LaneError {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => Self::NoSpace,
            _ => Self::Failed(e.to_string()),
        }
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The child must never reach the user's display or session bus.
pub(crate) fn ffmpeg(program: &Path, source: &Path, before: &[&str]) -> Command {
    let mut input = std::ffi::OsString::from("file:");
    input.push(source);
    let mut command = Command::new(program);
    command
        .args(["-hide_banner", "-nostats", "-nostdin"])
        .args(before)
        .arg("-i")
        .arg(input)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

#[derive(Default)]
pub(crate) struct Slot {
    child: Mutex<Option<Child>>,
    quit: AtomicBool,
}

impl Slot {
    pub(crate) fn quit(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    pub(crate) fn stop(&self) {
        let mut child = lock(&self.child);
        self.quit.store(true, Ordering::Relaxed);
        if let Some(child) = child.as_mut() {
            let _ = child.kill();
        }
    }

    pub(crate) fn run(
        &self,
        mut command: Command,
        mut stdout: impl FnMut(&[u8]),
    ) -> Result<String, LaneError> {
        let (out, err) = {
            let mut slot = lock(&self.child);
            if self.quit() {
                return Err(LaneError::Failed("stopped".to_owned()));
            }
            let mut child = command.spawn().map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => LaneError::NoFfmpeg,
                _ => e.into(),
            })?;
            let pipes = (child.stdout.take(), child.stderr.take());
            *slot = Some(child);
            pipes
        };
        let errors = std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut err) = err {
                let _ = err.read_to_end(&mut text);
            }
            String::from_utf8_lossy(&text).into_owned()
        });
        if let Some(mut out) = out {
            let mut buffer = vec![0; 1 << 16];
            while let Ok(n @ 1..) = out.read(&mut buffer) {
                stdout(&buffer[..n]);
            }
        }
        let child = lock(&self.child).take();
        let status = child.map(|mut c| c.wait()).transpose()?;
        let text = errors.join().unwrap_or_default();
        if status.is_some_and(|s| s.success()) {
            return Ok(text);
        }
        if text.contains("No space left") {
            return Err(LaneError::NoSpace);
        }
        let mut lines = text.trim().lines();
        let why = lines
            .clone()
            .find(|l| l.contains("matches no streams"))
            .or_else(|| lines.next_back())
            .unwrap_or_default();
        Err(LaneError::Failed(why.to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    size: u64,
    modified: u64,
}

impl Stamp {
    pub(crate) fn of(source: &Path) -> Result<Stamp, LaneError> {
        let missing = || LaneError::NotFound(source.to_owned());
        let meta = std::fs::metadata(source).map_err(|_| missing())?;
        if !meta.is_file() {
            return Err(missing());
        }
        let modified = meta
            .modified()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Ok(Stamp {
            size: meta.len(),
            modified: modified.as_nanos() as u64,
        })
    }

    pub(crate) fn header(&self, magic: &[u8; 4]) -> Vec<u8> {
        let mut head = magic.to_vec();
        head.extend(1u32.to_le_bytes());
        head.extend(self.size.to_le_bytes());
        head.extend(self.modified.to_le_bytes());
        head
    }
}

/// FNV-1a: the name has to stay the same across builds.
pub(crate) fn name(source: &Path) -> String {
    let hash = source
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

pub(crate) fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = bytes.split_first_chunk()?;
    *bytes = rest;
    Some(*head)
}

/// A cache folder can come from someone else: a link here must not lead elsewhere.
pub(crate) fn folder(dir: &Path) -> Result<(), LaneError> {
    match dir.symlink_metadata() {
        Ok(found) if !found.is_dir() => Err(LaneError::Failed(format!(
            "{} is not a folder",
            dir.display()
        ))),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

// A part file whose process still runs may be in the middle of being written.
pub(crate) fn sweep(file: &Path) {
    let Some(entries) = file.parent().and_then(|f| std::fs::read_dir(f).ok()) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let writer = path
            .file_name()
            .and_then(|n| n.to_str()?.strip_suffix(".part")?.rsplit_once('.'))
            .and_then(|(_, tag)| tag.split_once('-')?.0.parse::<u32>().ok());
        if writer.is_some_and(|pid| !Path::new(&format!("/proc/{pid}")).exists()) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(crate) fn write(path: &Path, parts: &[&[u8]]) -> Result<(), LaneError> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        folder(dir)?;
    }
    let part = path.with_extension(format!("{}-{serial}.part", std::process::id()));
    let _ = std::fs::remove_file(&part);
    let written = std::fs::File::create_new(&part)
        .and_then(|file| {
            let mut file = std::io::BufWriter::new(file);
            parts.iter().try_for_each(|p| file.write_all(p))?;
            file.flush()
        })
        .and_then(|()| std::fs::rename(&part, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    Ok(written?)
}
