use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("i/o error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parse error at line {line}, column {col}: {message}")]
    Parse {
        line: usize,
        col: usize,
        message: String,
    },
    #[error("expected format {expected}, found {found}")]
    WrongFormat { expected: String, found: String },
    #[error("created by a newer easyshot (version {version}); opened read-only")]
    NewerVersion { version: u32 },
    #[error("the file does not parse and is kept as it is until it does")]
    Damaged,
    #[error("the built-in preset cannot be changed")]
    BuiltInPreset,
    #[error("only a look can be the default for new recordings")]
    NotALook,
    #[error("the copy was cancelled")]
    Cancelled,
    #[error("the file needs {needed} bytes and only {free} are free")]
    NoSpace { needed: u64, free: u64 },
    #[error("watch error: {0}")]
    Watch(String),
    #[error(transparent)]
    Model(#[from] es_model::Error),
    #[error(transparent)]
    Transcript(#[from] es_model::studio::BadTranscript),
    #[error(transparent)]
    Record(#[from] es_model::BadRecord),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}
