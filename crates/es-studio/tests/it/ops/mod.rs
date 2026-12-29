mod batch;
mod drawing;
mod each;
mod editor;
mod image;
mod image_cases;
mod json;
mod random;
mod sound;
mod sound_cases;
mod sound_repeat;

use crate::random::{add, empty};
use es_model::studio::*;
use es_studio::ops::*;
use serde_json::{Value, json};

/// 24 s of video: src_1 from 0 to 10, src_2 from 0 to 12 at 200 %, src_1 from 12 to 20.
pub fn editor() -> Editor {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 0, 0..10_000, 100);
    add(&mut doc, 1, 0..12_000, 200);
    add(&mut doc, 0, 12_000..20_000, 100);
    let screen = doc.sources[0].id;
    doc.audio.tracks.push(SoundTrack::new(screen, 0, None));
    let mut editor = Editor::new(doc).expect("a sound document");
    let range = |start, end| json!({"source": "src_1", "start": start, "end": end});
    let ops = json!([
        {"op": "zoom_add", "range": range(1, 3)},
        {"op": "mask_add", "range": range(2, 4), "rect": [0.1, 0.2, 0.3, 0.1],
         "effect": {"blur": {"amount": 0.5}}},
        {"op": "annotation_add", "range": range(3, 6),
         "shape": {"x": 5, "y": 6, "kind": {"arrow": {"color": "#00ff00", "stroke_width": 3}}}},
        {"op": "title_card_add", "range": range(0, 2), "text": {"text": "Hello", "font_size": 90}},
        {"op": "marker_add", "time": {"source": "src_1", "at": 5}, "name": "five"},
        {"op": "scene_set", "range": range(0, 9), "layout": "camera", "transition": "fade"},
    ]);
    apply(&mut editor, ops).expect("the items are added");
    let mut doc = editor.document().clone();
    doc.rev = 0;
    Editor::new(doc).expect("a sound document")
}

fn read(ops: Value) -> Result<Batch, OpError> {
    let mut batch = json!({});
    batch["ops"] = ops;
    Batch::from_value(batch)
}

pub fn batch(ops: Value) -> Batch {
    read(ops).expect("a batch")
}

pub fn apply(editor: &mut Editor, ops: Value) -> Result<Answer, String> {
    let batch = read(ops).map_err(|e| e.to_string())?;
    editor.apply(&batch).map_err(|e| e.to_string())
}

pub fn saved(editor: &Editor) -> String {
    serde_json::to_string(editor.document()).expect("a document is JSON")
}
