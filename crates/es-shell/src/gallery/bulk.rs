use super::files::{GalleryFiles, capture_files};
use super::model::{self, Category, Item, MediaKind, Section};
use super::shared::ShareAction;
use super::view::{Gallery, GalleryEvent};
use crate::strings::fl;
use es_app::history::History;
use es_app::toast::{IconName, Toast, show_toast};
use es_model::HistoryEntry;
use gpui::{App, AppContext, Context, Entity, Window};
use gpui_component::{WindowExt, button::ButtonVariant};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use uuid::Uuid;

/// Cloud deletes sent at a time; each holds a connection of its own.
const DELETES_AT_ONCE: usize = 4;

pub(super) struct Ask {
    pub title: String,
    pub body: String,
    pub confirm: String,
}

struct Doomed {
    id: Uuid,
    files: Vec<PathBuf>,
}

/// An item whose files cannot all go keeps them all.
fn move_out(files: &dyn GalleryFiles, doomed: Doomed) -> Result<Doomed, (Uuid, String)> {
    for (at, file) in doomed.files.iter().enumerate() {
        if let Err(error) = files.trash(file) {
            tracing::warn!(%error, "cannot move the item to the Trash");
            if at > 0
                && let Err(error) = files.restore(&doomed.files[..at])
            {
                tracing::warn!(%error, "partial delete not undone");
            }
            return Err((doomed.id, error));
        }
    }
    Ok(doomed)
}

/// What Undo needs to bring a batch back.
#[derive(Clone)]
struct Batch {
    history: Entity<History>,
    files: Arc<dyn GalleryFiles>,
    paths: Vec<PathBuf>,
    entries: Vec<HistoryEntry>,
    videos: bool,
    count: usize,
}

impl Batch {
    fn announce(self, cx: &mut App) {
        let toast = if self.count == 1 {
            Toast::new("toast-deleted", IconName::Delete)
        } else {
            Toast::new("toast-deleted-many", IconName::Delete).arg("count", self.count.to_string())
        };
        let used = Rc::new(Cell::new(false));
        show_toast(
            toast.undoable(move |cx| {
                if !used.replace(true) {
                    self.clone().restore(cx);
                }
            }),
            cx,
        );
    }

    fn restore(self, cx: &mut App) {
        let (files, paths) = (self.files.clone(), self.paths.clone());
        let restored = cx.background_spawn(async move { files.restore(&paths) });
        cx.spawn(async move |cx| {
            let result = restored.await;
            cx.update(|cx| {
                if let Err(error) = result {
                    tracing::warn!(%error, "undo delete");
                    show_toast(
                        Toast::error(if self.count == 1 {
                            "toast-undo-failed"
                        } else {
                            "toast-undo-failed-many"
                        }),
                        cx,
                    );
                }
                let back: Vec<HistoryEntry> = self
                    .entries
                    .into_iter()
                    .filter(|e| e.file.is_file())
                    .collect();
                self.history.update(cx, |h, cx| {
                    if let Err(error) = h.add_all(back, cx) {
                        tracing::warn!(%error, "history");
                    }
                    if self.videos {
                        h.videos_changed(cx);
                    }
                });
            });
        })
        .detach();
    }
}

