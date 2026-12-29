use super::speech::{Asked, Speech};
use async_channel::Sender;
use es_model::studio::SourceId;
use es_project::Heard;
use es_whisper::client::Error as WorkerError;
use es_whisper::engine::EngineError;
use es_whisper::models::{self, State};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Now {
    Downloading { bytes: u64, of: u64 },
    Listening(f64),
}

impl Now {
    pub(super) fn done(self) -> f64 {
        match self {
            Now::Downloading { bytes, of } => bytes as f64 / of.max(1) as f64,
            Now::Listening(done) => done,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Stop {
    is_pressed: Arc<AtomicBool>,
    download: models::Cancel,
    hearing: es_project::Cancel,
}

impl Stop {
    pub fn press(&self) {
        self.is_pressed.store(true, Ordering::Relaxed);
        self.download.cancel();
        self.hearing.cancel();
    }

    pub fn is_pressed(&self) -> bool {
        self.is_pressed.load(Ordering::Relaxed)
    }
}

pub(super) struct Order {
    pub speech: Arc<dyn Speech>,
    pub project: PathBuf,
    pub sources: Vec<SourceId>,
    pub asked: Asked,
}

#[derive(Debug)]
pub(super) enum Trouble {
    Stopped,
    Download(models::Error),
    Project(es_project::Error),
    Thread(io::Error),
    NoWords,
}

impl From<es_project::Error> for Trouble {
    fn from(error: es_project::Error) -> Self {
        match error {
            es_project::Error::Cancelled => Trouble::Stopped,
            error => Trouble::Project(error),
        }
    }
}

pub(super) fn run(order: &Order, tell: &Sender<Now>, stop: &Stop) -> Result<Vec<Heard>, Trouble> {
    let Order {
        speech,
        project,
        sources,
        asked,
    } = order;
    let model = asked.model;
    let mut told = None;
    let mut telling = |now: Now| {
        let percent = (now.done() * 100.) as u64;
        if told != Some(percent) {
            told = Some(percent);
            let _ = tell.try_send(now);
        }
    };
    if speech.state(model) != State::Ready {
        let mut got = |bytes, of| telling(Now::Downloading { bytes, of });
        match speech.download(model, &stop.download, &mut got) {
            Ok(()) => {}
            Err(models::Error::Cancelled) => {
                speech.forget(model);
                return Err(Trouble::Stopped);
            }
            Err(error) => return Err(Trouble::Download(error)),
        }
    }
    let of = sources.len() as f64;
    let mut heard = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        let mut got =
            |percent| telling(Now::Listening((i as f64 + f64::from(percent) / 100.) / of));
        got(0);
        let result = speech.hear(project, *source, asked, &stop.hearing, &mut got);
        if let Err(es_project::Error::Transcription(WorkerError::Engine(EngineError::Model(_)))) =
            &result
            && !speech.is_whole(model)
        {
            speech.forget(model);
        }
        heard.push(result?);
    }
    Ok(heard)
}
