use super::document::EditDocument;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// The undo and redo steps kept beside a document. The last of each list is the next to be taken.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EditHistory {
    pub current: EditDocument,
    pub undo: Vec<HistoryStep>,
    pub redo: Vec<HistoryStep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryStep {
    pub document: EditDocument,
    pub label: Option<String>,
    pub client_id: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub time: OffsetDateTime,
}
