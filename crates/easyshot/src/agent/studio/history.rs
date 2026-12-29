use super::apply::{history_unsaved, locked, usable};
use super::host::{self, Host};
use super::live::{self, Locked};
use super::{Failure, Output, failed, invalid, project_failure};
use es_model::BackgroundStyle;
use es_model::studio::{EditDocument, HistoryStep};
use es_protocol::agent::StudioAsk;
use es_studio::ops::{Answer, ApplyError, Editor};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub(super) enum Way {
    Undo,
    Redo,
}

impl Way {
    fn verb(self) -> &'static str {
        match self {
            Way::Undo => "undo",
            Way::Redo => "redo",
        }
    }
}

pub(super) fn step(
    host: &Host,
    dir: &Path,
    way: Way,
    steps: u32,
    base_rev: Option<u64>,
) -> Result<Output, Failure> {
    let (mut editor, mut file) = match locked(host, dir, || {})? {
        Locked::Here(editor, file) => (*editor, file),
        Locked::InWindow(refusal) => {
            let ask = match way {
                Way::Undo => StudioAsk::Undo { steps, base_rev },
                Way::Redo => StudioAsk::Redo { steps, base_rev },
            };
            return live::change(host, dir, ask, refusal);
        }
    };
    is_current(&editor, base_rev)?;
    let mut there = 0;
    if let Some(kept) = es_project::history(dir).map_err(project_failure)? {
        let count = match way {
            Way::Undo => kept.undo.len(),
            Way::Redo => kept.redo.len(),
        };
        if editor.keep(kept) {
            there = count;
        } else if count > 0 {
            return Err(changed_since(way));
        }
    }
    let fields = go(dir, &mut editor, way, steps, there)?;
    file.save(editor.document()).map_err(project_failure)?;

    let mut done = Output::ok(fields);
    let (undo_left, redo_left) = match file.save_history(&editor) {
        Ok(kept) => (kept.undo.len(), kept.redo.len()),
        Err(e) => {
            history_unsaved(&mut done, &e);
            (0, 0)
        }
    };
    done.value["undo_left"] = json!(undo_left);
    done.value["redo_left"] = json!(redo_left);
    Ok(done)
}

pub(super) fn is_current(editor: &Editor, base_rev: Option<u64>) -> Result<(), Failure> {
    let current = editor.document().rev;
    match base_rev.filter(|given| *given != current) {
        Some(given) => Err(invalid(ApplyError::Stale { given, current }.to_string())),
        None => Ok(()),
    }
}

pub(super) fn changed_since(way: Way) -> Failure {
    let verb = way.verb();
    invalid(format!(
        "nothing to {verb}: the video was changed since by something else"
    ))
}

pub(super) fn go(
    dir: &Path,
    editor: &mut Editor,
    way: Way,
    steps: u32,
    there: usize,
) -> Result<Value, Failure> {
    let verb = way.verb();
    if there == 0 {
        return Err(invalid(format!("nothing to {verb}")));
    }
    if steps as usize > there {
        return Err(invalid(format!(
            "--steps: the number of steps to {verb} is {there}, not {steps}"
        )));
    }
    let before = editor.document().clone();
    let labels: Vec<Option<String>> = (0..steps)
        .map_while(|_| match way {
            Way::Undo => editor.undo(),
            Way::Redo => editor.redo(),
        })
        .map(|info| info.label)
        .collect();
    check_paths(dir, &before, editor.document())
        .map_err(|why| invalid(format!("cannot {verb}: {why}")))?;
    let answer = Answer::between(&before, editor.document()).map_err(|e| failed(e.to_string()))?;
    let mut fields = serde_json::to_value(&answer).map_err(|e| failed(e.to_string()))?;
    let done_key = match way {
        Way::Undo => "undone",
        Way::Redo => "redone",
    };
    fields[done_key] = json!(labels);
    Ok(fields)
}

pub(super) fn list(host: &Host, dir: &Path) -> Result<Output, Failure> {
    let project = host::saved(host, dir).map_err(project_failure)?;
    if let Some(live) = live::read(host, dir) {
        return Ok(Output::ok(json!({
            "rev": live.editor.document().rev, "undo": live.undo, "redo": live.redo
        })));
    }
    let kept = es_project::history(dir).map_err(project_failure)?;
    let kept = kept.filter(|k| k.current == *project.editor.document());
    let (undo, redo) = kept.map(|k| (k.undo, k.redo)).unwrap_or_default();
    Ok(Output::ok(json!({
        "rev": project.editor.document().rev,
        "undo": listed(&undo)?,
        "redo": listed(&redo)?,
    })))
}

fn listed(steps: &[HistoryStep]) -> Result<Vec<Value>, Failure> {
    let entry = |step: &HistoryStep| {
        let mut entry = serde_json::to_value(step).map_err(|e| failed(e.to_string()))?;
        if let Some(entry) = entry.as_object_mut() {
            entry.remove("document");
        }
        Ok(entry)
    };
    steps.iter().rev().map(entry).collect()
}

/// A step comes from a file in the folder, so the paths it brings are checked like an op's.
fn check_paths(dir: &Path, before: &EditDocument, after: &EditDocument) -> Result<(), String> {
    let held: HashSet<&PathBuf> = paths(before).into_iter().map(|(_, p)| p).collect();
    for (field, path) in paths(after) {
        if !held.contains(path) {
            usable(dir, path).map_err(|why| format!("{field}: {path:?} {why}"))?;
        }
    }
    Ok(())
}

fn paths(doc: &EditDocument) -> Vec<(&'static str, &PathBuf)> {
    let mut paths = Vec::new();
    for source in &doc.sources {
        paths.push(("sources.path", &source.path));
        paths.extend(
            source
                .camera_path
                .iter()
                .map(|p| ("sources.camera_path", p)),
        );
    }
    if let BackgroundStyle::Wallpaper { path } = &doc.style.background {
        paths.push(("style.background.path", path));
    }
    let watermark = doc.style.watermark.iter();
    paths.extend(watermark.map(|w| ("style.watermark.image", &w.image)));
    paths.extend(
        doc.audio
            .music
            .iter()
            .map(|m| ("audio.music.path", &m.path)),
    );
    paths.extend(
        doc.audio
            .files
            .iter()
            .map(|f| ("audio.files.path", &f.path)),
    );
    paths.extend(doc.images.iter().map(|i| ("images.path", &i.path)));
    paths
}
