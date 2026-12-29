use super::load::{self, explain};
use super::{Editing, StudioEvent, StudioSession};
use crate::strings::fl;
use es_model::studio::{EditDocument, IdCounter};
use es_project::{Error, ProjectFile, Result};
use futures::channel::oneshot;
use gpui::{AppContext, Context, SharedString, Task};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

pub const AUTOSAVE_DELAY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveState {
    Saved,
    Unsaved,
    Saving,
    Failed(SharedString),
    Conflict,
}

impl SaveState {
    pub fn message(&self) -> Option<SharedString> {
        match self {
            SaveState::Failed(why) => Some(why.clone()),
            SaveState::Conflict => Some(fl!("studio-conflict").into()),
            SaveState::Saved | SaveState::Unsaved | SaveState::Saving => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closing {
    Go,
    /// The last edits are not on disk; dropping the session now loses them.
    Ask(SaveState),
}

pub(super) struct Disk {
    /// Away while a background job has it, so no second job can start.
    file: Option<ProjectFile>,
    pub saved_rev: u64,
    state: SaveState,
    save_again: bool,
    pub reloading: bool,
    autosave: Option<Task<()>>,
    waiting: Vec<oneshot::Sender<()>>,
}

impl Disk {
    pub fn new(file: ProjectFile, saved_rev: u64) -> Self {
        Disk {
            file: Some(file),
            saved_rev,
            state: SaveState::Saved,
            save_again: false,
            reloading: false,
            autosave: None,
            waiting: Vec::new(),
        }
    }

    fn put_back(&mut self, file: ProjectFile) {
        self.file = Some(file);
        self.waiting.clear();
    }

    fn wait(&mut self) -> oneshot::Receiver<()> {
        let (job_done, waiting) = oneshot::channel();
        self.waiting.push(job_done);
        waiting
    }
}

impl StudioSession {
    /// Whoever has the file must `give_back` it: nothing is saved while it is away.
    pub(crate) fn lend(&mut self, cx: &mut Context<Self>) -> Task<Option<ProjectFile>> {
        cx.spawn(async move |this, cx| {
            loop {
                let asked = this.update(cx, |session, _| {
                    let disk = &mut session.editing.as_mut()?.disk;
                    Some(disk.file.take().ok_or_else(|| disk.wait()))
                });
                match asked.ok()?? {
                    Ok(file) => return Some(file),
                    Err(job_done) => {
                        let _ = job_done.await;
                    }
                }
            }
        })
    }

    pub(crate) fn give_back(&mut self, file: ProjectFile, cx: &mut Context<Self>) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        editing.disk.put_back(file);
        if std::mem::take(&mut editing.disk.save_again) {
            self.save_now(cx);
        }
    }

    pub fn save_state(&self) -> Option<&SaveState> {
        self.editing.as_ref().map(|editing| &editing.disk.state)
    }

    fn set_save_state(&mut self, state: SaveState, cx: &mut Context<Self>) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        if editing.disk.state != state {
            editing.disk.state = state;
            cx.emit(StudioEvent::SaveStateChanged);
            cx.notify();
        }
    }

    pub(super) fn schedule_save(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        editing.disk.autosave = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            let _ = this.update(cx, |session, cx| session.save_now(cx));
        }));
        if editing.disk.state == SaveState::Saved {
            self.set_save_state(SaveState::Unsaved, cx);
        }
    }

    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        let is_unsaved = self.is_unsaved();
        let (Some(editing), Some(document)) = (&mut self.editing, &self.document) else {
            return;
        };
        if !is_unsaved || editing.disk.state == SaveState::Conflict {
            return;
        }
        let Some(mut file) = editing.disk.file.take() else {
            editing.disk.save_again = true;
            return;
        };
        let document = Arc::clone(document);
        let words = self.words.unwritten();
        let saving = cx.background_spawn(async move {
            let kept = words.map(|words| words.write(&file).map(|()| words.written));
            let result = file.save(&document).map(|()| document.rev);
            (file, result, kept.transpose())
        });
        // Detached: a save that has started ends, and frees the lock, even if the session goes.
        cx.spawn(async move |this, cx| {
            let (file, result, words) = saving.await;
            let _ = this.update(cx, |session, cx| session.saved(file, result, words, cx));
        })
        .detach();
        self.set_save_state(SaveState::Saving, cx);
    }

    fn saved(
        &mut self,
        file: ProjectFile,
        result: Result<u64>,
        words: Result<Option<usize>>,
        cx: &mut Context<Self>,
    ) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        editing.disk.put_back(file);
        let again = std::mem::take(&mut editing.disk.save_again);
        if let Ok(rev) = result {
            editing.disk.saved_rev = rev;
        }
        if let Ok(Some(written)) = words {
            self.words.wrote(written);
        }
        let state = match result.and(words) {
            Ok(_) if self.is_unsaved() => SaveState::Unsaved,
            Ok(_) => SaveState::Saved,
            Err(Error::Conflict { .. }) => SaveState::Conflict,
            Err(error) => {
                tracing::warn!(%error, "video edits not saved");
                let reason = explain(&error).to_string();
                let message: SharedString = fl!("studio-save-failed", reason = reason).into();
                cx.emit(StudioEvent::Problem(message.clone()));
                SaveState::Failed(message)
            }
        };
        self.set_save_state(state, cx);
        if again {
            self.save_now(cx);
        }
    }

    pub fn take_theirs(&mut self, cx: &mut Context<Self>) {
        let Some(mut file) = self.settle_conflict() else {
            return;
        };
        if let Some(editing) = &mut self.editing {
            editing.disk.reloading = true;
        }
        let loading = cx.background_spawn(async move {
            let contents = load::load_again(&mut file);
            (file, contents)
        });
        cx.spawn(async move |this, cx| {
            let (file, contents) = loading.await;
            let _ = this.update(cx, |session, cx| match contents {
                Ok(contents) => {
                    session.edit(contents, file, cx);
                    cx.emit(StudioEvent::SaveStateChanged);
                    session.save_now(cx);
                }
                Err(error) => session.still_in_conflict(file, &error, cx),
            });
        })
        .detach();
    }

    pub fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Some(mut file) = self.settle_conflict() else {
            return;
        };
        self.set_save_state(SaveState::Saving, cx);
        let reading = cx.background_spawn(async move {
            let theirs = file.reread();
            (file, theirs)
        });
        cx.spawn(async move |this, cx| {
            let (file, theirs) = reading.await;
            let _ = this.update(cx, |session, cx| match theirs.and_then(can_be_replaced) {
                Ok(theirs) => session.replace(file, theirs.as_ref(), cx),
                Err(error) => session.still_in_conflict(file, &error, cx),
            });
        })
        .detach();
    }

    fn settle_conflict(&mut self) -> Option<ProjectFile> {
        let disk = &mut self.editing.as_mut()?.disk;
        disk.file.take_if(|_| disk.state == SaveState::Conflict)
    }

    fn replace(
        &mut self,
        file: ProjectFile,
        theirs: Option<&EditDocument>,
        cx: &mut Context<Self>,
    ) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        editing.disk.put_back(file);
        editing.disk.save_again = false;
        if let Some(theirs) = theirs {
            editing.editor.replaces(theirs);
        }
        self.show_edited(cx);
        self.save_now(cx);
    }

    fn still_in_conflict(&mut self, file: ProjectFile, error: &Error, cx: &mut Context<Self>) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        editing.disk.put_back(file);
        editing.disk.save_again = false;
        editing.disk.reloading = false;
        self.set_save_state(SaveState::Conflict, cx);
        cx.emit(StudioEvent::Problem(explain(error)));
    }

    /// Ask again just before dropping the session: an edit can arrive after `close` has answered.
    pub fn can_close(&self) -> bool {
        let is_away = |editing: &Editing| editing.disk.file.is_none();
        !self.is_unsaved() && !self.editing.as_ref().is_some_and(is_away)
    }

    pub fn close(&mut self, cx: &mut Context<Self>) -> Task<Closing> {
        cx.spawn(async move |this, cx| {
            let mut tried = false;
            loop {
                match this.update(cx, |session, cx| session.closing(tried, cx)) {
                    Ok(ControlFlow::Continue(job_done)) => {
                        let _ = job_done.await;
                        tried = true;
                    }
                    Ok(ControlFlow::Break(answer)) => return answer,
                    Err(_) => return Closing::Go,
                }
            }
        })
    }

    fn closing(
        &mut self,
        tried: bool,
        cx: &mut Context<Self>,
    ) -> ControlFlow<Closing, oneshot::Receiver<()>> {
        if self.can_close() {
            return ControlFlow::Break(Closing::Go);
        }
        if let Some(Disk {
            file: Some(_),
            state,
            ..
        }) = self.editing.as_ref().map(|e| &e.disk)
            && (*state == SaveState::Conflict || (tried && matches!(state, SaveState::Failed(_))))
        {
            return ControlFlow::Break(Closing::Ask(state.clone()));
        }
        self.save_now(cx);
        match &mut self.editing {
            Some(editing) => ControlFlow::Continue(editing.disk.wait()),
            None => ControlFlow::Break(Closing::Go),
        }
    }
}

/// One more than the highest rev would make a file that never opens again.
fn can_be_replaced(theirs: Option<EditDocument>) -> Result<Option<EditDocument>> {
    match theirs {
        Some(doc) if doc.rev >= IdCounter::MAX => Err(Error::RevNotRaised(doc.rev)),
        theirs => Ok(theirs),
    }
}
