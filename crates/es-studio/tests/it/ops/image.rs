use super::editor::content;
use super::image_cases::{image_cases, with_images};
use super::{apply, editor};
use crate::motion::close;
use es_model::studio::*;
use es_studio::Planner;
use es_studio::ops::Editor;
use serde_json::{Value, json};
use std::path::Path;

const HD: (u32, u32) = (1920, 1080);

fn images(editor: &Editor) -> &[ImagePiece] {
    &editor.document().images
}

fn done(editor: &mut Editor, op: &Value) {
    apply(editor, json!([op])).expect("the op is made");
}

fn fades(image: &ImagePiece) -> [f64; 2] {
    [image.fade_in, image.fade_out].map(Ticks::to_seconds)
}

/// What is seen of the images in each frame, whatever pieces they are in.
fn seen(editor: &Editor) -> Vec<Vec<(String, f64)>> {
    let planner = Planner::new(editor.document(), &[], HD, Path::new("/project"));
    let of = |frame| {
        let images = planner.plan(frame).images.into_iter();
        let named = images.map(|i| (i.image.to_string_lossy().into_owned(), i.opacity));
        named.collect()
    };
    (0..300).map(of).collect()
}

#[test]
fn every_image_op_is_undone_and_made_again() {
    for case in image_cases() {
        let mut editor = (case.editor)();
        let before = content(editor.document());
        done(&mut editor, &case.right);
        let after = content(editor.document());
        assert_ne!(before, after);
        editor.undo().unwrap();
        assert_eq!(content(editor.document()), before, "{}", case.right);
        editor.redo().unwrap();
        assert_eq!(content(editor.document()), after);
    }
}

#[test]
fn a_new_image_is_half_the_frame_wide_or_as_wide_as_its_height_allows() {
    for (aspect, size, expected) in [
        ("sixteen_nine", (1600, 900), 0.5),
        ("sixteen_nine", (100, 100), 0.5),
        ("sixteen_nine", (900, 1600), 81.0 / 256.0),
        ("nine_sixteen", (900, 1600), 0.5),
        ("nine_sixteen", (1600, 900), 0.5),
    ] {
        let mut editor = editor();
        let style = json!({"op": "style_set", "aspect": aspect});
        done(&mut editor, &style);
        done(
            &mut editor,
            &json!({"op": "image_add", "path": "a.png", "at": 1, "width": size.0, "height": size.1}),
        );
        let image = &images(&editor)[0];
        let ImagePlace::Free { x, y, width } = image.place else {
            panic!("a new image has a place of its own");
        };
        assert_eq!((x, y), (0.5, 0.5));
        close(width, expected, 1e-9);
        assert_eq!((image.length.to_seconds(), fades(image)), (3.0, [0.2, 0.2]));
        assert_eq!((image.opacity, image.corners), (1.0, 0.0));
    }
}

#[test]
fn a_split_image_looks_the_same_in_every_frame_also_under_another() {
    let cuts = [2.4, 4.5, 5.0, 5.017, 7.5];
    for output_at in cuts {
        let mut editor = with_images();
        let set = json!({"op": "image_set", "id": "image_13", "opacity": 0.6, "fade_in": 0.3,
            "fade_out": 0.4});
        done(&mut editor, &set);
        let before = seen(&editor);
        assert_eq!(before[150].len(), 2, "both are seen");
        done(
            &mut editor,
            &json!({"op": "image_split", "id": "image_13", "output_at": output_at}),
        );
        assert_eq!(images(&editor).len(), 3);
        assert_eq!(seen(&editor), before, "cut at {output_at}");
        let [first, second, _] = images(&editor) else {
            panic!("three images");
        };
        assert_eq!((fades(first), fades(second)), ([0.3, 0.0], [0.0, 0.4]));
        editor.undo().unwrap();
        assert_eq!(seen(&editor), before);
    }
}

#[test]
fn a_short_image_shortens_its_fades_but_a_given_fade_must_fit() {
    let mut editor = with_images();
    let set = json!({"op": "image_set", "id": "image_13", "fade_in": 2, "fade_out": 4});
    done(&mut editor, &set);
    let trim = json!({"op": "image_trim", "id": "image_13", "start": 3, "end": 6});
    done(&mut editor, &trim);
    let image = &images(&editor)[0];
    assert_eq!((image.at, image.length), (Ticks(270_000), Ticks(270_000)));
    assert_eq!(fades(image), [2.0, 1.0]);
    let long = json!({"op": "image_set", "id": "image_13", "fade_in": 2.5});
    let error = apply(&mut editor, json!([long])).expect_err("it is refused");
    assert_eq!(
        error,
        "ops[0].fade_in: 2.500 s is out of reach; use a time from 0.000 s to 2.000 s"
    );
    let short = json!({"op": "image_add", "path": "a.png", "width": 9, "height": 9, "at": 0,
        "length": 0.3});
    done(&mut editor, &short);
    assert_eq!(fades(&images(&editor)[2]), [0.2, 0.1]);
}

#[test]
fn a_replaced_file_keeps_the_place_the_times_and_the_look() {
    let mut editor = with_images();
    let before = images(&editor)[0].clone();
    done(
        &mut editor,
        &json!({"op": "image_replace", "id": "image_13", "path": "new.jpg", "width": 10,
            "height": 20}),
    );
    let expected = ImagePiece {
        path: "new.jpg".into(),
        width: 10,
        height: 20,
        ..before
    };
    assert_eq!(images(&editor)[0], expected);
}

/// image_13 is under image_14; image_15 is seen at another time and image_16 lies over all.
#[test]
fn an_image_goes_past_the_next_one_it_is_seen_with() {
    let order = |id: &str, to: &str| {
        let mut editor = with_images();
        let add = |at, length| {
            json!({"op": "image_add", "path": "a.png", "width": 9, "height": 9, "at": at,
                "length": length})
        };
        apply(&mut editor, json!([add(20, 1), add(0, 24)])).unwrap();
        done(
            &mut editor,
            &json!({"op": "image_order", "id": id, "to": to}),
        );
        let ids = images(&editor).iter().map(|i| i.id.number());
        ids.collect::<Vec<_>>()
    };
    assert_eq!(order("image_13", "forward"), [14, 13, 15, 16]);
    assert_eq!(order("image_14", "forward"), [13, 15, 16, 14]);
    assert_eq!(order("image_16", "forward"), [13, 14, 15, 16]);
    assert_eq!(order("image_16", "back"), [13, 14, 16, 15]);
    assert_eq!(order("image_15", "back"), [13, 14, 15, 16]);
    assert_eq!(order("image_13", "to_front"), [14, 15, 16, 13]);
    assert_eq!(order("image_16", "to_back"), [16, 13, 14, 15]);
}
