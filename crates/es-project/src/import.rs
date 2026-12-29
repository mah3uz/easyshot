use crate::error::{Error, Result};
use crate::first;
use crate::save::ProjectFile;
use es_media::Info;
use es_model::studio::{Clip, EditDocument, SoundTrack, SourceKind, SourceSpan, Ticks};
use es_model::{RecordingCapture, RecordingProject};
use es_store::edit::{HeldBy, LOCK};
use es_store::media::FOLDER_SUFFIX;
use es_store::recording::IMPORT;
use es_store::{imports, recording, sources};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Link,
    Copy,
}

pub(crate) struct Video {
    pub path: PathBuf,
    pub info: Info,
}

impl Video {
    pub(crate) fn check(path: &Path) -> Result<Video> {
        if path.is_dir() {
            return Err(Error::Folder(path.to_path_buf()));
        }
        let info = es_media::probe(path).map_err(|e| match e {
            es_media::Error::NoVideo => Error::SoundOnly(path.to_path_buf()),
            source => Error::Movie {
                path: path.to_path_buf(),
                source,
            },
        })?;
        let format = info.container.as_str();
        if format == "gif" {
            return Err(Error::Gif(path.to_path_buf()));
        }
        // ffprobe reads a picture, and plain text, as a video of one or more frames.
        if format == "image2" || format == "tty" || format.ends_with("_pipe") {
            return Err(Error::NotAVideo(path.to_path_buf()));
        }
        Ok(Video {
            path: absolute(path)?,
            info,
        })
    }

    pub(crate) fn link(&self, project: Option<&Path>) -> Result<PathBuf> {
        link(&self.path, project)
    }
}

pub(crate) fn link(path: &Path, project: Option<&Path>) -> Result<PathBuf> {
    let file = canonical(path)?;
    if let Some(project) = project
        && let Ok(inside) = file.strip_prefix(canonical(project)?)
    {
        return Ok(inside.to_path_buf());
    }
    let in_project = |dir: &Path| dir.extension().is_some_and(|e| e == FOLDER_SUFFIX);
    if file.ancestors().skip(1).any(in_project) {
        return Err(Error::InProject(path.to_path_buf()));
    }
    Ok(path.to_path_buf())
}

pub(crate) fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).map_err(|source| Error::File {
        path: path.to_path_buf(),
        source,
    })
}

fn canonical(path: &Path) -> Result<PathBuf> {
    path.canonicalize().map_err(|source| Error::File {
        path: path.to_path_buf(),
        source,
    })
}

pub fn import(
    recordings_dir: &Path,
    video: &Path,
    keep: Keep,
    progress: &mut dyn FnMut(u64, u64) -> ControlFlow<()>,
) -> Result<PathBuf> {
    let video = Video::check(video)?;
    let link = match keep {
        Keep::Link => Some(video.link(None)?),
        Keep::Copy => None,
    };
    let name = video.path.file_stem().unwrap_or_default();
    let name = name.to_string_lossy();
    let dir = sources::create_project(recordings_dir, &name).map_err(Error::Store)?;
    let mut file = ProjectFile::new(&dir, None);
    // Held to the end: a starting daemon removes an unfinished import that nobody holds.
    if let Err(error) = file.lock(HeldBy::Window) {
        if !matches!(error, Error::Locked(_)) {
            let _ = std::fs::remove_file(dir.join(LOCK));
        }
        let _ = std::fs::remove_dir(&dir);
        return Err(error);
    }
    let mut copied = None;
    let filled = fill(&mut file, &name, &video, link, &mut copied, progress);
    if filled.is_err() {
        if let Some(copy) = &copied {
            sources::remove_copy(&dir, copy);
        }
        match imports::discard(file.held()?) {
            Ok(true) => {}
            Ok(false) => tracing::warn!(dir = %dir.display(), "a failed import is kept"),
            Err(error) => tracing::warn!(%error, "a failed import is not removed"),
        }
    }
    filled.map(|()| dir)
}

fn fill(
    file: &mut ProjectFile,
    name: &str,
    video: &Video,
    link: Option<PathBuf>,
    copied: &mut Option<PathBuf>,
    progress: &mut dyn FnMut(u64, u64) -> ControlFlow<()>,
) -> Result<()> {
    let dir = file.dir().to_path_buf();
    let path = match link {
        Some(link) => link,
        None => copied
            .insert(sources::copy_in(&dir, &video.path, progress)?)
            .clone(),
    };
    let info = &video.info;
    let mut doc = EditDocument {
        fps: info.fps,
        ..EditDocument::default()
    };
    let source = first::source(
        doc.next_id.mint(),
        SourceKind::Imported,
        path,
        info,
        info.fps,
    );
    let whole = SourceSpan {
        source: source.id,
        start: Ticks::ZERO,
        end: source.duration,
    };
    doc.clips.push(Clip::new(doc.next_id.mint(), whole));
    let tracks = (0..).zip(&info.audio);
    doc.audio.tracks = tracks
        .map(|(i, _)| SoundTrack::new(source.id, i, None))
        .collect();
    let (width, height) = (source.width, source.height);
    doc.sources.push(source);

    file.save(&doc)?;
    let now = OffsetDateTime::now_utc();
    let project = RecordingProject {
        display_name: name.to_owned(),
        saved_at: now,
        file_name: String::new(),
        ..RecordingProject::default()
    };
    recording::write(&dir, &project).map_err(Error::Store)?;
    let capture = RecordingCapture {
        created_at: now,
        duration_secs: info.duration.to_seconds(),
        pixel_width: width,
        pixel_height: height,
        // Empty: the movie of a recording is its own, and a linked original never is.
        video_file: String::new(),
        fps: info.fps.as_f64().round() as u32,
        codec: String::new(),
        container: String::new(),
        recorder: IMPORT.into(),
        ..RecordingCapture::default()
    };
    // Last: a folder without it is one that never finished.
    recording::write(&dir, &capture).map_err(Error::Store)
}
