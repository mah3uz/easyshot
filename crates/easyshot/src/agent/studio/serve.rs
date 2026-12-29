use super::apply::{answered, checked};
use super::history::{Way, changed_since, go, is_current};
use super::{Failure, invalid};
use es_model::FormatKind;
use es_protocol::agent::StudioAsk;
use es_studio::ops::{Batch, StepInfo};
use es_studio_ui::{AgentChange, AgentWork};
use serde_json::{Value, json};
use std::path::Path;

pub fn serve(
    dir: &Path,
    work: &mut AgentWork,
    ask: &StudioAsk,
) -> Result<(Value, Option<AgentChange>), Failure> {
    match ask {
        StudioAsk::Read => Ok((read(work), None)),
        StudioAsk::Apply(batch) => {
            let batch = Batch::from_json(batch).map_err(|e| invalid(e.to_string()))?;
            let batch = checked(dir, &batch)?;
            let answer = work.apply(&batch).map_err(|e| invalid(e.to_string()))?;
            Ok((answered(&answer, false)?, Some(AgentChange::Edit)))
        }
        StudioAsk::Undo { steps, base_rev } => step(dir, work, Way::Undo, *steps, *base_rev),
        StudioAsk::Redo { steps, base_rev } => step(dir, work, Way::Redo, *steps, *base_rev),
    }
}

fn read(work: &AgentWork) -> Value {
    let editor = &work.editor;
    let undo: Vec<&StepInfo> = editor.undo_steps().take(work.can_undo).collect();
    let redo: Vec<&StepInfo> = editor.redo_steps().take(work.can_redo).collect();
    json!({
        "version": FormatKind::Edit.version(), "document": editor.document(),
        "undo": undo, "redo": redo,
    })
}

fn step(
    dir: &Path,
    work: &mut AgentWork,
    way: Way,
    steps: u32,
    base_rev: Option<u64>,
) -> Result<(Value, Option<AgentChange>), Failure> {
    is_current(&work.editor, base_rev)?;
    let count = steps as usize;
    let (there, others) = match way {
        Way::Undo => (work.can_undo, work.editor.undo_step()),
        Way::Redo => (work.can_redo, work.editor.redo_step()),
    };
    if there == 0 && others.is_some() {
        return Err(changed_since(way));
    }
    let mut fields = go(dir, &mut work.editor, way, steps, there)?;
    let (undo_left, redo_left, change) = match way {
        Way::Undo => (
            there - count,
            work.can_redo + count,
            AgentChange::Undo(count),
        ),
        Way::Redo => (
            work.can_undo + count,
            there - count,
            AgentChange::Redo(count),
        ),
    };
    fields["undo_left"] = json!(undo_left);
    fields["redo_left"] = json!(redo_left);
    Ok((fields, Some(change)))
}
