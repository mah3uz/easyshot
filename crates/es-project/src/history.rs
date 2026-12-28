use crate::error::{Error, Result, reading};
use crate::music;
use crate::save::ProjectFile;
use es_model::studio::EditHistory;
use es_store::edit_history::{self, EDIT_HISTORY};
use es_studio::ops::Editor;
use std::path::Path;
use time::OffsetDateTime;

/// The kept steps, which may belong to another document: `Editor::keep` tells.
pub fn history(dir: &Path) -> Result<Option<EditHistory>> {
    let Some(file) = edit_history::read(dir).map_err(reading(EDIT_HISTORY))? else {
        return Ok(None);
    };
    if let Some(version) = file.newer {
        let file = EDIT_HISTORY;
        return Err(Error::Newer { file, version });
    }
    let mut history = file.history;
    music::as_pieces(dir, &mut history);
    Ok(Some(history))
}

impl ProjectFile {
    pub fn save_history(&self, editor: &Editor) -> Result<EditHistory> {
        let lock = self.held()?;
        let mut history = editor.history(OffsetDateTime::now_utc());
        lock.write_history(&mut history).map_err(Error::Store)?;
        Ok(history)
    }
}
