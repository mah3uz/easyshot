use crate::error::{Error, Result};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

pub const DEBOUNCE: Duration = Duration::from_millis(150);
const DIR_DEBOUNCE: Duration = Duration::from_millis(500);

pub struct FileWatcher {
    _watcher: RecommendedWatcher,
}

impl FileWatcher {
    /// Watches the parent directory because atomic writes replace the file's inode.
    /// `on_change` runs on a helper thread, once per burst of events.
    pub fn new(path: &Path, on_change: impl Fn() + Send + 'static) -> Result<Self> {
        let name = path
            .file_name()
            .ok_or_else(|| Error::Watch("path has no file name".into()))?
            .to_owned();
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let watcher = watch(
            &[dir],
            move |ev| ev.paths.iter().any(|p| p.file_name() == Some(&name)),
            DEBOUNCE,
            on_change,
        )?;
        Ok(Self { _watcher: watcher })
    }
}

pub struct DirWatcher {
    _watcher: RecommendedWatcher,
}

impl DirWatcher {
    /// Watches the files directly in each of `dirs` that exists. `on_change` runs on a helper
    /// thread, once per burst of events.
    pub fn new(dirs: &[PathBuf], on_change: impl Fn() + Send + 'static) -> Result<Self> {
        let present: Vec<PathBuf> = dirs.iter().filter(|d| d.is_dir()).cloned().collect();
        let watcher = watch(&present, |_| true, DIR_DEBOUNCE, on_change)?;
        Ok(Self { _watcher: watcher })
    }
}

fn watch(
    dirs: &[PathBuf],
    wanted: impl Fn(&notify::Event) -> bool + Send + 'static,
    debounce: Duration,
    on_change: impl Fn() + Send + 'static,
) -> Result<RecommendedWatcher> {
    let (tx, rx) = mpsc::channel::<()>();
    let mut watcher = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        if let Ok(ev) = ev
            && !ev.kind.is_access()
            && wanted(&ev)
        {
            let _ = tx.send(());
        }
    })
    .map_err(|e| Error::Watch(e.to_string()))?;
    for dir in dirs {
        watcher
            .watch(dir, RecursiveMode::NonRecursive)
            .map_err(|e| Error::Watch(e.to_string()))?;
    }
    std::thread::Builder::new()
        .name("file-watch".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                loop {
                    match rx.recv_timeout(debounce) {
                        Ok(()) => {}
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                on_change();
            }
        })
        .map_err(|e| Error::Watch(e.to_string()))?;
    Ok(watcher)
}
