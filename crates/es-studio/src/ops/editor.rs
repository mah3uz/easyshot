use super::answer::{Answer, OpAnswer, length, warnings};
use super::edit::{Edit, OpError, Result, fail};
use super::{Batch, Op};
use crate::correct::Correction;
use crate::follow::follow;
use es_model::studio::{CheckError, EditDocument, EditHistory, HistoryStep, IdCounter, Problem};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Arc;
use time::OffsetDateTime;

pub const MAX_UNDO: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApplyError {
    #[error("base_rev: the document is now at {current}, not {given}; read it again")]
    Stale { given: u64, current: u64 },
    #[error("base_rev: give the rev that the step to replace was answered with")]
    NoBaseRev,
    #[error("client_id: the last step is not one of {client_id:?} that can be replaced")]
    NotYourStep { client_id: Option<String> },
    #[error(transparent)]
    Op(#[from] OpError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepInfo {
    pub label: Option<String>,
    pub client_id: Option<String>,
}

#[derive(Debug, Clone)]
struct Step {
    doc: Arc<EditDocument>,
    info: StepInfo,
    time: Option<OffsetDateTime>,
    /// The words are not in the document, so whoever goes over this step has to change them too.
    words: Option<Arc<Correction>>,
}

#[derive(Debug, Clone)]
pub struct Editor {
    doc: EditDocument,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    last_was_apply: bool,
}

impl Editor {
    pub fn new(doc: EditDocument) -> std::result::Result<Editor, Vec<CheckError>> {
        doc.check()?;
        if doc.rev > IdCounter::MAX {
            let problem = Problem::NumberOutOfRange {
                value: doc.rev as f64,
                min: 0.0,
                max: IdCounter::MAX as f64,
            };
            let path = "rev".into();
            return Err(vec![CheckError { path, problem }]);
        }
        Ok(Editor {
            doc,
            undo: VecDeque::new(),
            redo: Vec::new(),
            last_was_apply: false,
        })
    }

    pub fn document(&self) -> &EditDocument {
        &self.doc
    }

    pub fn apply(&mut self, batch: &Batch) -> std::result::Result<Answer, ApplyError> {
        self.is_current(batch)?;
        let (doc, answer) = run(&self.doc, batch)?;
        let step = Step {
            doc: Arc::new(std::mem::replace(&mut self.doc, doc)),
            info: StepInfo {
                label: batch.label.clone(),
                client_id: batch.client_id.clone(),
            },
            time: None,
            words: None,
        };
        self.push(step);
        self.last_was_apply = true;
        Ok(answer)
    }

    fn push(&mut self, step: Step) {
        self.undo.push_back(step);
        if self.undo.len() > MAX_UNDO {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    pub fn corrected(&mut self, label: String, words: Correction) {
        let step = Step {
            doc: Arc::new(self.doc.clone()),
            info: StepInfo {
                label: Some(label),
                client_id: None,
            },
            time: None,
            words: Some(Arc::new(words)),
        };
        self.push(step);
        self.doc.rev += 1;
        self.last_was_apply = false;
    }

    pub fn undo_words(&self) -> Option<&Arc<Correction>> {
        self.undo.back()?.words.as_ref()
    }

    pub fn redo_words(&self) -> Option<&Arc<Correction>> {
        self.redo.last()?.words.as_ref()
    }

    /// For steps made anew from `history`, which does not have the corrections.
    pub fn keep_words_of(&mut self, other: &Editor) {
        let undo = self.undo.iter_mut().rev().zip(other.undo.iter().rev());
        let redo = self.redo.iter_mut().rev().zip(other.redo.iter().rev());
        for (step, other) in undo.chain(redo) {
            step.words.clone_from(&other.words);
        }
    }

    pub fn dry_run(&self, batch: &Batch) -> std::result::Result<Answer, ApplyError> {
        self.is_current(batch)?;
        Ok(run(&self.doc, batch)?.1)
    }

    /// For a drag: one step however many moves it takes. `base_rev` is the rev of the last move.
    pub fn replace_last(&mut self, batch: &Batch) -> std::result::Result<Answer, ApplyError> {
        if batch.base_rev.is_none() {
            return Err(ApplyError::NoBaseRev);
        }
        self.is_current(batch)?;
        let client_id = &batch.client_id;
        let last = self.undo.back_mut().filter(|step| {
            self.last_was_apply && client_id.is_some() && step.info.client_id == *client_id
        });
        let Some(last) = last else {
            let client_id = client_id.clone();
            return Err(ApplyError::NotYourStep { client_id });
        };
        let start = EditDocument {
            rev: self.doc.rev,
            next_id: self.doc.next_id,
            ..(*last.doc).clone()
        };
        let (doc, answer) = run(&start, batch)?;
        self.doc = doc;
        if batch.label.is_some() {
            last.info.label.clone_from(&batch.label);
        }
        Ok(answer)
    }

    pub fn keep(&mut self, history: EditHistory) -> bool {
        if history.current != self.doc {
            return false;
        }
        let step = |kept: HistoryStep| Step {
            doc: Arc::new(kept.document),
            info: StepInfo {
                label: kept.label,
                client_id: kept.client_id,
            },
            time: Some(kept.time),
            words: None,
        };
        let steps = history.undo.iter().chain(&history.redo);
        let next_ids = steps.map(|step| step.document.next_id);
        self.doc.next_id = next_ids.fold(self.doc.next_id, IdCounter::max);
        self.undo = history.undo.into_iter().map(step).collect();
        self.redo = history.redo.into_iter().map(step).collect();
        self.last_was_apply = false;
        true
    }

    pub fn history(&self, now: OffsetDateTime) -> EditHistory {
        let kept = |step: &Step| HistoryStep {
            document: (*step.doc).clone(),
            label: step.info.label.clone(),
            client_id: step.info.client_id.clone(),
            time: step.time.unwrap_or(now),
        };
        EditHistory {
            current: self.doc.clone(),
            undo: self.undo.iter().map(kept).collect(),
            redo: self.redo.iter().map(kept).collect(),
        }
    }

    pub fn undo_step(&self) -> Option<&StepInfo> {
        self.undo_steps().next()
    }

    pub fn redo_step(&self) -> Option<&StepInfo> {
        self.redo_steps().next()
    }

    pub fn undo_steps(&self) -> impl Iterator<Item = &StepInfo> {
        self.undo.iter().rev().map(|step| &step.info)
    }

    pub fn redo_steps(&self) -> impl Iterator<Item = &StepInfo> {
        self.redo.iter().rev().map(|step| &step.info)
    }

    pub fn undo(&mut self) -> Option<StepInfo> {
        let step = self.undo.pop_back()?;
        let info = step.info.clone();
        let undone = self.go_to(step);
        self.redo.push(undone);
        Some(info)
    }

    pub fn redo(&mut self) -> Option<StepInfo> {
        let step = self.redo.pop()?;
        let info = step.info.clone();
        let redone = self.go_to(step);
        self.undo.push_back(redone);
        Some(info)
    }

    /// Puts the rev and the id counter past those of a document this one is to replace.
    pub fn replaces(&mut self, other: &EditDocument) {
        self.doc.rev = self.doc.rev.max(other.rev).saturating_add(1);
        self.doc.next_id = self.doc.next_id.max(other.next_id);
    }

    fn go_to(&mut self, step: Step) -> Step {
        // The newer counter stays, or an undo would let an id be given out twice.
        let doc = EditDocument {
            rev: self.doc.rev + 1,
            next_id: self.doc.next_id,
            ..Arc::unwrap_or_clone(step.doc)
        };
        self.last_was_apply = false;
        Step {
            doc: Arc::new(std::mem::replace(&mut self.doc, doc)),
            info: step.info,
            time: step.time,
            words: step.words,
        }
    }

    fn is_current(&self, batch: &Batch) -> std::result::Result<(), ApplyError> {
        let current = self.doc.rev;
        match batch.base_rev {
            Some(given) if given != current => Err(ApplyError::Stale { given, current }),
            _ => Ok(()),
        }
    }
}

fn run(start: &EditDocument, batch: &Batch) -> Result<(EditDocument, Answer)> {
    if batch.ops.is_empty() {
        return fail("ops", "the list is empty; give at least one op");
    }
    let mut edit = Edit::new(start.clone());
    let mut ops = Vec::with_capacity(batch.ops.len());
    for (i, op) in batch.ops.iter().enumerate() {
        let done = run_op(&mut edit, op).map_err(|e| e.inside(&format!("ops[{i}]")))?;
        ops.push(done);
    }
    let rev = start.rev + 1;
    let after = EditDocument { rev, ..edit.doc };
    let answer = Answer {
        rev,
        ops,
        length_before: length(start),
        length_after: length(&after),
        warnings: warnings(start, &after),
    };
    Ok((after, answer))
}

/// Checked after every op, so the error names the op, and no op starts from a broken document.
fn run_op(edit: &mut Edit, op: &Op) -> Result<OpAnswer> {
    let before = edit.doc.clone();
    edit.start_op();
    op.run(edit)?;
    if let Err(errors) = edit.doc.check() {
        return Err(as_op_error(&errors[0], edit, op));
    }
    follow(&before, &mut edit.doc);
    let mut answer = OpAnswer::between(&before, &edit.doc)?;
    answer.changed.extend(edit.moved.take());
    answer.times = std::mem::take(&mut edit.times);
    Ok(answer)
}

fn as_op_error(error: &CheckError, edit: &Edit, op: &Op) -> OpError {
    let place = error.path.strip_prefix(&edit.place);
    let path = match place.and_then(|rest| rest.strip_prefix('.')) {
        Some(rest) => [
            ("span", "range"),
            ("focus", "focus.pinned"),
            ("place", "place.free"),
            ("repeat.length", "repeat.for"),
            ("effect.amount", "effect.blur.amount"),
            ("effect.block", "effect.pixelate.block"),
            ("effect.dim", "effect.highlight.dim"),
        ]
        .iter()
        .find_map(|(from, to)| Some(format!("{to}{}", rest.strip_prefix(from)?)))
        .unwrap_or_else(|| rest.into()),
        None if place == Some("") => "rect".into(),
        None => error.path.clone(),
    };
    let message = match &error.problem {
        Problem::BadRect => {
            let given = serde_json::to_value(op).unwrap_or_default();
            let rule = "use [x, y, w, h] from 0 to 1, with x + w and y + h up to 1";
            format!("{} is empty or leaves the picture; {rule}", given["rect"])
        }
        Problem::NumberOutOfRange { value, min, max } => {
            format!("{value} is out of range; use a number from {min} to {max}")
        }
        Problem::TimeOutOfRange { value, min, max } => {
            format!("{value} is out of range; use a time from {min} to {max}")
        }
        problem => problem.to_string(),
    };
    OpError { path, message }
}
