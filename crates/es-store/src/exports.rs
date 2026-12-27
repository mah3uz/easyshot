use crate::atomic::{json_bytes, replace_atomic};
use crate::error::{Error, Result, io};
use crate::json::JsonFile;
use es_model::{Envelope, ExportedFile, Exports, FormatKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub const EXPORTS: &str = "exports.json";
const MOST: usize = 50;

fn as_it_is(file: &Path) -> Result<ExportedFile> {
    let path: PathBuf = file.canonicalize().map_err(io(file))?;
    let meta = path.metadata().map_err(io(&path))?;
    let modified_ns = meta.mtime() * 1_000_000_000 + meta.mtime_nsec();
    Ok(ExportedFile {
        bytes: meta.len(),
        modified_ns,
        path,
    })
}

fn read(project: &Path) -> Result<Option<JsonFile<Exports>>> {
    JsonFile::open_existing(&project.join(EXPORTS), FormatKind::Exports)
}

pub fn remember(project: &Path, file: &Path) -> Result<()> {
    let made = as_it_is(file)?;
    let mut exports = match read(project)? {
        Some(old) => {
            if let Some(version) = old.newer_version() {
                return Err(Error::NewerVersion { version });
            }
            old.value
        }
        None => Exports::default(),
    };
    exports.files.retain(|f| f.path != made.path);
    exports.files.push(made);
    let excess = exports.files.len().saturating_sub(MOST);
    exports.files.drain(..excess);
    let envelope = Envelope::new(FormatKind::Exports, &exports);
    replace_atomic(&project.join(EXPORTS), &json_bytes(&envelope)?)
}

pub fn made(project: &Path, file: &Path) -> bool {
    let Ok(Some(exports)) = read(project) else {
        return false;
    };
    as_it_is(file).is_ok_and(|now| exports.value.files.contains(&now))
}
