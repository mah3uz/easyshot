use super::{Editing, ReadOnly, State, StudioEvent, StudioSession};
use es_model::studio::{EditDocument, EditHistory, HistoryStep, Source};
use es_project::{Error, HeldBy, Lost, ProjectFile, Result};
use es_studio::ops::Editor;
use es_studio::{set_duration, set_image_file};
use gpui::{AppContext, Context, Task};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

/// `es_project::relink` takes the lock itself, so the file is unlocked while it runs.
fn on_disk(
    file: &mut ProjectFile,
    document: &EditDocument,
    lost: Lost,
    path: &Path,
) -> Result<EditDocument> {
    file.save(document)?;
    file.unlock();
    let relinked = es_project::relink(file.dir(), HeldBy::Window, lost, path);
    file.lock(HeldBy::Window)?;
    relinked?;
    let document = file.reread()?;
    document.ok_or_else(|| Error::NotARecording(file.dir().to_path_buf()))
}

/// The steps get the new file too, or an undo would bring the missing one back.
fn with_steps_of(editor: &Editor, document: EditDocument, lost: Lost) -> Result<Editor> {
    let found = document.clone();
    let lost_image = |id| editor.document().images.iter().find(|i| i.id == id);
    let relinked = |mut step: HistoryStep| {
        let EditDocument {
            sources,
            audio,
            images,
            ..
        } = &mut step.document;
        match lost {
            Lost::Source(id) => {
                let sources = sources.iter_mut().filter(|s| s.id == id);
                for (source, found) in sources.zip(found.source(id)) {
                    *source = Source {
                        offsets: source.offsets,
                        ..found.clone()
                    };
                }
            }
            Lost::Sound(id) => {
                if let Some(found) = found.audio.file(id) {
                    set_duration(audio, id, found.duration);
                    for file in audio.files.iter_mut().filter(|f| f.id == id) {
                        file.path.clone_from(&found.path);
                    }
                }
            }
            Lost::Image(id) => {
                let found = found.images.iter().find(|i| i.id == id);
                if let (Some(lost), Some(found)) = (lost_image(id), found) {
                    let size = (found.width, found.height);
                    set_image_file(images, &lost.path, &found.path, size);
                }
            }
        }
        step.document.check().is_ok().then_some(step)
    };
    let kept = |steps: Vec<HistoryStep>| {
        let mut kept: Vec<_> = steps.into_iter().rev().map_while(relinked).collect();
        kept.reverse();
        kept
    };
    let history = editor.history(OffsetDateTime::now_utc());
    let history = EditHistory {
        current: document.clone(),
        undo: kept(history.undo),
        redo: kept(history.redo),
    };
    let mut relinked = Editor::new(document).map_err(Error::Invalid)?;
    relinked.keep(history);
    relinked.keep_words_of(editor);
    Ok(relinked)
}

impl StudioSession {
    pub(crate) fn relink(
        &mut self,
        lost: Lost,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        let lending = self.lend(cx);
        cx.spawn(async move |this, cx| {
            let Some(mut file) = lending.await else {
                return Err(Error::NotLocked);
            };
            let document = this.update(cx, |session, _| {
                let editing = session.editing.as_mut()?;
                editing.drag = None;
                editing.disk.reloading = true;
                Some(editing.editor.document().clone())
            });
            let Ok(Some(document)) = document else {
                return Err(Error::NotLocked);
            };
            let relinking = cx.background_spawn(async move {
                let made = on_disk(&mut file, &document, lost, &path);
                (file, made)
            });
            let (file, made) = relinking.await;
            let relinked = this.update(cx, |session, cx| session.relinked(file, made, lost, cx));
            relinked.unwrap_or(Err(Error::NotLocked))
        })
    }

    fn relinked(
        &mut self,
        file: ProjectFile,
        made: Result<EditDocument>,
        lost: Lost,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let Some(editing) = &mut self.editing else {
            return Ok(());
        };
        editing.disk.reloading = false;
        if !file.is_locked() {
            self.editing = None;
            let holder = match made {
                Err(Error::Locked(holder)) => holder,
                _ => None,
            };
            self.set_state(State::ReadOnly(ReadOnly::Held(holder)), cx);
            return Ok(());
        }
        let editor = made.and_then(|document| with_steps_of(&editing.editor, document, lost));
        match editor {
            Ok(editor) => {
                self.editing = Some(Editing::new(editor, file));
                self.show_edited(cx);
                cx.emit(StudioEvent::SaveStateChanged);
                self.save_now(cx);
                Ok(())
            }
            Err(error) => {
                self.give_back(file, cx);
                Err(error)
            }
        }
    }
}
