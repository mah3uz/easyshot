use es_desktop::dbus::Endpoint;
use es_record::project::{CommandRunner, SystemRunner};
use futures::future::BoxFuture;
use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use es_store::library::capture_files;

pub type FileResult = Result<(), String>;

/// What the gallery asks of the desktop, behind a trait so tests never reach a real file manager or Trash.
pub trait GalleryFiles: Send + Sync {
    fn show_in_folder(&self, file: PathBuf) -> BoxFuture<'static, FileResult>;
    fn trash(&self, file: &Path) -> FileResult;

    fn show_all_in_folder(&self, files: Vec<PathBuf>) -> BoxFuture<'static, FileResult> {
        match files.into_iter().next() {
            Some(file) => self.show_in_folder(file),
            None => Box::pin(async { Ok(()) }),
        }
    }

    /// `on_change` runs on a helper thread until the answer is dropped.
    fn watch(&self, _dirs: &[PathBuf], _on_change: Box<dyn Fn() + Send>) -> Option<Box<dyn Any>> {
        None
    }

    /// Puts files moved to the Trash back where they were.
    fn restore(&self, _files: &[PathBuf]) -> FileResult {
        Err("restoring from the Trash is not supported".into())
    }

    /// `None` when the video cannot be read.
    fn video_secs(&self, _file: &Path) -> Option<f64> {
        None
    }

    /// A PNG of the video's first frame, at most `size` pixels each way; `None` when it cannot be made.
    fn video_frame(&self, _file: &Path, _size: u32) -> Option<Vec<u8>> {
        None
    }
}

/// Runs ffmpeg through `runner` for one frame; `None` when ffmpeg is missing or fails.
pub fn first_frame(runner: &dyn CommandRunner, file: &Path, size: u32) -> Option<Vec<u8>> {
    let args: Vec<String> = [
        "-v",
        "error",
        "-i",
        &file.to_string_lossy(),
        "-frames:v",
        "1",
        "-vf",
        &format!("scale={size}:{size}:force_original_aspect_ratio=decrease"),
        "-f",
        "image2pipe",
        "-c:v",
        "png",
        "-",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let out = runner.run("ffmpeg", &args).ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

pub struct DesktopFiles {
    endpoint: Endpoint,
    runner: Arc<dyn CommandRunner>,
}

impl DesktopFiles {
    pub fn new(endpoint: Endpoint) -> Self {
        Self {
            endpoint,
            runner: Arc::new(SystemRunner),
        }
    }
}

impl GalleryFiles for DesktopFiles {
    fn show_in_folder(&self, file: PathBuf) -> BoxFuture<'static, FileResult> {
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            es_desktop::show_in_file_manager(&endpoint, &file)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn show_all_in_folder(&self, files: Vec<PathBuf>) -> BoxFuture<'static, FileResult> {
        let endpoint = self.endpoint.clone();
        Box::pin(async move {
            es_desktop::show_all_in_file_manager(&endpoint, &files)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn watch(&self, dirs: &[PathBuf], on_change: Box<dyn Fn() + Send>) -> Option<Box<dyn Any>> {
        match es_store::DirWatcher::new(dirs, on_change) {
            Ok(watcher) => Some(Box::new(watcher)),
            Err(error) => {
                tracing::warn!(%error, "the library folders are not watched");
                None
            }
        }
    }

    fn trash(&self, file: &Path) -> FileResult {
        es_desktop::move_to_trash(file).map_err(|e| e.to_string())
    }

    fn restore(&self, files: &[PathBuf]) -> FileResult {
        es_desktop::restore_from_trash(files).map_err(|e| e.to_string())
    }

    fn video_secs(&self, file: &Path) -> Option<f64> {
        let probe = es_record::recovery::probe_video(self.runner.as_ref(), file)?;
        Some(probe.duration_secs)
    }

    fn video_frame(&self, file: &Path, size: u32) -> Option<Vec<u8>> {
        first_frame(self.runner.as_ref(), file, size)
    }
}
