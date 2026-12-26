use crate::errors::Result;
use es_model::HistoryEntry;
use es_store::Paths;
use es_store::library::{capture_files, is_managed};
use gpui::{AppContext, Context, EventEmitter};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryEvent {
    Added(Uuid),
    Removed(Vec<Uuid>),
    Renamed(Uuid),
    ShareChanged(Uuid),
    Annotated(PathBuf),
    LimitChanged,
    VideosChanged,
    Rescanned,
}

/// Moves one file to the desktop Trash.
pub type Bin = Arc<dyn Fn(&Path) -> std::result::Result<(), String> + Send + Sync>;

pub struct History {
    inner: es_store::History,
    paths: Paths,
    bin: Option<Bin>,
}

impl EventEmitter<HistoryEvent> for History {}

impl History {
    pub fn open(paths: &Paths, limit: usize) -> Result<Self> {
        Ok(Self {
            inner: es_store::History::open(paths, limit)?,
            paths: paths.clone(),
            bin: None,
        })
    }

    /// Captures over the limit go through `bin`, those already over it at once. Without one their
    /// files stay where they are.
    pub fn with_bin(mut self, bin: Bin, cx: &mut Context<Self>) -> Self {
        self.bin = Some(bin);
        let overdue = self.inner.take_overdue();
        self.discard(&overdue, cx);
        self
    }

    fn discard(&self, gone: &[HistoryEntry], cx: &mut Context<Self>) {
        let Some(bin) = self.bin.clone() else { return };
        let files: Vec<PathBuf> = gone
            .iter()
            .filter(|e| is_managed(&self.paths, &e.file))
            .flat_map(|e| capture_files(&e.file))
            .collect();
        if files.is_empty() {
            return;
        }
        cx.background_spawn(async move {
            for file in files {
                if let Err(error) = bin(&file) {
                    tracing::warn!(%error, "a capture over the limit stays in the library");
                }
            }
        })
        .detach();
    }

    /// Newest first.
    pub fn entries(&self) -> &[HistoryEntry] {
        self.inner.entries()
    }

    pub fn get(&self, id: Uuid) -> Option<&HistoryEntry> {
        self.inner.get(id)
    }

    pub fn by_file(&self, file: &Path) -> Option<&HistoryEntry> {
        self.inner.by_file(file)
    }

    pub fn add_all(&mut self, entries: Vec<HistoryEntry>, cx: &mut Context<Self>) -> Result<()> {
        let ids: Vec<Uuid> = entries.iter().map(|e| e.id).collect();
        let gone = self.inner.add_all(entries)?;
        for id in ids {
            cx.emit(HistoryEvent::Added(id));
        }
        self.announce_removed(&gone, cx);
        cx.notify();
        Ok(())
    }

    /// Drops entries whose files are already gone, in one write; returns them for an undo.
    pub fn forget(&mut self, ids: &[Uuid], cx: &mut Context<Self>) -> Result<Vec<HistoryEntry>> {
        let gone = self.inner.forget(ids)?;
        if !gone.is_empty() {
            cx.emit(HistoryEvent::Removed(gone.iter().map(|e| e.id).collect()));
            cx.notify();
        }
        Ok(gone)
    }

    /// Entries retention removed to make room are announced in a `Removed` event.
    pub fn add(&mut self, entry: HistoryEntry, cx: &mut Context<Self>) -> Result<()> {
        let id = entry.id;
        let gone = self.inner.add(entry)?;
        cx.emit(HistoryEvent::Added(id));
        self.announce_removed(&gone, cx);
        cx.notify();
        Ok(())
    }

    pub fn remove(&mut self, id: Uuid, cx: &mut Context<Self>) -> Result<bool> {
        let removed = self.inner.remove(id)?;
        if removed {
            cx.emit(HistoryEvent::Removed(vec![id]));
            cx.notify();
        }
        Ok(removed)
    }

    pub fn rename(&mut self, id: Uuid, name: &str, cx: &mut Context<Self>) -> Result<bool> {
        let renamed = self.inner.rename(id, name)?;
        if renamed {
            cx.emit(HistoryEvent::Renamed(id));
            cx.notify();
        }
        Ok(renamed)
    }

    pub fn set_share_url(
        &mut self,
        id: Uuid,
        url: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<bool> {
        let changed = self.inner.set_share_url(id, url)?;
        if changed {
            cx.emit(HistoryEvent::ShareChanged(id));
            cx.notify();
        }
        Ok(changed)
    }

    pub fn set_limit(&mut self, limit: usize, cx: &mut Context<Self>) -> Result<()> {
        let gone = self.inner.set_limit(limit)?;
        self.announce_removed(&gone, cx);
        cx.emit(HistoryEvent::LimitChanged);
        cx.notify();
        Ok(())
    }

    pub fn mark_annotated(&mut self, file: &Path, cx: &mut Context<Self>) -> Result<()> {
        self.inner.mark_annotated(file)?;
        cx.emit(HistoryEvent::Annotated(file.to_path_buf()));
        cx.notify();
        Ok(())
    }

    /// Picks up files added to or deleted from the library by other programs.
    pub fn rescan(&mut self, cx: &mut Context<Self>) -> Result<bool> {
        let changed = self.inner.rescan()?;
        if changed {
            cx.emit(HistoryEvent::Rescanned);
            cx.notify();
        }
        Ok(changed)
    }

    /// A video was saved, exported or deleted; the gallery and the tray read the video folders again.
    pub fn videos_changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(HistoryEvent::VideosChanged);
        cx.notify();
    }

    fn announce_removed(&self, gone: &[HistoryEntry], cx: &mut Context<Self>) {
        if !gone.is_empty() {
            self.discard(gone, cx);
            cx.emit(HistoryEvent::Removed(gone.iter().map(|e| e.id).collect()));
        }
    }
}
