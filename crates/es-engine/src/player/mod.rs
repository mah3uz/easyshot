mod clock;
mod composer;
mod engine;
mod reels;
mod shared;
mod sound;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests;
mod timeline;

pub(crate) use composer::layers;
pub use composer::{Composer, Upright};
pub use timeline::{Recorded, Records};

use engine::Engine;
use es_compose::PictureProblem;
use es_model::studio::{EditDocument, SourceId};
use shared::{Shared, Transport};
use sound::MakeSink;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Speakers,
    Silent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seek {
    Drag,
    Exact,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub frame: i64,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub exact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub playing: bool,
    pub frame: i64,
    pub length: i64,
    pub busy: bool,
    pub error: Option<PlayerError>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlayerError {
    #[error("the source {source_id} cannot be shown: {error}")]
    Source {
        source_id: SourceId,
        error: es_media::Error,
    },
    #[error("the picture {} is left out: {why}", path.display())]
    Picture { path: PathBuf, why: PictureProblem },
    #[error("the sound cannot be played: {0}")]
    Sound(String),
    #[error("the frame cannot be drawn: {0}")]
    Drawing(String),
    #[error("a thread could not be started: {0}")]
    Thread(String),
}

pub struct Player {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    pub fn new(
        folder: impl Into<PathBuf>,
        output: Output,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Player {
        Player::start(folder.into(), sound::sink(output), Box::new(notify))
    }

    fn start(folder: PathBuf, sink: MakeSink, notify: Box<dyn Fn() + Send + Sync>) -> Player {
        let shared = Arc::new(Shared::new(notify));
        let engine = shared.clone();
        let started = std::thread::Builder::new()
            .name("es-play".to_owned())
            .spawn(move || {
                Engine::new(engine.clone(), folder, sink).run();
                engine.join();
            });
        if let Err(error) = &started {
            shared.show(
                State {
                    error: Some(PlayerError::Thread(error.to_string())),
                    ..State::default()
                },
                None,
            );
        }
        Player {
            shared,
            thread: started.ok(),
        }
    }

    pub fn set_document(&self, doc: Arc<EditDocument>, records: Arc<Records>) {
        self.shared.mail(|inbox| inbox.edit = Some((doc, records)));
    }

    pub fn set_sound(&self, wav: Option<PathBuf>) {
        self.shared.mail(|inbox| inbox.sound = Some(wav));
    }

    pub fn set_short_side(&self, pixels: u32) {
        self.shared.mail(|inbox| inbox.short_side = Some(pixels));
    }

    pub fn set_rate(&self, rate: u32) {
        self.shared.mail(|inbox| inbox.rate = Some(rate));
    }

    pub fn play(&self) {
        self.shared.mail(|inbox| inbox.transport(Transport::Play));
    }

    pub fn pause(&self) {
        self.shared.mail(|inbox| inbox.transport(Transport::Pause));
    }

    pub fn seek(&self, frame: i64, seek: Seek) {
        self.shared
            .mail(|inbox| inbox.transport(Transport::Seek(frame, seek)));
    }

    pub fn latest(&self) -> Option<Arc<Shown>> {
        self.shared.view().latest.clone()
    }

    pub fn state(&self) -> State {
        self.shared.view().state.clone()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.quit();
        // The GPU and decoder libraries crash at exit when a thread still uses them.
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != std::thread::current().id()
        {
            let _ = thread.join();
        }
    }
}
