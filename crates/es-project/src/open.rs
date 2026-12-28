use crate::error::{Error, Result, first, reading};
use crate::first;
use crate::music;
use crate::save::ProjectFile;
use es_model::studio::{EditDocument, Look, SourceId, VideoStyle};
use es_model::{BackgroundStyle, PointerLevel, RecordingCapture};
use es_store::edit::{self, EDIT};
use es_store::media::FOLDER_SUFFIX;
use es_store::recording::{self, CAPTURE};
use es_store::streams::migrate_input;
use es_store::{Paths, studio_presets};
use es_studio::ops::Editor;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Project {
    pub editor: Editor,
    pub file: ProjectFile,
    pub pointer: PointerLevel,
    pub cursor_in_video: bool,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Warning {
    MissingFile {
        source: SourceId,
        path: PathBuf,
    },
    PointerData(String),
    /// A picture the preset names is gone, so the look is used without it.
    PresetFile(PathBuf),
    /// The look for new videos, or a picture in it, is gone.
    DefaultLook,
}

pub fn open(dir: &Path) -> Result<Project> {
    open_with_look(dir, &Look::default())
}

/// Any part of the user's look for new videos that is gone leaves a new recording the built-in one.
pub fn open_with_default_look(dir: &Path, paths: &Paths) -> Result<Project> {
    let (look, unusable) = studio_presets::default_look(paths);
    let is_gone = unusable.is_some() || !without_missing(&look).1.is_empty();
    let look = if is_gone { Look::default() } else { look };
    let mut project = open_with_look(dir, &look)?;
    if is_gone && project.file.is_new() {
        project.warnings.push(Warning::DefaultLook);
    }
    Ok(project)
}

/// A recording with no edit yet starts with `look`; an edited one keeps its own.
pub fn open_with_look(dir: &Path, look: &Look) -> Result<Project> {
    if !dir.is_dir() {
        return Err(Error::NotARecording(dir.to_path_buf()));
    }
    let capture = recording::read::<RecordingCapture>(dir).map_err(reading(CAPTURE))?;
    let Some(capture) = capture else {
        let named = dir.extension().is_some_and(|e| e == FOLDER_SUFFIX);
        let error = if named {
            Error::Unfinished
        } else {
            Error::NotARecording
        };
        return Err(error(dir.to_path_buf()));
    };
    if let Some(version) = capture.newer_version() {
        let file = CAPTURE;
        return Err(Error::Newer { file, version });
    }
    let capture = capture.value;

    let (editor, rev, mut warnings) = match edit::read(dir).map_err(reading(EDIT))? {
        Some(file) => {
            if let Some(version) = file.newer {
                let file = EDIT;
                return Err(Error::Newer { file, version });
            }
            let warnings = missing_files(dir, &file.document)?;
            let rev = file.document.rev;
            let document = music::as_piece(dir, file.document);
            let editor = Editor::new(document).map_err(|e| Error::Damaged {
                file: EDIT,
                problem: first(&e),
            })?;
            (editor, Some(rev), warnings)
        }
        None => {
            let mut document = first::document(dir, &capture)?;
            let (look, warnings) = without_missing(look);
            look.apply(&mut document);
            let editor = Editor::new(document).map_err(Error::Invalid)?;
            (editor, None, warnings)
        }
    };
    let pointer = migrate_input(dir).map_or_else(
        |e| {
            warnings.push(Warning::PointerData(e.to_string()));
            PointerLevel::None
        },
        |done| done.pointer,
    );
    Ok(Project {
        editor,
        file: ProjectFile::new(dir, rev),
        pointer,
        cursor_in_video: capture.cursor_in_video,
        warnings,
    })
}

/// A preset belongs to no project, so a relative path in it leads nowhere.
fn without_missing(look: &Look) -> (Look, Vec<Warning>) {
    let mut look = look.clone();
    let mut warnings = Vec::new();
    let mut gone = |path: &Path| {
        let gone = !(path.is_absolute() && path.is_file());
        if gone {
            warnings.push(Warning::PresetFile(path.to_path_buf()));
        }
        gone
    };
    if let BackgroundStyle::Wallpaper { path } = &look.style.background
        && gone(path)
    {
        look.style.background = VideoStyle::default().background;
    }
    if look
        .style
        .watermark
        .as_ref()
        .is_some_and(|w| gone(&w.image))
    {
        look.style.watermark = None;
    }
    (look, warnings)
}

/// Without the first source, the recording's own movie, there is nothing to edit.
fn missing_files(dir: &Path, document: &EditDocument) -> Result<Vec<Warning>> {
    let gone = |path: &PathBuf| Some(dir.join(path)).filter(|p| !p.is_file());
    if let Some(movie) = document.sources.first().and_then(|s| gone(&s.path)) {
        return Err(Error::MovieMissing(movie));
    }
    let files = document.sources.iter().flat_map(|s| {
        let paths = std::iter::once(&s.path).chain(&s.camera_path);
        paths.map(|path| (s.id, path))
    });
    Ok(files
        .filter_map(|(source, path)| {
            let path = gone(path)?;
            Some(Warning::MissingFile { source, path })
        })
        .collect())
}
