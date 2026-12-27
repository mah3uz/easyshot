use es_model::streams::{ClickRecord, KeyRecord, PointerRecord};
use es_model::studio::{EditDocument, SourceId};
use es_studio::motion::SourceRecords;
use es_studio::{Planner, TimeMap, frame_size};
use std::path::Path;
use std::sync::Arc;

const LARGEST_SHORT_SIDE: u32 = 1080;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Records {
    pub sources: Vec<Recorded>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    pub source: SourceId,
    pub pointer: Vec<PointerRecord>,
    pub clicks: Vec<ClickRecord>,
    pub keys: Vec<KeyRecord>,
}

impl Records {
    pub fn borrowed(&self) -> Vec<SourceRecords<'_>> {
        self.sources
            .iter()
            .map(|r| SourceRecords {
                source: r.source,
                pointer: &r.pointer,
                clicks: &r.clicks,
                keys: &r.keys,
            })
            .collect()
    }
}

#[derive(Clone)]
pub(super) struct Edit {
    pub doc: Arc<EditDocument>,
    pub records: Arc<Records>,
    pub short_side: u32,
}

pub(super) struct Timeline {
    pub map: TimeMap,
    pub planner: Planner,
}

impl Timeline {
    pub fn new(edit: &Edit, folder: &Path) -> Timeline {
        let size = frame_size(&edit.doc, edit.short_side.min(LARGEST_SHORT_SIDE));
        Timeline {
            map: TimeMap::new(&edit.doc),
            planner: Planner::new(&edit.doc, &edit.records.borrowed(), size, folder),
        }
    }
}
