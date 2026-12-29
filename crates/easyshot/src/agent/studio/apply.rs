use super::host::Host;
use super::live::Locked;
use super::{Failure, Output, failed, host, invalid, live, open, project_failure};
use es_model::BackgroundStyle;
use es_model::studio::PresetContent;
use es_project::{Error, HeldBy};
use es_protocol::agent::StudioAsk;
use es_studio::ops::{Answer, Batch, Op, PresetApply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(super) fn apply(
    host: &Host,
    dir: &Path,
    batch: &Batch,
    dry_run: bool,
    mut before_lock: impl FnMut(),
) -> Result<Output, Failure> {
    let project = match dry_run {
        true => open(host, dir)?,
        false => host::saved(host, dir).map_err(project_failure)?,
    };
    let checked = checked(dir, batch)?;
    if dry_run {
        let answer = project
            .editor
            .dry_run(&checked)
            .map_err(|e| invalid(e.to_string()))?;
        return Ok(Output::ok(answered(&answer, true)?));
    }
    let (mut editor, mut file) = match locked(host, dir, &mut before_lock)? {
        Locked::Here(editor, file) => (*editor, file),
        Locked::InWindow(refusal) => {
            let batch = serde_json::to_string(batch).map_err(|e| failed(e.to_string()))?;
            return live::change(host, dir, StudioAsk::Apply(batch), refusal);
        }
    };
    if let Ok(Some(kept)) = es_project::history(dir) {
        editor.keep(kept);
    }
    let answer = editor.apply(&checked).map_err(|e| invalid(e.to_string()))?;
    file.save(editor.document()).map_err(project_failure)?;
    let mut done = Output::ok(answered(&answer, false)?);
    if let Err(e) = file.save_history(&editor) {
        history_unsaved(&mut done, &e);
    }
    Ok(done)
}

/// The document as it is once the lock is held, so nothing saved before that is overwritten.
pub(super) fn locked(
    host: &Host,
    dir: &Path,
    mut before_lock: impl FnMut(),
) -> Result<Locked, Failure> {
    for _ in 0..3 {
        let mut held = host::saved(host, dir).map_err(project_failure)?;
        before_lock();
        match held.file.lock(HeldBy::Agent) {
            Ok(()) => {}
            Err(e @ Error::Locked(Some(holder))) if holder.by == HeldBy::Window => {
                return Ok(Locked::InWindow(project_failure(e)));
            }
            Err(e) => return Err(project_failure(e)),
        }
        let fresh = host::saved(host, dir).map_err(project_failure)?;
        if fresh.editor.document() == held.editor.document() {
            return Ok(Locked::Here(Box::new(fresh.editor), held.file));
        }
    }
    Err(failed("the project keeps changing; try again"))
}

pub(super) fn history_unsaved(done: &mut Output, error: &es_project::Error) {
    let warning = format!("the edit is saved, but its undo history is not: {error}");
    if let Some(warnings) = done.value["warnings"].as_array_mut() {
        warnings.push(json!(warning));
    }
}

pub(super) fn answered(answer: &Answer, dry_run: bool) -> Result<Value, Failure> {
    let mut fields = serde_json::to_value(answer).map_err(|e| failed(e.to_string()))?;
    fields["dry_run"] = json!(dry_run);
    Ok(fields)
}

pub(super) fn checked(dir: &Path, batch: &Batch) -> Result<Batch, Failure> {
    check_ops(dir, batch)?;
    with_sizes(dir, batch)
}

fn check_ops(dir: &Path, batch: &Batch) -> Result<(), Failure> {
    for (i, op) in batch.ops.iter().enumerate() {
        let files: Vec<(&str, &PathBuf)> = match op {
            Op::SourceAdd(_) => {
                return Err(invalid(format!(
                    "ops[{i}].op: source_add is not available; \
                     adding a video is a command of its own, which does not exist yet"
                )));
            }
            Op::WatermarkSet(set) => {
                let image = set.image.as_ref().and_then(Option::as_ref);
                image.map(|p| ("image", p)).into_iter().collect()
            }
            Op::SoundAdd(add) => vec![("path", &add.path)],
            Op::SoundReplace(replace) => vec![("path", &replace.path)],
            Op::ImageAdd(add) => vec![("path", &add.path)],
            Op::ImageReplace(replace) => vec![("path", &replace.path)],
            Op::StyleSet(set) => match &set.background {
                Some(BackgroundStyle::Wallpaper { path }) => {
                    vec![("background.wallpaper.path", path)]
                }
                _ => Vec::new(),
            },
            Op::PresetApply(PresetApply {
                preset: PresetContent::Look(look),
            }) => {
                let wallpaper = match &look.style.background {
                    BackgroundStyle::Wallpaper { path } => {
                        Some(("preset.look.style.background.path", path))
                    }
                    _ => None,
                };
                let watermark = look.style.watermark.as_ref();
                let watermark = watermark.map(|w| ("preset.look.style.watermark.image", &w.image));
                wallpaper.into_iter().chain(watermark).collect()
            }
            _ => continue,
        };
        for (field, path) in files {
            usable(dir, path)
                .map_err(|why| invalid(format!("ops[{i}].{field}: {path:?} {why}")))?;
        }
    }
    Ok(())
}

fn with_sizes(dir: &Path, batch: &Batch) -> Result<Batch, Failure> {
    let mut batch = batch.clone();
    for (i, op) in batch.ops.iter_mut().enumerate() {
        let (path, width, height) = match op {
            Op::ImageAdd(add) => (&add.path, &mut add.width, &mut add.height),
            Op::ImageReplace(replace) => (&replace.path, &mut replace.width, &mut replace.height),
            _ => continue,
        };
        if (*width, *height) == (None, None) {
            let found = es_project::check_image(dir, &dir.join(path));
            let found = found.map_err(|why| invalid(format!("ops[{i}].path: {why}")))?;
            (*width, *height) = (Some(found.width), Some(found.height));
        }
    }
    Ok(batch)
}

pub(super) fn usable(dir: &Path, path: &Path) -> Result<(), &'static str> {
    if path.is_relative() {
        let real = dir.join(path).canonicalize();
        let real = real.map_err(|_| "is not a file in the project folder")?;
        let dir = dir.canonicalize().map_err(|_| "cannot be looked up")?;
        if !real.starts_with(dir) {
            return Err("leads out of the project folder");
        }
    }
    if dir.join(path).is_file() {
        Ok(())
    } else {
        Err("is not an existing file")
    }
}
