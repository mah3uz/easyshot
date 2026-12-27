use super::ReadOnly;
use crate::strings::fl;
use es_model::studio::EditDocument;
use es_model::{ClickRecord, KeyRecord, PointerLevel};
use es_project::{Error, HeldBy, Project, ProjectFile, Result, Warning};
use es_store::edit::{self, EDIT};
use es_store::streams::StreamReader;
use es_store::{Paths, studio_presets};
use es_studio::ops::Editor;
use gpui::SharedString;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

pub(super) struct Contents {
    pub editor: Editor,
    pub facts: Facts,
}

pub(super) struct Facts {
    pub pointer: PointerLevel,
    pub cursor_in_video: bool,
    pub has_keys: bool,
    pub clicks: Arc<[ClickRecord]>,
    pub warnings: Vec<Warning>,
}

impl Default for Facts {
    fn default() -> Self {
        Facts {
            pointer: PointerLevel::None,
            cursor_in_video: false,
            has_keys: false,
            clicks: Arc::default(),
            warnings: Vec::new(),
        }
    }
}

pub(super) enum Loaded {
    Editable(Contents, ProjectFile),
    ReadOnly(ReadOnly, Option<EditDocument>, Facts),
}

pub(super) fn load(dir: &Path, paths: &Paths) -> Result<Loaded> {
    let look = studio_presets::default_look(paths).0;
    let (contents, mut file) = match es_project::open_with_look(dir, &look) {
        Ok(project) => split(project),
        Err(Error::Newer { file, version }) => {
            let document = newer_document(dir).filter(|_| file == EDIT);
            let why = ReadOnly::Newer { file, version };
            return Ok(Loaded::ReadOnly(why, document, Facts::default()));
        }
        Err(error) => return Err(error),
    };
    match file.lock(HeldBy::Window) {
        Ok(()) => {}
        Err(Error::Locked(holder)) => {
            let document = contents.editor.document().clone();
            let why = ReadOnly::Held(holder);
            return Ok(Loaded::ReadOnly(why, Some(document), contents.facts));
        }
        Err(error) => return Err(error),
    }
    let contents = settle(contents, &mut file)?;
    Ok(Loaded::Editable(contents, file))
}

pub(super) fn load_again(file: &mut ProjectFile) -> Result<Contents> {
    let (contents, _) = split(es_project::open(file.dir())?);
    settle(contents, file)
}

/// Opening reads without the lock, so another writer may have saved since.
fn settle(mut contents: Contents, file: &mut ProjectFile) -> Result<Contents> {
    while let Some(on_disk) = file.reread()?
        && on_disk != *contents.editor.document()
    {
        (contents, _) = split(es_project::open(file.dir())?);
    }
    Ok(contents)
}

fn split(project: Project) -> (Contents, ProjectFile) {
    let facts = Facts {
        pointer: project.pointer,
        cursor_in_video: project.cursor_in_video,
        has_keys: has_keys(project.file.dir()),
        clicks: clicks(project.file.dir()),
        warnings: project.warnings,
    };
    let editor = project.editor;
    (Contents { editor, facts }, project.file)
}

fn has_keys(dir: &Path) -> bool {
    let reader = StreamReader::<KeyRecord>::open(dir).ok().flatten();
    reader.is_some_and(|mut keys| keys.any(|key| key.is_ok()))
}

fn clicks(dir: &Path) -> Arc<[ClickRecord]> {
    let reader = StreamReader::open(dir).ok().flatten();
    let clicks = reader
        .into_iter()
        .flatten()
        .collect::<std::result::Result<_, _>>();
    clicks.unwrap_or_default()
}

/// es-store gives an empty document for a newer file that it cannot read as one of ours.
fn newer_document(dir: &Path) -> Option<EditDocument> {
    let document = edit::read(dir).ok()??.document;
    let is_ours = !document.sources.is_empty() && document.check().is_ok();
    is_ours.then_some(document)
}

fn io_kind(error: &Error) -> Option<ErrorKind> {
    let mut cause: Option<&dyn std::error::Error> = Some(error);
    while let Some(error) = cause {
        if let Some(io) = error.downcast_ref::<std::io::Error>() {
            return Some(io.kind());
        }
        cause = error.source();
    }
    None
}

pub(super) fn explain(error: &Error) -> SharedString {
    match error {
        Error::Newer { .. } => fl!("studio-newer"),
        Error::MovieMissing(path) => {
            fl!("studio-movie-missing", path = path.display().to_string())
        }
        Error::Unfinished(_) => fl!("studio-unfinished"),
        Error::NotARecording(path) => {
            fl!("studio-not-a-recording", path = path.display().to_string())
        }
        Error::Damaged { file, .. } => fl!("studio-damaged", file = file.to_string()),
        error => match io_kind(error) {
            Some(ErrorKind::PermissionDenied) => fl!("studio-no-access"),
            Some(ErrorKind::StorageFull) => fl!("studio-disk-full"),
            _ => fl!("studio-other-problem", reason = error.to_string()),
        },
    }
    .into()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::fs;

    #[test]
    fn a_save_between_the_read_and_the_lock_is_not_missed() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let formats = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/formats");
        for (name, fixture) in [
            ("capture.json", "capture/v1.json"),
            ("edit.json", "edit/v1.json"),
        ] {
            fs::copy(formats.join(fixture), dir.join(name)).unwrap();
        }
        let document = edit::read(dir).unwrap().unwrap().document;
        fs::write(dir.join(&document.sources[0].path), "").unwrap();

        let (contents, mut file) = split(es_project::open(dir).unwrap());
        let mut agent = es_project::open(dir).unwrap();
        agent.file.lock(HeldBy::Agent).unwrap();
        let saved = EditDocument {
            rev: document.rev + 1,
            markers: Vec::new(),
            ..document.clone()
        };
        assert_ne!(saved.markers, document.markers);
        agent.file.save(&saved).unwrap();
        drop(agent);

        file.lock(HeldBy::Window).unwrap();
        let contents = settle(contents, &mut file).unwrap();
        assert_eq!(contents.editor.document(), &saved);
        let next = EditDocument {
            rev: saved.rev + 1,
            ..saved
        };
        file.save(&next).unwrap();
    }
}
