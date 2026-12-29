use super::each::{Case, case};
use super::{apply, editor};
use es_model::studio::ItemId;
use es_studio::ops::Editor;
use serde_json::{Value, json};

fn step(start: f64, end: f64) -> Value {
    json!({"op": "annotation_add", "range": {"source": "src_1", "start": start, "end": end},
        "shape": {"kind": {"numbered": {"value": 2}}}})
}

/// ann_9 from 3 s to 6 s, ann_13 at another time, ann_14 and ann_15 over ann_9.
fn with_drawings() -> Editor {
    let mut editor = editor();
    let steps = json!([step(8., 9.), step(5., 7.), step(4., 5.)]);
    apply(&mut editor, steps).expect("the drawings are added");
    let mut doc = editor.document().clone();
    doc.rev = 0;
    Editor::new(doc).expect("a sound document")
}

pub fn order_case() -> Case {
    let mut case = case(
        json!({"op": "annotation_order", "id": "ann_9", "to": "forward"}),
        json!({"changed": ["ann_9"]}),
        ("/annotations/2/id", "ann_9".into()),
        json!({"op": "annotation_order", "id": "ann_1", "to": "back"}),
        "ops[0].id: there is no annotation \"ann_1\"; use one of ann_9, ann_13, ann_14, ann_15",
    );
    case.editor = with_drawings;
    case
}

fn order_after(ops: Value) -> Vec<u64> {
    let mut editor = with_drawings();
    apply(&mut editor, ops).expect("the ops are made");
    let drawings = editor.document().annotations.iter();
    drawings.map(|a| a.id.number()).collect()
}

#[test]
fn a_drawing_goes_past_the_next_one_it_is_seen_with() {
    let order =
        |id: &str, to: &str| order_after(json!([{"op": "annotation_order", "id": id, "to": to}]));
    assert_eq!(order("ann_9", "forward"), [13, 14, 9, 15]);
    assert_eq!(order("ann_14", "forward"), [9, 13, 14, 15]);
    assert_eq!(order("ann_14", "back"), [14, 9, 13, 15]);
    assert_eq!(order("ann_9", "to_front"), [13, 14, 15, 9]);
    assert_eq!(order("ann_15", "to_back"), [15, 9, 13, 14]);
}

#[test]
fn a_drawing_only_seen_with_another_in_what_was_cut_away_is_not_passed() {
    let cut = json!({"op": "cut", "range": {"source": "src_1", "start": 5, "end": 6}});
    let forward = json!({"op": "annotation_order", "id": "ann_9", "to": "forward"});
    assert_eq!(order_after(json!([cut, forward])), [13, 14, 15, 9]);
}
