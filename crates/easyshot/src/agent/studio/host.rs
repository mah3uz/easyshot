use super::{Failure, failed};
use es_protocol::agent::ErrorCode;
use signal_hook::consts::{SIGINT, SIGTERM};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "gui")]
pub(super) type Recognizer =
    dyn Fn(&image::RgbaImage, &es_ocr::OcrOptions) -> Result<es_ocr::Recognized, es_ocr::Error>;

pub(super) struct Host {
    pub config: Option<PathBuf>,
    pub stop: Arc<AtomicBool>,
    pub paths: Option<es_store::Paths>,
    pub worker: Option<es_project::Worker>,
    #[cfg(feature = "gui")]
    pub recognize: Box<Recognizer>,
}

impl Host {
    pub fn user() -> Host {
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(feature = "gui")]
        let cancel = stop.clone();
        let paths = es_store::Paths::from_xdg().ok();
        Host {
            config: paths.as_ref().map(|p| p.config_file()),
            paths,
            worker: None,
            #[cfg(feature = "gui")]
            recognize: Box::new(move |image, options| {
                let mut options = options.clone();
                options.cancel = Some(cancel.clone());
                es_ocr::recognize(image, &options)
            }),
            stop,
        }
    }

    /// Settings that cannot be read hide secrets, which is the default.
    pub fn settings(&self) -> es_model::Config {
        let file = self
            .config
            .as_deref()
            .and_then(|path| es_store::ConfigFile::load(path).ok());
        file.map(|c| c.config().clone()).unwrap_or_default()
    }

    pub fn stop_on_signals(&self) -> Result<(), Failure> {
        for signal in [SIGINT, SIGTERM] {
            signal_hook::flag::register(signal, self.stop.clone())
                .map_err(|e| failed(e.to_string()))?;
        }
        Ok(())
    }

    pub fn check(&self) -> Result<(), Failure> {
        match self.stop.load(Ordering::Relaxed) {
            true => Err(cancelled()),
            false => Ok(()),
        }
    }
}

pub(super) fn cancelled() -> Failure {
    Failure {
        code: ErrorCode::Cancelled,
        message: "cancelled".to_owned(),
        hint: None,
    }
}
