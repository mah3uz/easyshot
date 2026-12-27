use crate::strings::fl;
use std::path::Path;

pub fn no_daemon() -> String {
    fl!("agent-hint-no-daemon")
}

pub fn project_locked() -> String {
    fl!("agent-hint-project-locked")
}

pub fn file_missing(path: &Path) -> String {
    fl!("agent-hint-file-missing", path = path.display().to_string())
}

pub fn not_an_image(path: &Path) -> String {
    fl!("agent-hint-not-an-image", path = path.display().to_string())
}

pub fn no_gpu() -> String {
    fl!("agent-hint-no-gpu")
}

#[cfg(not(feature = "gui"))]
pub fn redact_unavailable() -> String {
    fl!("agent-hint-redact-unavailable")
}
