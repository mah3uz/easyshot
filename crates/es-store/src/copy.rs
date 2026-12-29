use crate::error::{Result, io};
use crate::naming::{exists, unique_path};
use std::fs::{File, Permissions};
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The copy gets the permissions of any new file. Never overwrites a file, and a failed copy leaves nothing behind.
pub fn copy_new(source: &Path, dir: &Path, name: &str) -> Result<PathBuf> {
    let name = name.replace(['/', '\0'], "-");
    let name = match name.as_str() {
        "" | "." | ".." => "capture",
        name => name,
    };
    let mut from = File::open(source).map_err(io(source))?;
    let mut tmp = tempfile::Builder::new()
        .prefix(crate::atomic::TEMP_PREFIX)
        .permissions(Permissions::from_mode(0o666))
        .tempfile_in(dir)
        .map_err(io(dir))?;
    std::io::copy(&mut from, tmp.as_file_mut()).map_err(io(source))?;
    tmp.as_file().sync_all().map_err(io(dir))?;
    loop {
        let path = unique_path(name, dir, "-", exists);
        match tmp.persist_noclobber(&path) {
            Ok(_) => {
                File::open(dir)
                    .and_then(|d| d.sync_all())
                    .map_err(io(dir))?;
                return Ok(path);
            }
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => tmp = e.file,
            Err(e) => return Err(io(&path)(e.error)),
        }
    }
}
