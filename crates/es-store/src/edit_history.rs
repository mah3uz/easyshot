use crate::atomic::replace_atomic;
use crate::edit::EditLock;
use crate::error::{Error, Result, io};
use crate::json::{parse_envelope, parse_err};
use es_model::studio::{EditHistory, IdCounter};
use es_model::{Envelope, FormatKind};
use rustix::fs::OFlags;
use rustix::io::Errno;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

pub const EDIT_HISTORY: &str = "edit-history.json";
pub const MAX_STEPS: usize = 50;
pub const MAX_BYTES: usize = 8 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct EditHistoryFile {
    pub history: EditHistory,
    pub newer: Option<u32>,
}

pub fn read(dir: &Path) -> Result<Option<EditHistoryFile>> {
    let path = dir.join(EDIT_HISTORY);
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(&path);
    let file = match opened {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) if e.raw_os_error() == Some(Errno::LOOP.raw_os_error()) => return Ok(None),
        Err(e) => return Err(io(&path)(e)),
    };
    if !file.metadata().map_err(io(&path))?.is_file() {
        return Ok(None);
    }
    // Room for a newer version's larger file, which must still be seen as newer.
    let mut bytes = Vec::new();
    let limit = 8 * MAX_BYTES as u64;
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(io(&path))?;
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(None);
    };
    let Ok((history, newer)) = parse_envelope::<EditHistory>(FormatKind::EditHistory, &text) else {
        return Ok(None);
    };
    let sound = newer.is_some() || is_sound(&history);
    Ok(sound.then_some(EditHistoryFile { history, newer }))
}

fn is_sound(history: &EditHistory) -> bool {
    let steps = history.undo.iter().chain(&history.redo);
    std::iter::once(&history.current)
        .chain(steps.map(|step| &step.document))
        .all(|doc| doc.rev <= IdCounter::MAX && doc.check().is_ok())
}

impl EditLock {
    pub fn write_history(&self, history: &mut EditHistory) -> Result<()> {
        self.still_held()?;
        if let Some(version) = read(&self.dir)?.and_then(|f| f.newer) {
            return Err(Error::NewerVersion { version });
        }
        let path = self.dir.join(EDIT_HISTORY);
        let excess = history.undo.len().saturating_sub(MAX_STEPS);
        history.undo.drain(..excess);
        let mut size = bytes(&Envelope::new(FormatKind::EditHistory, &*history))?.len();
        while size > MAX_BYTES {
            let list = match history.undo.is_empty() {
                true => &mut history.redo,
                false => &mut history.undo,
            };
            if list.is_empty() {
                return Err(io(&path)(ErrorKind::FileTooLarge.into()));
            }
            let comma = usize::from(list.len() > 1);
            size -= bytes(&list.remove(0))?.len() + comma;
        }
        let envelope = Envelope {
            version: history.format_version(),
            ..Envelope::new(FormatKind::EditHistory, &*history)
        };
        replace_atomic(&path, &bytes(&envelope)?)
    }
}

fn bytes<T: serde::Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|e| parse_err(&e))
}
