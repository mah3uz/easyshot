use super::host::Host;
use super::{Failure, failed, invalid, open};
use crate::hints;
use es_compose::{ComposeError, PictureProblem};
use es_model::studio::{EditDocument, Ticks};
use es_project::Project;
use es_protocol::agent::ErrorCode;
use es_studio::TimeMap;
use std::io::ErrorKind;
use std::ops::Range;
use std::path::Path;

pub(super) struct Film {
    pub project: Project,
    pub map: TimeMap,
    pub frames: Range<i64>,
}

impl Film {
    pub fn open(host: &Host, dir: &Path) -> Result<Film, Failure> {
        let project = open(host, dir)?;
        let doc = project.editor.document();
        let map = TimeMap::new(doc);
        let frames = match doc.range {
            Some(range) => map.range_of(range).map_err(|e| invalid(e.to_string()))?,
            None => 0..map.frames(),
        };
        if frames.is_empty() {
            return Err(invalid("the video has no clips"));
        }
        Ok(Film {
            project,
            map,
            frames,
        })
    }

    pub fn doc(&self) -> &EditDocument {
        self.project.editor.document()
    }

    pub fn length(&self) -> Ticks {
        self.doc()
            .fps
            .frame_start(self.frames.end - self.frames.start)
    }
}

pub(super) fn source_there(dir: &Path, doc: &EditDocument, film: &TimeMap) -> Result<(), Failure> {
    for clip in film.clips() {
        let Some(source) = doc.source(clip.span.source) else {
            continue;
        };
        let path = dir.join(&source.path);
        if !path.is_file() {
            return Err(source_missing(&path));
        }
    }
    Ok(())
}

pub(super) fn source_missing(path: &Path) -> Failure {
    Failure {
        code: ErrorCode::NotFound,
        message: format!("{}: the video's file is missing", path.display()),
        hint: Some(hints::file_missing(path)),
    }
}

pub(super) fn drawing_failure(message: String, why: &ComposeError) -> Failure {
    match why {
        ComposeError::NoGpu { .. }
        | ComposeError::NoAdapter(_)
        | ComposeError::NoDevice(_)
        | ComposeError::WrongColours => Failure {
            code: ErrorCode::Unsupported,
            message,
            hint: Some(hints::no_gpu()),
        },
        ComposeError::Picture {
            path,
            why: PictureProblem::File(ErrorKind::NotFound),
        } => Failure {
            code: ErrorCode::NotFound,
            message,
            hint: Some(hints::file_missing(path)),
        },
        _ => failed(message),
    }
}
