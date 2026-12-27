use super::{apply, batch, editor, saved};
use es_model::studio::*;
use es_studio::ops::*;
use serde_json::{Value, json};

fn drag(editor: &Editor, client: &str, start: f64) -> Batch {
    let range = json!({"source": "src_1", "start": start, "end": start + 2.0});
    Batch {
        base_rev: Some(editor.document().rev),
        client_id: Some(client.into()),
        label: Some("Drag zoom".into()),
        ..batch(json!([{"op": "zoom_move", "id": "zoom_7", "range": range}]))
    }
}

fn zoom_start(editor: &Editor) -> i64 {
    editor.document().zoom.cues[0].span.start.0 / Ticks::PER_SECOND
}

/// The document without what an undo does not bring back.
pub fn content(doc: &EditDocument) -> String {
    let doc = EditDocument {
        rev: 0,
        next_id: IdCounter::default(),
        ..doc.clone()
    };
    serde_json::to_string(&doc).expect("a document is JSON")
}

#[test]
fn a_batch_is_one_step_with_its_label() {
    let mut editor = editor();
    let before = content(editor.document());
    let mut two = batch(json!([
        {"op": "mono_set", "enabled": true},
        {"op": "denoise_set", "enabled": true},
    ]));
    two.label = Some("Agent edit".into());
    two.client_id = Some("agent".into());
    editor.apply(&two).unwrap();
    let step = StepInfo {
        label: two.label,
        client_id: two.client_id,
    };
    assert_eq!(editor.undo_step(), Some(&step));
    let after = content(editor.document());
    assert_eq!(editor.undo(), Some(step.clone()));
    assert_eq!(
        (content(editor.document()), editor.document().rev),
        (before, 2)
    );
    assert_eq!(editor.undo(), None);
    assert_eq!(editor.redo_step(), Some(&step));
    assert_eq!(editor.redo(), Some(step));
    assert_eq!(
        (content(editor.document()), editor.document().rev),
        (after, 3)
    );
    assert_eq!(editor.redo(), None);
    assert_eq!(editor.document().rev, 3);
}

#[test]
fn an_undone_id_is_not_given_out_again() {
    let mut editor = editor();
    let add = json!([{"op": "marker_add", "time": {"source": "src_1", "at": 1}, "name": ""}]);
    let first = apply(&mut editor, add.clone()).unwrap();
    editor.undo().unwrap();
    let second = apply(&mut editor, add).unwrap();
    assert_eq!(
        (&first.ops[0].added[..], &second.ops[0].added[..]),
        (
            &["marker_13".to_string()][..],
            &["marker_14".to_string()][..]
        )
    );
    assert_eq!(editor.redo_step(), None, "a new edit ends the redo");
}

#[test]
fn the_oldest_steps_go_when_there_are_too_many() {
    let mut editor = editor();
    for i in 0..MAX_UNDO + 5 {
        apply(
            &mut editor,
            json!([{"op": "style_set", "padding": i as f64 / 1000.0}]),
        )
        .unwrap();
    }
    let undone = std::iter::from_fn(|| editor.undo()).count();
    assert_eq!(undone, MAX_UNDO);
    assert_eq!(editor.document().style.padding, 0.004);
    assert_eq!(std::iter::from_fn(|| editor.redo()).count(), MAX_UNDO);
    assert_eq!(editor.document().style.padding, 0.204);
}

#[test]
fn a_drag_is_one_step_that_starts_from_where_it_began() {
    let mut editor = editor();
    let before = content(editor.document());
    editor.apply(&drag(&editor, "window", 2.0)).unwrap();
    for (i, start) in [3.0, 4.0, 5.0].into_iter().enumerate() {
        let done = editor
            .replace_last(&drag(&editor, "window", start))
            .unwrap();
        assert_eq!(done.rev, i as u64 + 2);
        assert_eq!(editor.document().rev, done.rev);
        assert_eq!(done.ops[0].changed, ["zoom_7"]);
    }
    assert_eq!(zoom_start(&editor), 5);

    let shown = saved(&editor);
    editor
        .replace_last(&drag(&editor, "window", 19.0))
        .unwrap_err();
    assert_eq!(
        saved(&editor),
        shown,
        "a refused move leaves the last good one"
    );

    editor.undo().unwrap();
    assert_eq!(content(editor.document()), before);
    assert_eq!(editor.undo(), None);
}

#[test]
fn a_drag_that_makes_an_item_never_gives_its_id_twice() {
    let mut editor = editor();
    let add = |editor: &Editor, end: f64| Batch {
        base_rev: Some(editor.document().rev),
        client_id: Some("window".into()),
        ..batch(json!([{"op": "zoom_add",
            "range": {"source": "src_1", "start": 5, "end": end}}]))
    };
    let first = editor.apply(&add(&editor, 6.0)).unwrap();
    let second = editor.replace_last(&add(&editor, 7.0)).unwrap();
    assert_eq!(first.ops[0].added, ["zoom_13"]);
    assert_eq!(second.ops[0].added, ["zoom_14"]);
    assert_eq!(editor.document().zoom.cues.len(), 2);
}

