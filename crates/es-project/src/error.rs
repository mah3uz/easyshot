use es_model::studio::CheckError;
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
    #[error(transparent)]
    Store(es_store::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn first(errors: &[CheckError]) -> String {
    errors.first().map(ToString::to_string).unwrap_or_default()
}

pub(crate) fn reading(file: &'static str) -> impl Fn(es_store::Error) -> Error {
    use es_store::Error as Store;
    move |e| match e {
        Store::NewerVersion { version } => Error::Newer { file, version },
        Store::Parse { .. } | Store::WrongFormat { .. } | Store::Model(_) => Error::Damaged {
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
