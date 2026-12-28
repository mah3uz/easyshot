use super::each::{Case, case};
use super::{apply, editor};
use es_studio::ops::Editor;
use serde_json::{Value, json};

/// The video of `editor` with image_13 from 2 s to 8 s and image_14 over it from 4 s to 7 s.
pub fn with_images() -> Editor {
    let mut editor = editor();
    let images = json!([
        {"op": "image_add", "path": "logo.png", "width": 800, "height": 600, "at": 2, "length": 6},
        {"op": "image_add", "path": "end.webp", "width": 600, "height": 800, "at": 4},
    ]);
    apply(&mut editor, images).expect("the images are added");
    let mut doc = editor.document().clone();
    doc.rev = 0;
    Editor::new(doc).expect("a sound document")
}

fn on_images(
    right: Value,
    answer: Value,
    leaves: (&'static str, Value),
    wrong: Value,
    error: &'static str,
) -> Case {
    let mut case = case(right, answer, leaves, wrong, error);
    case.editor = with_images;
    case
}

pub fn image_cases() -> Vec<Case> {
    let output = |start: f64, end: f64| json!([{"start": start, "end": end}]);
    vec![
        case(
            json!({"op": "image_add", "path": "logo.png", "width": 800, "height": 600, "at": 2,
                "length": 4, "place": {"free": {"x": 0.2, "y": 0.3, "width": 0.1}}}),
            json!({"added": ["image_13"], "output": output(2.0, 6.0)}),
            ("/images/0/place/x", 0.2.into()),
            json!({"op": "image_add", "path": "logo.png", "width": 800, "height": 600, "at": 2,
                "place": {"free": {"x": 0.2, "y": 0.3, "width": 5}}}),
            "ops[0].place.free.width: 5 is out of range; use a number from 0.001 to 4",
        ),
        on_images(
            json!({"op": "image_replace", "id": "image_13", "path": "new.jpg", "width": 100,
                "height": 200}),
            json!({"changed": ["image_13"]}),
            ("/images/0/path", "new.jpg".into()),
            json!({"op": "image_replace", "id": "image_13", "path": "new.jpg", "width": 0,
                "height": 200}),
            "ops[0].width: 0 is out of range; use a number from 1 to 32768",
        ),
        on_images(
            json!({"op": "image_move", "id": "image_13", "at": 30.5}),
            json!({"changed": ["image_13"], "output": output(30.5, 36.5)}),
            ("/images/0/at", 2_745_000.into()),
            json!({"op": "image_move", "id": "image_13", "at": -1}),
            "ops[0].at: -1.000 s is out of range; use a time from 0.000 s to 3600000.000 s",
        ),
        on_images(
            json!({"op": "image_trim", "id": "image_13", "start": 3}),
            json!({"changed": ["image_13"], "output": output(3.0, 8.0)}),
            ("/images/0/length", 450_000.into()),
            json!({"op": "image_trim", "id": "image_13", "start": 7.95}),
            "ops[0].start: 7.950 s is out of reach; use a time from 0.000 s to 7.880 s",
        ),
        on_images(
            json!({"op": "image_split", "id": "image_13", "output_at": 5}),
            json!({"changed": ["image_13"], "added": ["image_15"], "output_at": 5.0}),
            ("/images/1/id", "image_15".into()),
            json!({"op": "image_split", "id": "image_13", "output_at": 1}),
            "ops[0].output_at: 1.000 s is out of reach; use a time from 2.120 s to 7.880 s",
        ),
        on_images(
            json!({"op": "image_set", "id": "image_13", "place": "fill", "opacity": 0.5,
                "corners": 0.1, "fade_in": 1}),
            json!({"changed": ["image_13"], "output": output(2.0, 8.0)}),
            ("/images/0/place/type", "fill".into()),
            json!({"op": "image_set", "id": "image_13", "fade_out": 7}),
            "ops[0].fade_out: 7.000 s is out of reach; use a time from 0.000 s to 5.800 s",
        ),
        on_images(
            json!({"op": "image_duplicate", "id": "image_13", "as": "again"}),
            json!({"added": ["image_15"], "output": output(8.0, 14.0)}),
            ("/images/1/at", 720_000.into()),
            json!({"op": "image_duplicate", "id": "image_1"}),
            "ops[0].id: there is no image \"image_1\"; use one of image_13, image_14",
        ),
        on_images(
            json!({"op": "image_order", "id": "image_13", "to": "forward"}),
            json!({"changed": ["image_13"]}),
            ("/images/1/id", "image_13".into()),
            json!({"op": "image_order", "id": "image_13", "to": "up"}),
            "ops[0].to: unknown variant `up`, expected one of `forward`, `back`, `to_front`, \
             `to_back`",
        ),
        on_images(
            json!({"op": "image_remove", "id": "image_13"}),
            json!({"removed": ["image_13"]}),
            ("/images/0/id", "image_14".into()),
            json!({"op": "image_remove", "id": "sound_1"}),
            "ops[0].id: there is no image \"sound_1\"; use one of image_13, image_14",
        ),
    ]
}
