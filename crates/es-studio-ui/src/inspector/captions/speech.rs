use es_model::studio::SourceId;
use es_project::{Heard, Options, Worker};
use es_store::Paths;
use es_whisper::engine::processor_is_supported;
use es_whisper::models::{self, Model, State};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub model: Model,
    /// None lets the model tell.
    pub language: Option<String>,
}

/// What makes captions from sound. Tests give the window one that needs no model and no network.
pub trait Speech: Send + Sync {
    fn can_listen(&self) -> bool;

    fn state(&self, model: Model) -> State;

    fn is_whole(&self, model: Model) -> bool;

    fn forget(&self, model: Model);

    fn download(
        &self,
        model: Model,
        cancel: &models::Cancel,
        tell: &mut dyn FnMut(u64, u64),
    ) -> Result<(), models::Error>;

    fn hear(
        &self,
        project: &Path,
        source: SourceId,
        asked: &Asked,
        cancel: &es_project::Cancel,
        tell: &mut dyn FnMut(u8),
    ) -> es_project::Result<Heard>;
}

pub(super) struct OnThisComputer(pub Paths);

impl Speech for OnThisComputer {
    fn can_listen(&self) -> bool {
        processor_is_supported()
    }

    fn state(&self, model: Model) -> State {
        models::state(&self.0, model).unwrap_or(State::Absent)
    }

    fn is_whole(&self, model: Model) -> bool {
        models::check(&self.0, model).unwrap_or(false)
    }

    fn forget(&self, model: Model) {
        if let Err(error) = models::delete(&self.0, model) {
            tracing::warn!(%error, "the speech model was not removed");
        }
    }

    fn download(
        &self,
        model: Model,
        cancel: &models::Cancel,
        tell: &mut dyn FnMut(u64, u64),
    ) -> Result<(), models::Error> {
        models::download(&self.0, model, cancel, tell)
    }

    fn hear(
        &self,
        project: &Path,
        source: SourceId,
        asked: &Asked,
        cancel: &es_project::Cancel,
        tell: &mut dyn FnMut(u8),
    ) -> es_project::Result<Heard> {
        let options = Options {
            model: models::path(&self.0, asked.model),
            language: asked.language.clone(),
            worker: Worker::this_app()?,
        };
        es_project::hear(project, source, &options, cancel, tell)
    }
}
