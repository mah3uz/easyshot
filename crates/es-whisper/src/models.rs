mod fetch;

use es_store::Paths;
use es_store::models::{self as files, Finish, Part};
use fetch::{Piece, Rules};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(100);
const WAITING_PIECES: usize = 16;

macro_rules! address {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/",
            "5359861c739e955e79d9a303bcbc70fb988958b1/",
            $file
        )
    };
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Model {
    Fast,
    #[default]
    Standard,
    Best,
}

#[derive(Debug, Clone, Copy)]
struct Source {
    file: &'static str,
    size: u64,
    sha256: &'static str,
    url: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Absent,
    Partial {
        bytes: u64,
    },
    /// By its size alone; [`check`] reads the file.
    Ready,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the download can't get through: {0}")]
    Offline(String),
    #[error("the server did not give the speech model: {0}")]
    Server(String),
    #[error("the speech model needs {needed} bytes and the disk has {free}")]
    NoSpace { needed: u64, free: u64 },
    #[error("what the server sent is not the speech model")]
    WrongHash,
    #[error("the download was cancelled")]
    Cancelled,
    #[error("the speech model is already downloading")]
    AlreadyDownloading,
    #[error(transparent)]
    Disk(#[from] es_store::Error),
}

#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

impl Model {
    pub const ALL: [Model; 3] = [Model::Fast, Model::Standard, Model::Best];
    pub const PREFERRED: [Model; 3] = [Model::Standard, Model::Best, Model::Fast];

    pub fn size(self) -> u64 {
        self.source().size
    }

    pub fn address(self) -> &'static str {
        self.source().url
    }

    fn source(self) -> Source {
        match self {
            Model::Fast => Source {
                file: "ggml-base-q5_1.bin",
                size: 59_707_625,
                sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
                url: address!("ggml-base-q5_1.bin"),
            },
            Model::Standard => Source {
                file: "ggml-small-q5_1.bin",
                size: 190_085_487,
                sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
                url: address!("ggml-small-q5_1.bin"),
            },
            Model::Best => Source {
                file: "ggml-large-v3-turbo-q5_0.bin",
                size: 574_041_195,
                sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
                url: address!("ggml-large-v3-turbo-q5_0.bin"),
            },
        }
    }
}

pub fn path(paths: &Paths, model: Model) -> PathBuf {
    files::file(paths, model.source().file)
}

pub fn state(paths: &Paths, model: Model) -> Result<State, Error> {
    state_of(paths, &model.source())
}

pub fn check(paths: &Paths, model: Model) -> Result<bool, Error> {
    let source = model.source();
    Ok(files::matches(paths, source.file, source.sha256)?)
}

pub fn delete(paths: &Paths, model: Model) -> Result<(), Error> {
    delete_of(paths, &model.source())
}

pub fn download(
    paths: &Paths,
    model: Model,
    cancel: &Cancel,
    on_progress: impl FnMut(u64, u64),
) -> Result<(), Error> {
    download_of(paths, model.source(), Rules::REAL, cancel, on_progress)
}

fn state_of(paths: &Paths, source: &Source) -> Result<State, Error> {
    if files::size(paths, source.file)? == Some(source.size) {
        return Ok(State::Ready);
    }
    Ok(match files::part_size(paths, source.file)? {
        None | Some(0) => State::Absent,
        Some(bytes) => State::Partial { bytes },
    })
}

fn delete_of(paths: &Paths, source: &Source) -> Result<(), Error> {
    if files::remove(paths, source.file)? {
        Ok(())
    } else {
        Err(Error::AlreadyDownloading)
    }
}

fn download_of(
    paths: &Paths,
    source: Source,
    rules: Rules,
    cancel: &Cancel,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), Error> {
    let mut part = Part::open(paths, source.file)?.ok_or(Error::AlreadyDownloading)?;
    if state_of(paths, &source)? == State::Ready {
        return Ok(part.discard()?);
    }
    if part.size() > source.size {
        part.restart()?;
    }
    let (needed, free) = (source.size - part.size(), part.free_space()?);
    if free < needed {
        return Err(Error::NoSpace { needed, free });
    }
    on_progress(part.size(), source.size);
    if part.size() < source.size {
        part = receive(part, source, rules, cancel, on_progress)?;
    }
    match part.finish(source.sha256, || !cancel.is_cancelled())? {
        Finish::Ready => Ok(()),
        Finish::WrongHash => Err(Error::WrongHash),
        Finish::Stopped => Err(Error::Cancelled),
    }
}

fn receive(
    mut part: Part,
    source: Source,
    rules: Rules,
    cancel: &Cancel,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<Part, Error> {
    let have = part.size();
    let (send, pieces) = mpsc::sync_channel(WAITING_PIECES);
    // Finding and reaching a server can't be interrupted, so a cancelled download leaves the thread to end by itself.
    std::thread::spawn(move || {
        if let Err(e) = fetch::fetch(&source, rules, have, &send) {
            let _ = send.send(Err(e));
        }
    });
    loop {
        let piece = pieces.recv_timeout(POLL);
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        match piece {
            Ok(Ok(Piece::FromStart)) => part.restart()?,
            Ok(Ok(Piece::Bytes(bytes))) => {
                if bytes.len() as u64 > source.size - part.size() {
                    part.discard()?;
                    return Err(Error::WrongHash);
                }
                write(&mut part, &bytes, source.size)?;
                on_progress(part.size(), source.size);
            }
            Ok(Err(e)) => return Err(e),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) if part.size() == source.size => return Ok(part),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Error::Offline("the connection ended early".into()));
            }
        }
    }
}

fn write(part: &mut Part, bytes: &[u8], size: u64) -> Result<(), Error> {
    part.append(bytes).map_err(|e| match &e {
        es_store::Error::Io { source, .. } if source.kind() == ErrorKind::StorageFull => {
            Error::NoSpace {
                needed: size - part.size(),
                free: part.free_space().unwrap_or(0),
            }
        }
        _ => e.into(),
    })
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
