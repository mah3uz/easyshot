use super::{apply, batch, editor, saved};
use es_model::studio::*;
use es_studio::ops::*;
use serde_json::{Value, json};

fn range(start: f64, end: f64) -> Value {
    json!({"source": "src_1", "start": start, "end": end})
}

fn answer(answer: &Answer) -> Value {
    serde_json::to_value(answer).expect("an answer is JSON")
}

#[test]
fn a_batch_whose_last_op_fails_changes_nothing() {
    let mut editor = editor();
    apply(&mut editor, json!([{"op": "zoom_remove", "id": "zoom_7"}])).unwrap();
    editor.undo().unwrap();
    let before = saved(&editor);
    let error = apply(
        &mut editor,
        json!([
            {"op": "source_add", "kind": "imported", "path": "a.mp4", "duration": 5, "width": 9,
             "height": 9, "fps": {"num": 25, "den": 1}},
            {"op": "cut", "output_range": {"start": 1, "end": 2}},
            {"op": "style_set", "padding": 0.2},
            {"op": "mask_set", "id": "mask_8", "rect": [0, 0, 2, 2]},
        ]),
    );
    assert!(error.unwrap_err().starts_with("ops[3].rect: "));
    assert_eq!(saved(&editor), before);
    assert!(editor.undo_step().is_none() && editor.redo_step().is_some());
}

#[test]
fn a_later_op_can_use_the_name_of_an_item_made_before_it() {
    let mut editor = editor();
    apply(
        &mut editor,
        json!([
            {"op": "source_add", "kind": "imported", "path": "a.mp4", "duration": 5, "width": 9,
             "height": 9, "fps": {"num": 25, "den": 1}, "as": "intro"},
            {"op": "clip_add", "range": {"source": "intro", "start": 0, "end": 5}, "as": "c"},
            {"op": "clip_move", "id": "c", "index": 0},
            {"op": "zoom_add", "range": {"source": "intro", "start": 1, "end": 2}, "as": "z1"},
            {"op": "zoom_set", "id": "z1", "scale": 2.5},
        ]),
    )
    .unwrap();
    let doc = editor.document();
    assert_eq!(doc.clips[0].span.source, doc.sources[3].id);
    assert_eq!(doc.zoom.cues[1].span.source, doc.sources[3].id);
    assert_eq!(doc.zoom.cues[1].scale, 2.5);

    let add = |name: &str| json!({"op": "zoom_add", "range": range(5.0, 6.0), "as": name});
    let mut error = |ops: Value| apply(&mut editor, ops).unwrap_err();
    assert_eq!(
        error(json!([{"op": "zoom_remove", "id": "z1"}])),
        "ops[0].id: there is no zoom \"z1\"; use one of zoom_7, zoom_15",
        "a name ends with its batch"
    );
    assert_eq!(
        error(json!([add("a"), {"op": "mask_remove", "id": "a"}])),
        "ops[1].id: there is no mask \"a\"; use one of mask_8"
    );
    assert_eq!(
        error(json!([add("a"), add("a")])),
        "ops[1].as: \"a\" already names zoom_16; use another name"
    );
    assert!(error(json!([add("mask_8")])).starts_with("ops[0].as: \"mask_8\" looks like an id"));
    assert!(error(json!([add("")])).starts_with("ops[0].as: \"\" is not a name"));
}

#[test]
fn a_dry_run_gives_the_same_answer_and_changes_nothing() {
    let mut editor = editor();
    let before = saved(&editor);
    let batch = batch(json!([
        {"op": "cut", "range": range(2.0, 4.0)},
        {"op": "zoom_add", "range": range(5.01, 6.0)},
    ]));
    let dry = editor.dry_run(&batch).unwrap();
    assert_eq!(saved(&editor), before);
    assert_eq!(editor.undo_step(), None);
    assert_eq!(editor.apply(&batch).unwrap(), dry);
    assert_eq!(
        answer(&dry),
        json!({
            "rev": 1,
            "ops": [
                {"changed": ["clip_4"], "added": ["clip_13"], "range": range(2.0, 4.0),
                 "output": [{"start": 2.0, "end": 4.0}]},
                {"added": ["zoom_14"], "range": range(5.0, 6.0)},
            ],
            "length_before": 24.0,
            "length_after": 22.0,
            "warnings": ["mask_8 is not seen: no clip shows its part of the source"],
        })
    );
}

