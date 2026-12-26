use super::editor::content;
use crate::random::{Random, for_many};
use es_model::studio::*;
use es_studio::ops::*;
use serde_json::{Value, json};
use std::collections::HashSet;

fn seconds(random: &mut Random, max: i64) -> f64 {
    random.from(0, max * 1000) as f64 / 1000.0
}

fn some_id(random: &mut Random, doc: &EditDocument, prefix: &str) -> String {
    let doc = serde_json::to_value(doc).expect("a document is JSON");
    let list = match prefix {
        "zoom" => &doc["zoom"]["cues"],
        "clip" => &doc["clips"],
        "mask" => &doc["masks"],
        "scene" => &doc["scenes"],
        _ => &doc["markers"],
    };
    let list = list.as_array().expect("a list");
    match list.len() as i64 {
        0 => format!("{prefix}_999"),
        n => list[random.from(0, n - 1) as usize]["id"]
            .as_str()
            .expect("an id")
            .into(),
    }
}

fn some_op(random: &mut Random, doc: &EditDocument) -> Value {
    let start = seconds(random, 20);
    let end = start + seconds(random, 6);
    let source = format!("src_{}", random.from(1, 3));
    let range = json!({"source": source, "start": start, "end": end});
    let output = json!({"start": start, "end": end});
    let time = json!({"source": source, "at": start});
    let percent = random.speed().percent();
    let mut id = |prefix| some_id(random, doc, prefix);
    let (clip, zoom, mask, marker) = (id("clip"), id("zoom"), id("mask"), id("marker"));
    match random.from(0, 19) {
        0 => json!({"op": "cut", "range": range}),
        1 => json!({"op": "cut", "output_range": output}),
        2 => json!({"op": "split", "time": time}),
        3 => json!({"op": "split", "output_at": start}),
        4 => json!({"op": "speed", "range": range, "speed_percent": percent}),
        5 => json!({"op": "speed", "output_range": output, "speed_percent": percent}),
        6 => json!({"op": "trim", "id": clip, "start": start, "end": end}),
        7 => json!({"op": "clip_set", "id": clip, "speed_percent": percent}),
        8 => json!({"op": "clip_add", "range": range, "index": random.from(0, 3)}),
        9 => json!({"op": "clip_move", "id": clip, "index": random.from(0, 5)}),
        10 => json!({"op": "delete_clip", "id": clip}),
        11 => json!({"op": "zoom_add", "range": range, "scale": random.from(1, 5)}),
        12 => json!({"op": "zoom_move", "id": zoom, "range": range}),
        13 => json!({"op": "auto_zoom", "cues": [{"range": range}]}),
        14 => json!({"op": "mask_set", "id": mask, "rect": [0.5, 0, 0.5, 1], "range": range}),
        15 => json!({"op": "marker_set", "id": marker, "time": time}),
        16 => json!({"op": "marker_remove", "id": marker}),
        17 => json!({"op": "scene_set", "range": range, "layout": null}),
        _ => json!({"op": "scene_set", "range": range, "layout": "camera"}),
    }
}

#[test]
fn random_batches_keep_the_document_sound_and_undo_and_redo_bring_every_state_back() {
    let (mut done, mut refused) = (0, 0);
    let mut turn = 0;
    for_many(|random, doc| {
        turn += 1;
        if turn % 8 != 0 {
            return;
        }
        let mut editor = Editor::new(doc).unwrap();
        let mut states = vec![content(editor.document())];
        let mut given: HashSet<String> = HashSet::new();
        for _ in 0..12 {
            if states.len() > 1 && random.from(0, 4) == 0 {
                editor.undo().unwrap();
                states.pop();
            }
            let before = editor.document().clone();
            let ops = (0..random.from(1, 3)).map(|_| some_op(random, &before));
            let batch = super::batch(ops.collect());
            let dry = editor.dry_run(&batch);
            assert_eq!(editor.document(), &before);
            let answer = editor.apply(&batch);
            assert_eq!(answer, dry);
            let Ok(answer) = answer else {
                assert_eq!(editor.document(), &before);
                refused += 1;
                continue;
            };
            done += 1;
            let after = editor.document();
            assert_eq!(after.check(), Ok(()));
            assert_eq!((answer.rev, after.rev), (before.rev + 1, before.rev + 1));
            for id in answer.ops.iter().flat_map(|op| &op.added) {
                assert!(given.insert(id.clone()), "{id} was given twice");
            }
            states.push(content(after));
        }
        for state in states.iter().rev().skip(1) {
            editor.undo().unwrap();
            assert_eq!(&content(editor.document()), state);
        }
        assert_eq!(editor.undo(), None);
        for state in &states[1..] {
            editor.redo().unwrap();
            assert_eq!(&content(editor.document()), state);
        }
    });
    assert!(done > 1000 && refused > 1000, "{done} {refused}");
}
