use super::model::Item;
use super::view::Gallery;
use crate::strings::fl;
use es_store::edit::{EditLock, HeldBy, Holder, LOCK, LockAttempt};
use gpui::{App, Context};
use std::path::Path;
use std::rc::Rc;
use uuid::Uuid;

pub type IsOpen = Rc<dyn Fn(&Path, &App) -> bool>;

impl Item {
    /// Made from another video: `file` is then the project's own folder.
    pub fn is_import(&self) -> bool {
        self.project.as_ref() == Some(&self.file)
    }
}

impl Gallery {
    /// Without this the gallery lists no project made from another video.
    pub fn connect_studio(&mut self, is_open: IsOpen, cx: &mut Context<Self>) {
        self.studio = Some(is_open);
        self.sync(cx);
    }

    pub(super) fn why_not_trash(&self, item: &Item, cx: &App) -> Option<String> {
        let (project, is_open) = item.project.as_ref().zip(self.studio.as_ref())?;
        is_open(project, cx).then(|| fl!("gallery-trash-open-in-studio"))
    }

    pub(super) fn is_import(&self, id: Uuid) -> bool {
        self.item(id).is_some_and(Item::is_import)
    }

    pub(super) fn imports(&self) -> Vec<Item> {
        if self.studio.is_none() {
            return Vec::new();
        }
        let imports = es_store::media::imports(&self.paths);
        imports.into_iter().map(Item::from).collect()
    }
}

fn held(holder: Option<Holder>) -> String {
    match holder.map(|h| h.by) {
        Some(HeldBy::Agent) => fl!("gallery-trash-agent-editing"),
        Some(HeldBy::Window) | None => fl!("gallery-trash-open-in-studio"),
    }
}

/// Keeps every editor out while the project moves. `None` where none can be: no edits, or no locks.
pub(super) fn hold(project: &Path) -> Result<Option<EditLock>, String> {
    if !project.join(LOCK).is_file() {
        return Ok(None);
    }
    match EditLock::take(project, HeldBy::Window) {
        Ok(LockAttempt::Taken(lock)) => Ok(Some(lock)),
        Ok(LockAttempt::Held(holder)) => Err(held(holder)),
        Err(error) => {
            tracing::warn!(%error, "a project moves to the Trash without its lock");
            Ok(None)
        }
    }
}