#[test]
fn a_drag_never_replaces_what_someone_else_did() {
    let mut editor = editor();
    let window = drag(&editor, "window", 2.0);
    let not_yours = |client: &str| {
        let client_id = Some(client.to_string());
        Err(ApplyError::NotYourStep { client_id })
    };
    assert_eq!(
        editor.replace_last(&window),
        not_yours("window"),
        "there is no step"
    );

    editor.apply(&window).unwrap();
    let next = drag(&editor, "window", 3.0);
    let agent = Batch {
        client_id: Some("agent".into()),
        ..batch(json!([{"op": "mono_set", "enabled": true}]))
    };
    editor.apply(&agent).unwrap();
    let before = saved(&editor);
    let stale = ApplyError::Stale {
        given: 1,
        current: 2,
    };
    assert_eq!(editor.replace_last(&next), Err(stale));
    assert_eq!(
        editor.replace_last(&drag(&editor, "window", 3.0)),
        not_yours("window"),
        "even with the new rev"
    );
    let mut nobody = drag(&editor, "window", 3.0);
    nobody.client_id = None;
    assert!(editor.replace_last(&nobody).is_err());
    let mut blind = drag(&editor, "agent", 3.0);
    blind.base_rev = None;
    assert_eq!(editor.replace_last(&blind), Err(ApplyError::NoBaseRev));
    assert_eq!(saved(&editor), before);
}

#[test]
fn a_drag_ends_with_an_undo() {
    let mut editor = editor();
    editor.apply(&drag(&editor, "window", 2.0)).unwrap();
    editor.apply(&drag(&editor, "window", 3.0)).unwrap();
    editor.undo().unwrap();
    let late = drag(&editor, "window", 4.0);
    assert!(editor.replace_last(&late).is_err());
    assert_eq!(zoom_start(&editor), 2);
    editor.redo().unwrap();
    assert!(editor.replace_last(&drag(&editor, "window", 4.0)).is_err());
    assert_eq!(zoom_start(&editor), 3);
}

#[test]
fn an_editor_opens_only_a_sound_document() {
    let mut doc = editor().document().clone();
    doc.rev = u64::MAX;
    assert_eq!(Editor::new(doc.clone()).unwrap_err()[0].path, "rev");
    doc.rev = 0;
    doc.style.padding = 9.0;
    assert_eq!(Editor::new(doc).unwrap_err()[0].path, "style.padding");
    let _: Value = serde_json::from_str(&saved(&editor())).unwrap();
}

#[test]
fn a_preset_is_one_undo_step_and_leaves_what_belongs_to_the_video() {
    let mut editor = editor();
    apply(
        &mut editor,
        json!([{"op": "crop_set", "rect": [0.0, 0.1, 1.0, 0.8]}]),
    )
    .unwrap();
    let before = editor.document().clone();
    let mut look = Look::default();
    look.style.background = es_model::BackgroundStyle::None;
    look.zoom.speed = ZoomSpeed::Fast;
    look.camera.mirror = true;
    let preset = PresetContent::Look(Box::new(look.clone()));
    editor
        .apply(&Batch::new([PresetApply { preset }.into()]))
        .unwrap();
    let after = editor.document().clone();
    assert_eq!(Look::of(&after, std::path::Path::new("")), look);
    assert_eq!(after.zoom.cues, before.zoom.cues);
    assert_eq!((after.crop, &after.clips), (before.crop, &before.clips));

    editor.undo().unwrap();
    let undone = EditDocument {
        rev: before.rev,
        ..editor.document().clone()
    };
    assert_eq!(undone, before);
    assert_eq!(editor.undo_step().map(|_| ()), Some(()));
}

#[test]
fn kept_steps_carry_on_in_another_editor_and_only_on_their_own_document() {
    let mut first = editor();
    let step = StepInfo {
        label: None,
        client_id: None,
    };
    apply(&mut first, json!([{"op": "mono_set", "enabled": true}])).unwrap();
    let kept = first.history(time::OffsetDateTime::UNIX_EPOCH);

    let mut other = Editor::new(first.document().clone()).unwrap();
    assert!(other.keep(kept.clone()));
    assert_eq!(other.undo(), Some(step));
    assert_eq!(
        other.history(time::OffsetDateTime::UNIX_EPOCH).redo.len(),
        1
    );

    let mut elsewhere = editor();
    assert!(!elsewhere.keep(kept));
    assert_eq!(elsewhere.undo(), None);
}