#[test]
fn a_batch_for_an_older_document_is_refused_with_both_numbers() {
    let mut editor = editor();
    let mut late = batch(json!([{"op": "denoise_set", "enabled": true}]));
    late.base_rev = Some(0);
    assert_eq!(editor.apply(&late).unwrap().rev, 1);
    let error = editor.apply(&late).unwrap_err();
    assert_eq!(
        error,
        ApplyError::Stale {
            given: 0,
            current: 1
        }
    );
    assert_eq!(
        error.to_string(),
        "base_rev: the document is now at 1, not 0; read it again"
    );
    assert_eq!(editor.dry_run(&late), Err(error));
    assert_eq!(editor.document().rev, 1);
    let empty = editor.apply(&Batch::default()).unwrap_err().to_string();
    assert_eq!(empty, "ops: the list is empty; give at least one op");
}

#[test]
fn a_part_of_a_source_is_cut_wherever_it_plays() {
    let mut editor = editor();
    apply(
        &mut editor,
        json!([{"op": "clip_add", "range": range(0.0, 10.0)}]),
    )
    .unwrap();
    let done = apply(
        &mut editor,
        json!([{"op": "cut", "range": range(4.0, 6.0)}]),
    )
    .unwrap();
    let ms = Ticks::from_millis;
    assert_eq!(
        done.ops[0].times.output,
        [
            OutputSpan {
                start: ms(4000),
                end: ms(6000)
            },
            OutputSpan {
                start: ms(28_000),
                end: ms(30_000)
            },
        ]
    );
    assert_eq!(done.length_before - done.length_after, ms(4000));
    let screen = editor.document().sources[0].id;
    let cut = SourceSpan {
        source: screen,
        start: ms(4000),
        end: ms(6000),
    };
    let map = es_studio::TimeMap::new(editor.document());
    assert_eq!(map.spans_of(cut).count(), 0);
    let error = apply(
        &mut editor,
        json!([{"op": "cut", "range": range(4.0, 6.0)}]),
    );
    assert_eq!(
        error.unwrap_err(),
        "ops[0].range: no clip shows 4.000 s to 6.000 s of src_1; use a part that is in the video"
    );
    let twice = json!([{"op": "split", "time": {"source": "src_1", "at": 2}}]);
    assert_eq!(
        apply(&mut editor, twice).unwrap_err(),
        "ops[0].time: that moment plays more than once; \
         use output_at with one of 2.000 s, 24.000 s"
    );
}

#[test]
fn a_speed_goes_to_exactly_the_part_asked_for() {
    let mut editor = editor();
    let speed = |start: f64, end: f64| json!([{"op": "speed", "output_range": {"start": start, "end": end}, "speed_percent": 400}]);
    apply(&mut editor, speed(8.0, 17.0)).unwrap();
    let speeds: Vec<(i64, u32)> = editor
        .document()
        .clips
        .iter()
        .map(|c| {
            (
                c.span.length().0 / Ticks::PER_SECOND,
                c.speed_percent.percent(),
            )
        })
        .collect();
    assert_eq!(speeds, [(8, 100), (2, 400), (12, 400), (1, 400), (7, 100)]);
    let whole = apply(&mut editor, speed(0.0, 18.75)).unwrap();
    assert!(whole.ops[0].added.is_empty(), "the edges are there already");
}

