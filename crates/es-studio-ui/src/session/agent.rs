use super::{SaveState, StudioSession};
use es_model::studio::EditDocument;
use es_studio::ops::{Answer, ApplyError, Batch, Editor, StepInfo};
use gpui::Context;
use std::sync::Arc;

const AGENT: &str = "agent";

pub(crate) fn is_agents(step: &StepInfo) -> bool {
    step.client_id.as_deref() == Some(AGENT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentChange {
    Edit,
    Undo(usize),
    Redo(usize),
}

pub(super) struct AgentsLast {
    rev: u64,
    change: AgentChange,
}

/// A copy to change off the UI thread. It becomes the session's only while nobody else changed that.
pub struct AgentWork {
    pub editor: Editor,
    pub can_undo: usize,
    pub can_redo: usize,
    from: Arc<EditDocument>,
}

impl AgentWork {
    pub fn apply(&mut self, batch: &Batch) -> Result<Answer, ApplyError> {
        self.editor.apply(&Batch {
            client_id: Some(AGENT.to_owned()),
            ..batch.clone()
        })
    }
}

impl StudioSession {
    pub(crate) fn agent_work(&self) -> Option<AgentWork> {
        let editor = self.editing.as_ref()?.editor.clone();
        let is_last = self.is_agents_last();
        let own = |steps: &mut dyn Iterator<Item = &StepInfo>| {
            let own = steps.take_while(|step| is_last && is_agents(step));
            own.count()
        };
        let can_undo = own(&mut editor.undo_steps());
        let can_redo = own(&mut editor.redo_steps());
        Some(AgentWork {
            editor,
            can_undo,
            can_redo,
            from: self.document.clone()?,
        })
    }

    pub(crate) fn can_agent_change(&self) -> bool {
        let is_settled = self.save_state() != Some(&SaveState::Conflict);
        let editing = self.editing.as_ref();
        is_settled && editing.is_some_and(|editing| !editing.disk.reloading)
    }

    pub(crate) fn take_from_agent(
        &mut self,
        work: AgentWork,
        change: AgentChange,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_same = |now: &Arc<EditDocument>| Arc::ptr_eq(now, &work.from);
        if !self.document.as_ref().is_some_and(is_same) {
            return false;
        }
        let Ok(editing) = self.editable() else {
            return false;
        };
        editing.drag = None;
        editing.agents_last = Some(AgentsLast {
            rev: work.editor.document().rev,
            change,
        });
        editing.editor = work.editor;
        self.changed(cx);
        true
    }

    /// The user's own undo and redo raise the rev too, so they also end what the agent may undo.
    pub(crate) fn is_agents_last(&self) -> bool {
        self.agents_last().is_some()
    }

    fn agents_last(&self) -> Option<AgentChange> {
        let editing = self.editing.as_ref()?;
        let last = editing.agents_last.as_ref()?;
        (last.rev == editing.editor.document().rev).then_some(last.change)
    }

    pub(crate) fn take_back_agents(&mut self, cx: &mut Context<Self>) {
        let Some(change) = self.agents_last() else {
            return;
        };
        let (go, steps): (fn(&mut Editor) -> Option<StepInfo>, usize) = match change {
            AgentChange::Edit => (Editor::undo, 1),
            AgentChange::Undo(steps) => (Editor::redo, steps),
            AgentChange::Redo(steps) => (Editor::undo, steps),
        };
        let Ok(editing) = self.editable() else {
            return;
        };
        editing.drag = None;
        for _ in 0..steps {
            go(&mut editing.editor);
        }
        self.changed(cx);
    }
}
