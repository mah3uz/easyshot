use std::io::{self, ErrorKind};
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} is not installed")]
    NotInstalled(&'static str),
    #[error("{0} is missing")]
    Missing(PathBuf),
    #[error("{0} has no sound")]
    NoSound(PathBuf),
    #[error("{tool} failed: {why}")]
    Failed { tool: &'static str, why: String },
    #[error("there is no space left on the disk")]
    NoSpace,
    #[error("cancelled")]
    Cancelled,
    #[error("the sound could not be written: {0}")]
    Io(io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        match e.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Error::NoSpace,
            _ => Error::Io(e),
        }
    }
}