#[test]
fn a_scene_takes_the_place_of_what_was_there_and_null_empties_it() {
    let mut editor = editor();
    let set = |start: f64, end: f64, layout: Value| json!([{"op": "scene_set", "range": range(start, end), "layout": layout}]);
    let scenes = |editor: &Editor| -> Vec<(String, i64, i64, Layout)> {
        let second = Ticks::PER_SECOND;
        let mut scenes: Vec<_> = editor
            .document()
            .scenes
            .iter()
            .map(|s| {
                (
                    s.id.to_string(),
                    s.span.start.0 / second,
                    s.span.end.0 / second,
                    s.layout,
                )
            })
            .collect();
        scenes.sort_by_key(|s| s.1);
        scenes
    };
    let scene = |id: &str, start, end, layout| (id.to_string(), start, end, layout);
    apply(&mut editor, set(6.0, 12.0, "pip".into())).unwrap();
    apply(&mut editor, set(2.0, 4.0, Value::Null)).unwrap();
    assert_eq!(
        scenes(&editor),
        [
            scene("scene_12", 0, 2, Layout::Camera),
            scene("scene_14", 4, 6, Layout::Camera),
            scene("scene_13", 6, 12, Layout::Pip),
        ]
    );
    apply(&mut editor, set(6.0, 12.0, "screen".into())).unwrap();
    apply(&mut editor, set(0.0, 5.0, "screen".into())).unwrap();
    assert_eq!(
        scenes(&editor),
        [
            scene("scene_15", 0, 5, Layout::Screen),
            scene("scene_14", 5, 6, Layout::Camera),
            scene("scene_13", 6, 12, Layout::Screen),
        ],
        "the same range keeps its id"
    );
    let other = json!([{"op": "scene_set", "layout": "pip",
        "range": {"source": "src_2", "start": 0, "end": 9}}]);
    apply(&mut editor, other).unwrap();
    assert_eq!(editor.document().scenes.len(), 4);
}

#[test]
fn automatic_zooms_are_made_anew_but_never_one_that_someone_changed() {
    let mut editor = editor();
    let auto = |start: f64| json!({"range": range(start, start + 1.0)});
    apply(
        &mut editor,
        json!([{"op": "auto_zoom", "cues": [auto(4.0), auto(6.0), auto(8.0)]}]),
    )
    .unwrap();
    apply(
        &mut editor,
        json!([
            {"op": "zoom_set", "id": "zoom_13", "scale": 3},
            {"op": "zoom_move", "id": "zoom_14", "range": range(6.5, 7.5)},
        ]),
    )
    .unwrap();
    let again = json!([{"op": "auto_zoom", "cues": []}]);
    apply(&mut editor, again.clone()).unwrap();
    let ids = |e: &Editor| -> Vec<String> {
        e.document()
            .zoom
            .cues
            .iter()
            .map(|c| c.id.to_string())
            .collect()
    };
    assert_eq!(ids(&editor), ["zoom_7", "zoom_13", "zoom_14"]);
    apply(
        &mut editor,
        json!([{"op": "zoom_set", "id": "zoom_13", "locked": false}]),
    )
    .unwrap();
    apply(&mut editor, again).unwrap();
    assert_eq!(ids(&editor), ["zoom_7", "zoom_14"]);
}

#[test]
fn times_go_to_the_nearest_frame_and_the_end_of_a_source_stays() {
    let mut editor = editor();
    let mut echo = |start: f64, end: f64| {
        let add = json!([{"op": "zoom_add", "range": range(start, end)}]);
        apply(&mut editor, add).map(|a| answer(&a)["ops"][0]["range"].clone())
    };
    assert_eq!(echo(5.016, 5.05).unwrap(), range(5.0, 5.067));
    assert_eq!(
        echo(5.0, 5.067).unwrap(),
        range(5.0, 5.067),
        "an echo is stable"
    );
    assert_eq!(
        echo(5.0, 5.01).unwrap_err(),
        "ops[0].range.end: 5.000 s is not at least one frame after the start, 5.000 s"
    );
    assert!(echo(18.0, 20.002).is_err());
    assert_eq!(echo(18.0, 20.0).unwrap(), range(18.0, 20.0));
    let doc = editor.document();
    let last = doc.zoom.cues.last().unwrap();
    assert_eq!(last.span.end, doc.sources[0].duration);
}

#[test]
fn the_end_of_a_source_can_be_given_as_it_is_echoed() {
    let mut doc = EditDocument::default();
    let source = Source {
        id: doc.next_id.mint(),
        kind: SourceKind::Recorded,
        path: "a.mkv".into(),
        camera_path: None,
        duration: Ticks(900_060),
        width: 1,
        height: 1,
        rotation: 0,
        fps: FrameRate::FPS_30,
        offsets: Offsets::default(),
    };
    doc.sources.push(source);
    let mut editor = Editor::new(doc).unwrap();
    apply(
        &mut editor,
        json!([{"op": "clip_add", "range": range(0.0, 10.001)}]),
    )
    .unwrap();
    assert_eq!(editor.document().clips[0].span.end, Ticks(900_060));
}

