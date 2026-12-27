mod cache;
mod chain;
mod decoder;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod drop_test;
mod encoders;
mod index;
mod peaks;
mod probe;
mod thumbs;

pub use cache::LaneError;
pub use decoder::{Decoder, Frame, Pending, Playback};
pub use encoders::{Encoder, working_encoders, working_encoders_of};
pub use index::FrameIndex;
pub use peaks::{Peak, Peaks};
pub use probe::{AudioTrack, ColorRange, Info, probe};
pub use thumbs::{Thumb, Thumbs};

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{0} is not a file")]
    NotFound(PathBuf),
    #[error("{0} could not be run: {1}")]
    Tool(&'static str, String),
    #[error("the file has no video")]
    NoVideo,
    #[error("the file is damaged or not a video: {0}")]
    Damaged(String),
    #[error("decoding failed: {0}")]
    Decode(String),
    #[error("replaced by a newer request")]
    Superseded,
}

pub type Result<T> = std::result::Result<T, Error>;
