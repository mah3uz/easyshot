use super::{Failure, failed, live, project_failure};
use crate::agent::ACCESS_OFF;
use crate::strings::fl;
use es_desktop::dbus::Endpoint;
use es_project::Project;
use es_protocol::agent::ErrorCode;
use signal_hook::consts::{SIGINT, SIGTERM};
use std::path::{Path, PathBuf};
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
    pub bus: Option<Endpoint>,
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
            bus: None,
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

    /// Settings that cannot be read leave access off, which is the default.
    pub fn allow(&self) -> Result<(), Failure> {
        match self.settings().agent.enabled {
            true => Ok(()),
            false => Err(Failure {
                code: ErrorCode::AccessOff,
                message: ACCESS_OFF.to_owned(),
                hint: Some(fl!("agent-hint-access-off")),
            }),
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

pub(super) fn open(host: &Host, dir: &Path) -> Result<Project, Failure> {
    project(host, dir).map_err(project_failure)
}

pub(super) fn project(host: &Host, dir: &Path) -> es_project::Result<Project> {
    let mut project = saved(host, dir)?;
    if let Some(live) = live::read(host, dir) {
        project.editor = live.editor;
    }
    Ok(project)
}

pub(super) fn saved(host: &Host, dir: &Path) -> es_project::Result<Project> {
    match &host.paths {
        Some(paths) => es_project::open_with_default_look(dir, paths),
        None => es_project::open(dir),
    }
}
