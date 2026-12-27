use super::{Failure, Output, failed, invalid, open, project_failure};
use es_model::BackgroundStyle;
use es_model::studio::PresetContent;
use es_project::HeldBy;
use es_studio::ops::{Answer, Batch, Op, PresetApply};
use serde_json::json;
use std::path::{Path, PathBuf};

pub(super) fn apply(
    dir: &Path,
    batch: &Batch,
    dry_run: bool,
    mut before_lock: impl FnMut(),
) -> Result<Output, Failure> {
    let project = open(dir)?;
    check_ops(dir, batch)?;
    if dry_run {
        let answer = project
            .editor
            .dry_run(batch)
            .map_err(|e| invalid(e.to_string()))?;
        return answered(&answer, true);
    }
    for _ in 0..3 {
        let mut held = open(dir)?;
        before_lock();
        held.file.lock(HeldBy::Agent).map_err(project_failure)?;
        // Anything saved before the lock was taken must be edited, not overwritten.
        let mut fresh = open(dir)?;
        if fresh.editor.document() != held.editor.document() {
            continue;
        }
        let answer = fresh
            .editor
            .apply(batch)
            .map_err(|e| invalid(e.to_string()))?;
        held.file
            .save(fresh.editor.document())
            .map_err(project_failure)?;
        return answered(&answer, false);
    }
    Err(failed("the project keeps changing; try again"))
}

fn answered(answer: &Answer, dry_run: bool) -> Result<Output, Failure> {
    let mut fields = serde_json::to_value(answer).map_err(|e| failed(e.to_string()))?;
    fields["dry_run"] = json!(dry_run);
    Ok(Output::ok(fields))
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
            Op::MusicSet(set) => {
                let path = set.path.as_ref().and_then(Option::as_ref);
                path.map(|p| ("path", p)).into_iter().collect()
            }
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

fn usable(dir: &Path, path: &Path) -> Result<(), &'static str> {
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
