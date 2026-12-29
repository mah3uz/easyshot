mod agent;
mod changes;
mod disk;
mod item;
mod load;
mod relink;
mod words;

pub(crate) use agent::is_agents;
pub use agent::{AgentChange, AgentWork};
pub use changes::Changes;
pub(crate) use changes::MOVES_WORDS;
pub use disk::{AUTOSAVE_DELAY, Closing, SaveState};
pub use item::Item;
pub(crate) use load::explain;

use crate::strings::fl;
use disk::Disk;
use es_model::studio::EditDocument;
use es_model::{ClickRecord, PointerLevel};
use es_project::{HeldBy, Holder, ProjectFile, Warning};
use es_store::Paths;
use es_studio::Undo;
use es_studio::ops::{Answer, ApplyError, Batch, Editor, StepInfo};
use gpui::{AppContext, Context, EventEmitter, SharedString};
use load::{Contents, Facts, Loaded};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use words::Words;

#[derive(Debug, Clone, PartialEq)]
pub enum StudioEvent {
    StateChanged,
    DocumentChanged(Changes),
    SelectionChanged,
    SaveStateChanged,
    Problem(SharedString),
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Opening,
    Ready,
    ReadOnly(ReadOnly),
    Failed(SharedString),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReadOnly {
    Held(Option<Holder>),
    Newer { file: &'static str, version: u32 },
}

impl ReadOnly {
    pub fn message(&self) -> SharedString {
        match self {
            ReadOnly::Held(Some(holder)) => match holder.by {
                HeldBy::Window => fl!("studio-held-window"),
                HeldBy::Agent => fl!("studio-held-agent"),
            },
            ReadOnly::Held(None) => fl!("studio-held-unknown"),
            ReadOnly::Newer { .. } => fl!("studio-newer"),
        }
        .into()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("the project cannot be edited now")]
    NotEditable,
    #[error(transparent)]
    Refused(#[from] ApplyError),
}

struct Drag {
    id: String,
    before: Editor,
}

struct Editing {
    editor: Editor,
    drag: Option<Drag>,
    drags: u64,
    disk: Disk,
    agents_last: Option<agent::AgentsLast>,
}

impl Editing {
    fn new(editor: Editor, file: ProjectFile) -> Self {
        let disk = Disk::new(file, editor.document().rev);
        Editing {
            editor,
            drag: None,
            drags: 0,
            disk,
            agents_last: None,
        }
    }
}

pub struct StudioSession {
    dir: PathBuf,
    paths: Paths,
    state: State,
    /// `Some` exactly while the state is `Ready`.
    editing: Option<Editing>,
    document: Option<Arc<EditDocument>>,
    facts: Facts,
    selection: BTreeSet<Item>,
    words: Words,
}

impl EventEmitter<StudioEvent> for StudioSession {}

impl StudioSession {
    pub fn open(dir: PathBuf, paths: Paths, cx: &mut Context<Self>) -> Self {
        let session = StudioSession {
            dir,
            paths,
            state: State::Opening,
            editing: None,
            document: None,
            facts: Facts::default(),
            selection: BTreeSet::new(),
            words: Words::default(),
        };
        session.load(cx);
        session
    }

    pub fn try_again(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, State::ReadOnly(_) | State::Failed(_)) {
            self.set_state(State::Opening, cx);
            self.load(cx);
        }
    }

    fn load(&self, cx: &mut Context<Self>) {
        let (dir, paths) = (self.dir.clone(), self.paths.clone());
        let loading = cx.background_spawn(async move { load::load(&dir, &paths) });
        cx.spawn(async move |this, cx| {
            let loaded = loading.await;
            let _ = this.update(cx, |session, cx| session.loaded(loaded, cx));
        })
        .detach();
    }

    fn loaded(&mut self, loaded: es_project::Result<Loaded>, cx: &mut Context<Self>) {
        match loaded {
            Ok(Loaded::Editable(contents, file)) => {
                self.words.forget_changes();
                self.edit(contents, file, cx);
                self.set_state(State::Ready, cx);
            }
            Ok(Loaded::ReadOnly(why, document, facts)) => {
                self.facts = facts;
                self.show(document, cx);
                self.set_state(State::ReadOnly(why), cx);
            }
            Err(error) => {
                tracing::warn!(%error, "video project not opened");
                self.show(None, cx);
                self.set_state(State::Failed(load::explain(&error)), cx);
            }
        }
    }

    fn edit(&mut self, contents: Contents, file: ProjectFile, cx: &mut Context<Self>) {
        let document = contents.editor.document().clone();
        self.facts = contents.facts;
        self.editing = Some(Editing::new(contents.editor, file));
        self.show(Some(document), cx);
    }

    fn set_state(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        cx.emit(StudioEvent::StateChanged);
        cx.notify();
    }

    fn show(&mut self, document: Option<EditDocument>, cx: &mut Context<Self>) {
        let changes = match (&self.document, &document) {
            (Some(before), Some(after)) => Changes::between(before, after),
            (None, None) => return,
            _ => Changes::all(),
        };
        self.document = document.map(Arc::new);
        cx.emit(StudioEvent::DocumentChanged(changes));
        self.select(self.selection.clone(), cx);
        cx.notify();
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn name(&self) -> SharedString {
        let stem = self.dir.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned().into()
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn document(&self) -> Option<&Arc<EditDocument>> {
        self.document.as_ref()
    }

    pub fn pointer(&self) -> PointerLevel {
        self.facts.pointer
    }

    pub fn cursor_in_video(&self) -> bool {
        self.facts.cursor_in_video
    }

    pub fn has_keys(&self) -> bool {
        self.facts.has_keys
    }

    pub fn clicks(&self) -> &Arc<[ClickRecord]> {
        &self.facts.clicks
    }

    pub fn warnings(&self) -> &[Warning] {
        &self.facts.warnings
    }

    pub fn selection(&self) -> &BTreeSet<Item> {
        &self.selection
    }

    pub fn select(&mut self, items: impl IntoIterator<Item = Item>, cx: &mut Context<Self>) {
        let there = |item: &Item| self.document.as_ref().is_some_and(|doc| item.is_in(doc));
        let selection: BTreeSet<Item> = items.into_iter().filter(there).collect();
        if selection != self.selection {
            self.selection = selection;
            cx.emit(StudioEvent::SelectionChanged);
            cx.notify();
        }
    }

    pub fn apply(&mut self, batch: &Batch, cx: &mut Context<Self>) -> Result<Answer, EditError> {
        let editing = self.editable()?;
        editing.drag = None;
        let answer = editing.editor.apply(batch)?;
        self.changed(cx);
        Ok(answer)
    }

    /// Each batch starts from the document as it was before the drag, not from the last move.
    pub fn drag(&mut self, batch: &Batch, cx: &mut Context<Self>) -> Result<Answer, EditError> {
        let editing = self.editable()?;
        let mut batch = batch.clone();
        let answer = if let Some(drag) = &editing.drag {
            batch.client_id = Some(drag.id.clone());
            batch.base_rev = Some(editing.editor.document().rev);
            editing.editor.replace_last(&batch)?
        } else {
            let id = format!("drag-{}", editing.drags);
            batch.client_id = Some(id.clone());
            batch.base_rev = None;
            let before = editing.editor.clone();
            let answer = editing.editor.apply(&batch)?;
            editing.drags += 1;
            editing.drag = Some(Drag { id, before });
            answer
        };
        self.changed(cx);
        Ok(answer)
    }

    pub(crate) fn is_in_a_drag(&self) -> bool {
        self.editing.as_ref().is_some_and(|e| e.drag.is_some())
    }

    pub fn end_drag(&mut self) {
        if let Some(editing) = &mut self.editing {
            editing.drag = None;
        }
    }

    pub fn cancel_drag(&mut self, cx: &mut Context<Self>) {
        let Ok(editing) = self.editable() else {
            return;
        };
        let Some(Drag { mut before, .. }) = editing.drag.take() else {
            return;
        };
        before.replaces(editing.editor.document());
        editing.editor = before;
        self.changed(cx);
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) -> Option<StepInfo> {
        self.step(Editor::undo, |e| Some(e.undo_words()?.back.clone()), cx)
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) -> Option<StepInfo> {
        self.step(Editor::redo, |e| Some(e.redo_words()?.again.clone()), cx)
    }

    fn step(
        &mut self,
        go: fn(&mut Editor) -> Option<StepInfo>,
        words: fn(&Editor) -> Option<Undo>,
        cx: &mut Context<Self>,
    ) -> Option<StepInfo> {
        let editing = self.editable().ok()?;
        editing.drag = None;
        let words = words(&editing.editor);
        let step = go(&mut editing.editor)?;
        self.changed(cx);
        if let Some(words) = words {
            self.go_over_words(words, cx);
        }
        Some(step)
    }

    pub fn undo_step(&self) -> Option<&StepInfo> {
        self.editing.as_ref()?.editor.undo_step()
    }

    pub fn redo_step(&self) -> Option<&StepInfo> {
        self.editing.as_ref()?.editor.redo_step()
    }

    fn editable(&mut self) -> Result<&mut Editing, EditError> {
        self.editing
            .as_mut()
            .filter(|editing| !editing.disk.reloading)
            .ok_or(EditError::NotEditable)
    }

    fn is_unsaved(&self) -> bool {
        let is_unsaved = |e: &Editing| e.disk.saved_rev != e.editor.document().rev;
        let editing = self.editing.as_ref();
        editing.is_some_and(|e| is_unsaved(e) || self.words.is_unwritten())
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.show_edited(cx);
        self.schedule_save(cx);
    }

    fn show_edited(&mut self, cx: &mut Context<Self>) {
        let document = self.editing.as_ref().map(|e| e.editor.document().clone());
        self.show(document, cx);
    }
}
