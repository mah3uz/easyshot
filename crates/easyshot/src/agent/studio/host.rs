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
    #[cfg(feature = "gui")]
    pub recognize: Box<Recognizer>,
}

impl Host {
    pub fn user() -> Host {
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(feature = "gui")]
        let cancel = stop.clone();
        Host {
            config: es_store::Paths::from_xdg().ok().map(|p| p.config_file()),
            #[cfg(feature = "gui")]
            recognize: Box::new(move |image, options| {
                let mut options = options.clone();
                options.cancel = Some(cancel.clone());
                es_ocr::recognize(image, &options)
            }),
            stop,
        }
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
