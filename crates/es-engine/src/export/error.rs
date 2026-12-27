use crate::sound;
use es_compose::ComposeError;
use es_model::studio::{CheckError, Ticks};
use es_studio::RangeError;
use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the video cannot be exported: {}", .0.first().map(ToString::to_string).unwrap_or_default())]
    Document(Vec<CheckError>),
    #[error("the video has no clips")]
    Empty,
    #[error(transparent)]
    Range(#[from] RangeError),
    #[error("the folder {0} is not there")]
    NoFolder(PathBuf),
    #[error("{0} is there already")]
    Exists(PathBuf),
    #[error("ffmpeg has no working {0} encoder")]
    NoEncoder(&'static str),
    #[error("{path} cannot be shown at {at}: {why}")]
    Source {
        path: PathBuf,
        at: Ticks,
        why: es_media::Error,
    },
    #[error("the picture at {at} cannot be drawn: {why}")]
    Drawing { at: Ticks, why: ComposeError },
    #[error(transparent)]
    Tool(sound::Error),
    #[error("the file has {written} frames, not {planned}")]
    Frames { written: i64, planned: i64 },
    #[error("there is no space left on the disk")]
    NoSpace,
    #[error("cancelled")]
    Cancelled,
    #[error("the file could not be written: {0}")]
    Io(io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<sound::Error> for Error {
    fn from(e: sound::Error) -> Error {
        match e {
            sound::Error::Cancelled => Error::Cancelled,
            sound::Error::NoSpace => Error::NoSpace,
            sound::Error::Io(e) => Error::Io(e),
            other => Error::Tool(other),
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        sound::Error::from(e).into()
    }
}
