use super::host::Host;
use super::{Failure, Output, open as open_project, project_failure, reply};
use crate::strings::fl;
use es_model::studio::{EditDocument, Ticks};
use es_project::{Project, Warning};
use es_store::edit::{self, EDIT};
use es_studio::TimeMap;
use serde_json::json;
use std::path::Path;

pub(super) fn length(doc: &EditDocument) -> Ticks {
    doc.fps.frame_start(TimeMap::new(doc).frames())
}

pub(super) fn tell_unheard(doc: &EditDocument, done: &mut Output) {
    if doc.audio.pieces.is_empty() {
        return;
    }
    let line = fl!("studio-pieces-not-heard");
    if let Some(text) = &mut done.text {
        text.push('\n');
        text.push_str(&line);
    }
    done.value["not_heard"] = json!(line);
}

pub(super) fn warnings(project: &Project) -> Vec<String> {
    let text = |w: &Warning| match w {
        Warning::MissingFile { source, path } => {
            format!("{source}: the file {} is missing", path.display())
        }
        Warning::PointerData(why) => format!("the pointer data cannot be read: {why}"),
        Warning::PresetFile(path) => {
            format!("the preset's file {} is missing", path.display())
        }
        Warning::DefaultLook => {
            "the look for new videos cannot be used, so this video starts with the built-in one"
                .to_owned()
        }
    };
    project.warnings.iter().map(text).collect()
}

pub(super) fn open(host: &Host, dir: &Path) -> Result<Output, Failure> {
    let project = open_project(host, dir)?;
    let doc = project.editor.document();
    let tracks: Vec<_> = doc
        .audio
        .tracks
        .iter()
        .map(|t| {
            json!({
                "source": t.source, "audio_index": t.audio_index, "role": t.role,
                "volume": t.volume, "mute": t.mute
            })
        })
        .collect();
    let size = doc.sources.first().map(|s| (s.width, s.height));
    Ok(Output::ok(json!({
        "project": dir,
        "rev": doc.rev,
        "edited": dir.join(EDIT).is_file(),
        "length": length(doc).to_seconds(),
        "fps": doc.fps.as_f64(),
        "width": size.map(|s| s.0),
        "height": size.map(|s| s.1),
        "sound_tracks": tracks,
        "pointer": project.pointer,
        "cursor_in_video": project.cursor_in_video,
        "warnings": warnings(&project),
    })))
}

pub(super) fn check(host: &Host, dir: &Path) -> Result<Output, Failure> {
    let error = match super::project(host, dir) {
        Ok(project) => {
            return Ok(Output::ok(json!({
                "valid": true, "errors": [], "warnings": warnings(&project)
            })));
        }
        Err(e) => e,
    };
    // Opening stops at the first problem; checking the document again lists them all.
    let errors = edit::read(dir)
        .ok()
        .flatten()
        .filter(|file| file.newer.is_none())
        .and_then(|file| file.document.check().err());
    match (error, errors) {
        (e @ es_project::Error::Damaged { file: EDIT, .. }, Some(errors)) => {
            let errors: Vec<_> = errors.iter().map(ToString::to_string).collect();
            let failure = project_failure(e);
            Ok(Output {
                value: reply(
                    false,
                    json!({
                        "valid": false, "errors": errors, "warnings": [],
                        "error": {"code": failure.code, "message": failure.message}
                    }),
                ),
                text: None,
                code: i32::from(failure.code.exit_code()),
            })
        }
        (e, _) => Err(project_failure(e)),
    }
}
