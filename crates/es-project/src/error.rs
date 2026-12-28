use es_model::studio::{CheckError, ImageId, MIN_CLIP, SoundFileId, SourceId, Ticks};
use es_render::picture::PictureProblem;
use es_store::edit::Holder;
use std::io::ErrorKind;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} is not a recording folder")]
    NotARecording(PathBuf),
    #[error("the recording in {0} never finished")]
    Unfinished(PathBuf),
    #[error("the movie is missing; looked for {0}")]
    MovieMissing(PathBuf),
    #[error("the movie {path} cannot be read: {source}")]
    Movie {
        path: PathBuf,
        source: es_media::Error,
    },
    #[error("{0} is a folder, not a file")]
    Folder(PathBuf),
    #[error("{0} is not a video")]
    NotAVideo(PathBuf),
    #[error("{0} has no picture")]
    SoundOnly(PathBuf),
    #[error("{0} has no sound in it")]
    Silent(PathBuf),
    #[error("{0} is too short; the shortest sound is {MIN_CLIP}")]
    ShortSound(PathBuf),
    #[error("{0} is a GIF, which cannot be edited")]
    Gif(PathBuf),
    #[error("{path} cannot be used: {why}")]
    Image { path: PathBuf, why: PictureProblem },
    #[error("{0} belongs to another project; copy it instead of linking it")]
    InProject(PathBuf),
    #[error("{path} cannot be read: {source}")]
    File {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("it was cancelled")]
    Cancelled,
    #[error("there is no source {0}")]
    NoSuchSource(SourceId),
    #[error("there is no sound file {0}")]
    NoSuchSoundFile(SoundFileId),
    #[error("there is no image {0}")]
    NoSuchImage(ImageId),
    #[error("the new file is {found} long and the project uses {needed} of it")]
    Shorter { needed: Ticks, found: Ticks },
    #[error("the new file is {width} by {height}, another shape")]
    OtherShape { width: u32, height: u32 },
    #[error("the new file has {found} sound tracks and the project uses {needed}")]
    FewerSoundTracks { needed: u32, found: usize },
    #[error("{0} is outside the video")]
    OutsideVideo(Ticks),
    #[error(transparent)]
    Edit(es_studio::ops::ApplyError),
    #[error("the project is open for editing elsewhere")]
    Locked(Option<Holder>),
    #[error("the project is not locked for editing")]
    NotLocked,
    #[error("{file} was written by a newer easyshot (version {version})")]
    Newer { file: &'static str, version: u32 },
    #[error("{file} is damaged: {problem}")]
    Damaged { file: &'static str, problem: String },
    #[error("edit.json changed on disk: it has rev {on_disk:?}, not {expected:?}")]
    Conflict {
        expected: Option<u64>,
        on_disk: Option<u64>,
    },
    #[error("the document changed but its rev, {0}, is not above the saved one")]
    RevNotRaised(u64),
    #[error("the document is not valid: {}", first(.0))]
    Invalid(Vec<CheckError>),
    #[error("the speech model {0} is not there")]
    ModelMissing(PathBuf),
    #[error("{0} has no sound")]
    NoSound(SourceId),
    #[error("{0} is not installed")]
    ToolMissing(&'static str),
    #[error("the sound of {path} cannot be read: {problem}")]
    Sound { path: PathBuf, problem: String },
    #[error("a source of this project is being transcribed already")]
    AlreadyTranscribing,
    #[error("{0} changed while it was transcribed")]
    SourceChanged(SourceId),
    #[error("easyshot was updated while it runs; start it again")]
    AppReplaced,
    #[error(transparent)]
    Transcription(es_whisper::client::Error),
    #[error(transparent)]
    Store(es_store::Error),
}

impl From<es_store::Error> for Error {
    fn from(e: es_store::Error) -> Self {
        match e {
            es_store::Error::Cancelled => Error::Cancelled,
            e => Error::Store(e),
        }
    }
}

impl From<es_whisper::client::Error> for Error {
    fn from(e: es_whisper::client::Error) -> Self {
        match e {
            es_whisper::client::Error::Cancelled => Error::Cancelled,
            e => Error::Transcription(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn first(errors: &[CheckError]) -> String {
    errors.first().map(ToString::to_string).unwrap_or_default()
}

pub(crate) fn reading(file: &'static str) -> impl Fn(es_store::Error) -> Error {
    use es_store::Error as Store;
    move |e| match e {
        Store::NewerVersion { version } => Error::Newer { file, version },
        Store::Parse { .. }
        | Store::WrongFormat { .. }
        | Store::Model(_)
        | Store::Transcript(_) => Error::Damaged {
            file,
            problem: e.to_string(),
        },
        Store::Io { ref source, .. } if source.kind() == ErrorKind::InvalidData => Error::Damaged {
            file,
            problem: e.to_string(),
        },
        e => Error::Store(e),
    }
}
