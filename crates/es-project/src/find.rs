use crate::error::{Error, Result};
use crate::import::{Keep, import};
use crate::sources::sources_of;
use es_model::RecordingCapture;
use es_store::media::FOLDER_SUFFIX;
use es_store::recording;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub dir: PathBuf,
    pub made_it: bool,
}

pub fn project_for(recordings_dir: &Path, video: &Path) -> Result<Found> {
    let file = video.canonicalize().map_err(|source| Error::File {
        path: video.to_path_buf(),
        source,
    })?;
    let recorded = file.ancestors().skip(1).find(|dir| is_finished(dir));
    if let Some(dir) = recorded {
        return Ok(found(dir.to_path_buf()));
    }
    let projects = newest_first(recordings_dir);
    let exporter = projects
        .iter()
        .find(|dir| es_store::exports::made(dir, &file));
    if let Some(dir) = exporter {
        return Ok(Found {
            made_it: true,
            ..found(dir.clone())
        });
    }
    if let Some(dir) = imported(projects, &file) {
        return Ok(found(dir));
    }
    import(recordings_dir, video, Keep::Link, &mut |_, _| {
        ControlFlow::Continue(())
    })
    .map(found)
}

fn found(dir: PathBuf) -> Found {
    Found {
        dir,
        made_it: false,
    }
}

fn is_finished(dir: &Path) -> bool {
    capture(dir).is_some()
}

fn capture(dir: &Path) -> Option<RecordingCapture> {
    if dir.extension().is_none_or(|e| e != FOLDER_SUFFIX) {
        return None;
    }
    let file = recording::read::<RecordingCapture>(dir).ok()??;
    Some(file.value)
}

fn newest_first(recordings_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(recordings_dir) else {
        return Vec::new();
    };
    let mut projects: Vec<_> = entries
        .flatten()
        .filter_map(|entry| Some((capture(&entry.path())?.created_at, entry.path())))
        .collect();
    projects.sort_by(|a, b| b.cmp(a));
    projects.into_iter().map(|(_, dir)| dir).collect()
}

fn imported(projects: Vec<PathBuf>, file: &Path) -> Option<PathBuf> {
    projects.into_iter().find(|dir| {
        let first = sources_of(dir).ok().and_then(|s| s.into_iter().next());
        first.is_some_and(|s| dir.join(s.path).canonicalize().is_ok_and(|p| p == file))
    })
}