impl Gallery {
    pub(super) fn confirm(
        &self,
        ask: Ask,
        then: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity().downgrade();
        let then = Rc::new(then);
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (this, then) = (this.clone(), then.clone());
            dialog
                .title(ask.title.clone())
                .description(ask.body.clone())
                .ok_text(ask.confirm.clone())
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(fl!("gallery-cancel"))
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| then(this, cx));
                    true
                })
        });
    }

    fn doomed(&self, id: Uuid) -> Option<(&Item, Doomed)> {
        let item = self.items.iter().find(|i| i.id == id)?;
        if self.trashing.contains(&id) {
            return None;
        }
        let files = match item.kind {
            MediaKind::Video => vec![item.project.clone().unwrap_or_else(|| item.file.clone())],
            MediaKind::Screenshot => capture_files(&item.file),
        };
        Some((item, Doomed { id, files }))
    }

    /// Moves the items, each with its edit files, to the Trash and offers to undo it.
    pub fn trash(&mut self, ids: &[Uuid], cx: &mut Context<Self>) {
        let mut doomed = Vec::new();
        let mut videos = false;
        for (item, d) in ids.iter().filter_map(|id| self.doomed(*id)) {
            videos |= item.kind == MediaKind::Video;
            doomed.push(d);
        }
        if doomed.is_empty() {
            return;
        }
        let history = self.history.clone();
        let mut entries: Vec<HistoryEntry> = {
            let history = history.read(cx);
            doomed
                .iter()
                .filter_map(|d| history.get(d.id).cloned())
                .collect()
        };
        self.trashing.extend(doomed.iter().map(|d| d.id));
        cx.notify();
        let files = self.files.clone();
        let mover = files.clone();
        let moved = cx.background_spawn(async move {
            doomed
                .into_iter()
                .map(|d| move_out(mover.as_ref(), d))
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let (mut gone, mut failed) = (Vec::new(), Vec::new());
            for result in moved.await {
                match result {
                    Ok(d) => gone.push(d),
                    Err(e) => failed.push(e),
                }
            }
            let _ = this.update(cx, |this, _| {
                for id in gone.iter().map(|d| d.id).chain(failed.iter().map(|f| f.0)) {
                    this.trashing.remove(&id);
                }
            });
            entries.retain(|e| gone.iter().any(|d| d.id == e.id));
            if !gone.is_empty() {
                cx.update(|cx| {
                    let ids: Vec<Uuid> = entries.iter().map(|e| e.id).collect();
                    history.update(cx, |h, cx| {
                        if let Err(error) = h.forget(&ids, cx) {
                            tracing::warn!(%error, "history");
                        }
                        if videos {
                            h.videos_changed(cx);
                        }
                    });
                    Batch {
                        history,
                        files,
                        count: gone.len(),
                        paths: gone.into_iter().flat_map(|d| d.files).collect(),
                        entries,
                        videos,
                    }
                    .announce(cx);
                });
            }
            let _ = this.update(cx, |this, cx| this.keep_failed(failed, cx));
        })
        .detach();
    }

    fn keep_failed(&mut self, failed: Vec<(Uuid, String)>, cx: &mut Context<Self>) {
        let Some((first, error)) = failed.first().cloned() else {
            cx.notify();
            return;
        };
        self.error = Some(fl!(
            "gallery-error-trash",
            count = failed.len(),
            error = error
        ));
        self.sync(cx);
        self.selection
            .set(failed.into_iter().map(|f| f.0).collect(), Some(first));
        cx.notify();
    }

    /// One item goes at once, since Undo brings it back; several ask first.
    pub fn ask_trash(&mut self, ids: Vec<Uuid>, window: &mut Window, cx: &mut Context<Self>) {
        if ids.len() < 2 {
            return self.trash(&ids, cx);
        }
        let title = fl!("gallery-trash-many-title", count = ids.len());
        self.confirm_trash(title, ids, window, cx);
    }

    fn confirm_trash(
        &self,
        title: String,
        ids: Vec<Uuid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bytes = self
            .items
            .iter()
            .filter(|i| ids.contains(&i.id))
            .map(|i| i.bytes)
            .sum();
        let ask = Ask {
            title,
            body: fl!(
                "gallery-trash-many-message",
                count = ids.len(),
                size = model::bytes_text(bytes)
            ),
            confirm: fl!("gallery-trash-confirm"),
        };
        self.confirm(ask, move |this, cx| this.trash(&ids, cx), window, cx);
    }

    /// Everything the current view shows, and nothing it does not.
    pub fn ask_delete_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<Uuid> = self.shown.iter().map(|i| i.id).collect();
        if ids.is_empty() {
            return;
        }
        if self.section == Section::Cloud {
            return self.ask_delete_shares(ids, window, cx);
        }
        let query = self.query.trim();
        let title = match self.category {
            _ if !query.is_empty() => fl!("gallery-trash-found-title", query = query.to_owned()),
            Category::All => fl!("gallery-trash-all-title"),
            Category::Screenshots => fl!("gallery-trash-all-screenshots-title"),
            Category::Videos => fl!("gallery-trash-all-videos-title"),
        };
        self.confirm_trash(title, ids, window, cx);
    }

    /// The Delete key and the Delete buttons, for whatever is selected.
    pub fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        match (self.section, ids.as_slice()) {
            (_, []) => {}
            (Section::Cloud, [id]) => self.delete_key(*id, window, cx),
            (Section::Cloud, _) => self.ask_delete_shares(ids, window, cx),
            (Section::Local, _) => self.ask_trash(ids, window, cx),
        }
    }

    fn ask_delete_shares(&self, ids: Vec<Uuid>, window: &mut Window, cx: &mut Context<Self>) {
        let ask = Ask {
            title: fl!("gallery-delete-cloud-many-title", count = ids.len()),
            body: fl!("gallery-delete-cloud-many-message"),
            confirm: fl!("gallery-delete-cloud-many-confirm"),
        };
        self.confirm(
            ask,
            move |this, cx| this.delete_shares(&ids, cx),
            window,
            cx,
        );
    }

    /// The expired links the current view shows.
    pub(super) fn expired_shares(&self) -> Vec<Uuid> {
        if self.section != Section::Cloud {
            return Vec::new();
        }
        self.shown
            .iter()
            .map(|i| i.id)
            .filter(|id| self.share_actions(*id).contains(&ShareAction::Remove))
            .collect()
    }

    pub fn ask_remove_expired(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.expired_shares();
        if ids.is_empty() {
            return;
        }
        let ask = Ask {
            title: fl!("gallery-remove-expired-title", count = ids.len()),
            body: fl!("gallery-remove-expired-message"),
            confirm: fl!("gallery-remove-expired-confirm"),
        };
        self.confirm(
            ask,
            move |this, cx| this.delete_shares(&ids, cx),
            window,
            cx,
        );
    }

    /// Live links are deleted where they are stored, a few at a time; expired ones only leave the list.
    pub fn delete_shares(&mut self, ids: &[Uuid], cx: &mut Context<Self>) {
        let mut expired = Vec::new();
        for id in ids {
            let offered = self.share_actions(*id);
            let Some(record) = self.share_of(*id).cloned() else {
                continue;
            };
            if offered.contains(&ShareAction::Remove) {
                expired.push(record.id);
            } else if offered.contains(&ShareAction::Delete)
                && self.deleting.insert(record.id.clone())
            {
                self.delete_queue.push_back(record);
            }
        }
        if let Some(shares) = self.shares.clone() {
            shares.update(cx, |s, cx| {
                expired.iter().for_each(|id| s.forget(id, cx));
            });
        }
        self.send_deletes(cx);
        cx.notify();
    }

    pub(super) fn send_deletes(&mut self, cx: &mut Context<Self>) {
        let Some(shares) = self.shares.clone() else {
            return;
        };
        while self.deleting.len().saturating_sub(self.delete_queue.len()) < DELETES_AT_ONCE {
            let Some(record) = self.delete_queue.pop_front() else {
                return;
            };
            shares.update(cx, |s, cx| s.delete(record, cx));
        }
    }

    fn picked_files(&mut self, cx: &mut Context<Self>) -> Vec<Item> {
        let (there, missing): (Vec<Item>, Vec<Item>) =
            self.picked_items().cloned().partition(|i| i.file.is_file());
        if there.is_empty() && !missing.is_empty() {
            self.error = Some(fl!("gallery-error-missing"));
            cx.notify();
        }
        there
    }

    pub fn copy_selected(&mut self, cx: &mut Context<Self>) {
        if self.section == Section::Cloud {
            let links: Vec<String> = self
                .selected_ids()
                .into_iter()
                .filter(|id| self.share_actions(*id).contains(&ShareAction::CopyLink))
                .filter_map(|id| Some(self.share_of(id)?.page_url.clone()))
                .collect();
            if !links.is_empty() {
                self.copy(links.join("\n"), cx);
            }
            return;
        }
        let files: Vec<PathBuf> = self.picked_files(cx).into_iter().map(|i| i.file).collect();
        if !files.is_empty() {
            cx.emit(GalleryEvent::CopyFiles(files));
        }
    }

    pub fn save_selected(&mut self, cx: &mut Context<Self>) {
        let files: Vec<(PathBuf, String)> = self
            .picked_files(cx)
            .into_iter()
            .map(|i| (i.file.clone(), i.file_name()))
            .collect();
        if !files.is_empty() {
            cx.emit(GalleryEvent::SaveCopies(files));
        }
    }

    pub fn show_selected_in_folder(&mut self, cx: &mut Context<Self>) {
        let files: Vec<PathBuf> = self.picked_files(cx).into_iter().map(|i| i.file).collect();
        if !files.is_empty() {
            let request = self.files.show_all_in_folder(files);
            self.report(request, cx);
        }
    }
}