#[test]
fn a_warning_is_given_once_when_an_edit_takes_something_out_of_sight() {
    let mut editor = editor();
    apply(
        &mut editor,
        json!([
            {"op": "cover_set", "time": {"source": "src_1", "at": 13}},
            {"op": "range_set", "range": {"start": {"source": "src_1", "at": 1},
                "end": {"source": "src_1", "at": 14}}},
        ]),
    )
    .unwrap();
    let texts = |a: &Answer| {
        a.warnings
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    let done = apply(&mut editor, json!([{"op": "delete_clip", "id": "clip_6"}])).unwrap();
    assert_eq!(
        texts(&done),
        [
            "the cover frame is not in any clip",
            "the export range does not fit the video: the end of the range is not in any clip",
        ]
    );
    let done = apply(
        &mut editor,
        json!([
            {"op": "mono_set", "enabled": true},
            {"op": "zoom_add", "range": range(2.0, 5.0)},
        ]),
    )
    .unwrap();
    assert_eq!(texts(&done), ["zoom_7 and zoom_13 overlap"]);
    let done = apply(&mut editor, json!([{"op": "mono_set", "enabled": false}])).unwrap();
    assert_eq!(texts(&done), Vec::<String>::new());
}

#[test]
fn a_number_that_json_cannot_hold_never_enters_the_document() {
    let mut editor = editor();
    let before = saved(&editor);
    for bad in [f64::NAN, f64::INFINITY] {
        let mut shape = editor.document().annotations[0].shape.clone();
        shape.x = bad;
        let mut op = AnnotationSet::new(editor.document().annotations[0].id);
        op.shape = Some((&shape).into());
        let error = editor.apply(&Batch::new([op.into()])).unwrap_err();
        assert_eq!(
            error.to_string(),
            "ops[0]: a number is not finite; use ordinary numbers"
        );
    }
    assert_eq!(saved(&editor), before);
}

#[test]
fn a_file_that_is_taken_away_or_replaced_keeps_the_other_settings_right() {
    let mut editor = editor();
    let mut run = |op: Value| {
        apply(&mut editor, json!([op]))?;
        Ok::<_, String>(editor.document().style.watermark.clone())
    };
    run(json!({"op": "watermark_set", "image": "a.png", "opacity": 0.6})).unwrap();
    let mark = run(json!({"op": "watermark_set", "image": "b.png"}))
        .unwrap()
        .unwrap();
    assert_eq!((mark.image.to_str(), mark.opacity), (Some("b.png"), 0.6));
    assert_eq!(
        run(json!({"op": "watermark_set", "image": null, "opacity": 1})).unwrap_err(),
        "ops[0].image: is null, which allows no other field"
    );
    assert_eq!(run(json!({"op": "watermark_set", "image": null})), Ok(None));
}

#[test]
fn music_set_never_writes_music_and_takes_away_only_what_an_old_project_left() {
    let mut editor = editor();
    for op in [
        json!({"op": "music_set", "path": "a.ogg"}),
        json!({"op": "music_set", "volume": 1}),
        json!({"op": "music_set", "path": null}),
    ] {
        let error = apply(&mut editor, json!([op])).unwrap_err();
        assert!(error.starts_with("ops[0].op: music is one of"), "{error}");
        assert_eq!(editor.document().rev, 0);
    }
    let mut doc = editor.document().clone();
    let music = Music::new("a.ogg".into());
    doc.audio.music = Some(music.clone());
    let mut editor = Editor::new(doc).unwrap();
    let both = json!([{"op": "music_set", "path": null, "volume": 1}]);
    apply(&mut editor, both).unwrap_err();
    assert_eq!(editor.document().audio.music, Some(music));
    apply(&mut editor, json!([{"op": "music_set", "path": null}])).unwrap();
    assert_eq!(editor.document().audio.music, None);
}

#[test]
fn a_document_out_of_ids_refuses_every_new_item() {
    let mut doc = editor().document().clone();
    doc.next_id = serde_json::from_value(IdCounter::MAX.into()).unwrap();
    let mut editor = Editor::new(doc).unwrap();
    for op in [
        json!({"op": "zoom_add", "range": range(5.0, 6.0)}),
        json!({"op": "split", "output_at": 3}),
        json!({"op": "scene_set", "range": range(3.0, 4.0), "layout": null}),
    ] {
        let error = apply(&mut editor, json!([op])).unwrap_err();
        assert!(error.ends_with("the document has no ids left"), "{error}");
    }
}
