use super::{Changes, EditError, StudioEvent, StudioSession};
use crate::strings::fl;
use es_model::studio::{Transcript, WordId};
use es_project::{ProjectFile, Result};
use es_studio::{Correction, Undo, correct_run, take_back};
use gpui::Context;

#[derive(Default)]
pub(super) struct Words {
    transcript: Option<Transcript>,
    /// Each since the project was opened: what is read from the disk can be older than any of them.
    changes: Vec<Undo>,
    written: usize,
}

pub(super) struct Unwritten {
    changes: Vec<Undo>,
    pub written: usize,
}

impl Words {
    fn change(&mut self, change: Undo) {
        if let Some(transcript) = &mut self.transcript {
            take_back(transcript, &change);
        }
        self.changes.push(change);
    }

    pub fn is_unwritten(&self) -> bool {
        self.written < self.changes.len()
    }

    pub fn unwritten(&self) -> Option<Unwritten> {
        self.is_unwritten().then(|| Unwritten {
            changes: self.changes[self.written..].to_vec(),
            written: self.changes.len(),
        })
    }

    pub fn wrote(&mut self, written: usize) {
        self.written = written;
    }

    pub fn forget_changes(&mut self) {
        self.changes.clear();
        self.written = 0;
    }
}

impl Unwritten {
    /// Made to what is there now, since the words of another video can have come in between.
    pub fn write(&self, file: &ProjectFile) -> Result<()> {
        let Some(mut transcript) = es_project::transcript(file.dir())? else {
            tracing::warn!("the transcript is gone, so its corrections have no place");
            return Ok(());
        };
        for change in &self.changes {
            take_back(&mut transcript, change);
        }
        file.write_transcript(&transcript)
    }
}

impl StudioSession {
    pub fn transcript(&self) -> Option<&Transcript> {
        self.words.transcript.as_ref()
    }

    /// Takes what was read from the disk and gives it with the corrections that were not there yet.
    pub fn heard(&mut self, read: Option<Transcript>) -> Option<Transcript> {
        self.words.transcript = read;
        if let Some(transcript) = &mut self.words.transcript {
            for change in &self.words.changes {
                take_back(transcript, change);
            }
        }
        self.words.transcript.clone()
    }

    pub fn correct(
        &mut self,
        label: String,
        correct: impl FnOnce(&mut Transcript) -> Undo,
        cx: &mut Context<Self>,
    ) -> std::result::Result<bool, EditError> {
        self.editable()?;
        let Some(mut corrected) = self.words.transcript.clone() else {
            return Ok(false);
        };
        let back = correct(&mut corrected);
        if back.is_empty() {
            return Ok(false);
        }
        let again = take_back(&mut corrected, &back);
        self.words.change(again.clone());
        let editing = self.editable()?;
        editing.drag = None;
        editing.editor.corrected(label, Correction { back, again });
        self.changed(cx);
        self.words_changed(cx);
        Ok(true)
    }

    pub(crate) fn reword(&mut self, words: &[WordId], text: &str, cx: &mut Context<Self>) {
        let label = fl!("studio-step-words-correct", words = words.len());
        if let Err(error) = self.correct(label, |t| correct_run(t, words, text), cx) {
            tracing::warn!(%error, "the words were not corrected");
        }
    }

    pub(super) fn go_over_words(&mut self, change: Undo, cx: &mut Context<Self>) {
        self.words.change(change);
        self.words_changed(cx);
    }

    fn words_changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(StudioEvent::DocumentChanged(Changes::WORDS));
        self.save_now(cx);
    }
}

#[cfg(test)]
mod tests;
