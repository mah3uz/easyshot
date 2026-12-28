use crate::random::{Random, add, empty, for_many, shortest_at};
use es_model::studio::*;
use es_studio::TimeMap;
use es_studio::ops::{Batch, Editor};
use serde_json::{Value, json};

const FINE: i64 = 700;

fn put(doc: &mut EditDocument, at: Ticks) {
    if doc.audio.files.is_empty() {
        let id = doc.next_id.mint();
        doc.audio.files.push(SoundFile {
            id,
            path: "song.ogg".into(),
            duration: Ticks::from_millis(60_000),
        });
    }
    let media = SoundMedia::File {
        file: doc.audio.files[0].id,
    };
    let id = doc.next_id.mint();
    let end = Ticks::from_millis(500);
    let piece = SoundPiece::new(id, media, Ticks::ZERO, end, at);
    doc.audio.pieces.push(piece);
}

fn put_image(doc: &mut EditDocument, at: Ticks) {
    let id = doc.next_id.mint();
    let image = ImagePiece::new(id, "logo.png".into(), (400, 100), at, 1.5);
    doc.images.push(image);
}

/// Three clips of 10 s in 30 fps: src_1 from 0, src_2 from 0 and src_1 from 12.
fn video() -> EditDocument {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 0, 0..10_000, 100);
    add(&mut doc, 1, 0..10_000, 100);
    add(&mut doc, 0, 12_000..20_000, 100);
    doc
}

fn try_apply(editor: &mut Editor, ops: &Value) -> bool {
    let batch = Batch::from_value(json!({ "ops": ops })).expect("a batch");
    editor.apply(&batch).is_ok()
}

fn places(doc: &EditDocument) -> Vec<i64> {
    let of = |p: &SoundPiece| {
        assert_eq!(p.at.0 % 3000, FINE, "the part finer than a frame is kept");
        p.at.0 / 3000
    };
    let images: Vec<Ticks> = doc.images.iter().map(|i| i.at).collect();
    let sounds: Vec<Ticks> = doc.audio.pieces.iter().map(|p| p.at).collect();
    assert_eq!(images, sounds, "an image goes where a sound goes");
    doc.audio.pieces.iter().map(of).collect()
}

/// The frames where pieces are after the ops, from the frames where they were.
fn followed(doc: EditDocument, frames: &[i64], ops: &Value) -> Vec<i64> {
    let mut doc = doc;
    for frame in frames {
        put(&mut doc, Ticks(frame * 3000 + FINE));
        put_image(&mut doc, Ticks(frame * 3000 + FINE));
    }
    let mut editor = Editor::new(doc).expect("a sound document");
    assert!(try_apply(&mut editor, ops));
    let after = places(editor.document());
    editor.undo().expect("a step");
    assert_eq!(
        places(editor.document()),
        frames,
        "an undo brings them back"
    );
    editor.redo().expect("a step");
    assert_eq!(places(editor.document()), after);
    after
}

fn cut(start: f64, end: f64) -> Value {
    json!({"op": "cut", "output_range": {"start": start, "end": end}})
}

#[test]
fn a_piece_keeps_its_picture_when_video_before_it_is_cut() {
    let ops = json!([cut(1.0, 3.0)]);
    let at = [15, 90, 150, 450];
    assert_eq!(followed(video(), &at, &ops), [15, 30, 90, 390]);
}

#[test]
fn a_piece_whose_picture_is_cut_away_starts_at_the_join() {
    let inside = [30, 60, 89, 90];
    let ops = json!([cut(1.0, 3.0)]);
    assert_eq!(followed(video(), &inside, &ops), [30, 30, 30, 30]);
    let across = json!([cut(9.0, 21.0)]);
    assert_eq!(
        followed(video(), &[280, 400, 620, 640], &across),
        [270, 270, 270, 280]
    );
    let from_the_start = json!([cut(0.0, 3.0)]);
    assert_eq!(followed(video(), &[40, 100], &from_the_start), [0, 10]);
}

#[test]
fn a_piece_does_not_jump_to_another_clip_that_shows_its_picture_too() {
    let mut doc = video();
    add(&mut doc, 0, 0..10_000, 100);
    let ops = json!([cut(1.0, 3.0)]);
    assert_eq!(followed(doc, &[60, 90], &ops), [30, 30]);
}

#[test]
fn a_split_and_a_new_order_take_each_piece_along() {
    let split = json!([{"op": "split", "output_at": 5}]);
    let at = [149, 150, 200, 299];
    assert_eq!(followed(video(), &at, &split), at);

    let moved = json!([
        {"op": "split", "output_at": 5, "as": "later"},
        {"op": "clip_move", "id": "later", "index": 3},
    ]);
    assert_eq!(
        followed(video(), &[149, 150, 200, 300], &moved),
        [149, 690, 740, 150],
        "the second op starts from where the first left them"
    );
}

#[test]
fn a_piece_keeps_its_picture_when_its_clip_changes_speed() {
    let doc = video();
    let first = doc.clips[0].id;
    let fast = json!([{"op": "clip_set", "id": first, "speed_percent": 200}]);
    assert_eq!(
        followed(doc, &[100, 298, 300, 450], &fast),
        [50, 149, 150, 300]
    );

    let part =
        json!([{"op": "speed", "output_range": {"start": 2, "end": 4}, "speed_percent": 50}]);
    assert_eq!(
        followed(video(), &[59, 60, 90, 119, 120, 300], &part),
        [59, 60, 120, 178, 180, 360]
    );
}

#[test]
fn a_trim_moves_a_piece_with_its_picture_or_to_the_join() {
    let doc = video();
    let first = doc.clips[0].id;
    let trim = json!([{"op": "trim", "id": first, "start": 2, "end": 8}]);
    assert_eq!(
        followed(doc, &[30, 60, 100, 239, 240, 270, 310], &trim),
        [0, 0, 40, 179, 180, 180, 190]
    );
}

#[test]
fn a_deleted_clip_leaves_its_pieces_to_the_next_one_or_the_end() {
    let doc = video();
    let ids: Vec<ClipId> = doc.clips.iter().map(|c| c.id).collect();
    let delete = |id: ClipId| json!({"op": "delete_clip", "id": id});
    let at = [100, 400, 700];
    let doc = || video();
    assert_eq!(
        followed(doc(), &at, &json!([delete(ids[1])])),
        [100, 300, 400]
    );
    assert_eq!(
        followed(doc(), &at, &json!([delete(ids[2])])),
        [100, 400, 600]
    );
    let both = json!([delete(ids[1]), delete(ids[2])]);
    assert_eq!(followed(doc(), &at, &both), [100, 300, 300]);
    let all = json!([delete(ids[0]), delete(ids[1]), delete(ids[2])]);
    assert_eq!(followed(doc(), &at, &all), [0, 0, 0]);
}

#[test]
fn a_piece_past_the_end_keeps_its_distance_to_the_end() {
    let ops = json!([cut(1.0, 3.0)]);
    assert_eq!(followed(video(), &[840, 1000], &ops), [780, 940]);
    let longer = json!([{"op": "clip_add", "range": {"source": "src_2", "start": 0, "end": 1}}]);
    assert_eq!(followed(video(), &[839, 840], &longer), [839, 870]);
}

#[test]
fn a_picture_that_plays_twice_is_followed_to_the_nearest_place() {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 0, 0..10_000, 100);
    add(&mut doc, 0, 0..10_000, 100);
    let range = json!({"source": "src_1", "start": 2, "end": 4});
    let both = json!([{"op": "speed", "range": range, "speed_percent": 200}]);
    assert_eq!(followed(doc, &[90, 390], &both), [75, 345]);
}

/// Frames at 59.94 fps are 1502 and 1501 ticks long in turn.
#[test]
fn the_last_tick_of_a_long_frame_does_not_become_the_next_picture() {
    let fps = FrameRate::new(60_000, 1001).unwrap();
    let mut doc = empty(fps);
    add(&mut doc, 0, 0..10_000, 100);
    put(&mut doc, fps.frame_start(3) - Ticks(1));
    let mut editor = Editor::new(doc).unwrap();
    let one_frame = fps.frame_start(1).to_seconds();
    assert!(try_apply(&mut editor, &json!([cut(0.0, one_frame)])));
    let at = editor.document().audio.pieces[0].at;
    assert_eq!(at, fps.frame_start(2) - Ticks(1));
}

#[test]
fn images_follow_a_video_without_sounds() {
    let mut doc = video();
    put_image(&mut doc, Ticks(450 * 3000));
    let (id, before) = (doc.images[0].id.to_string(), doc.images[0].clone());
    let first = doc.clips[0].id.to_string();
    let mut editor = Editor::new(doc).expect("a sound document");
    let batch = Batch::from_value(json!({"ops": [cut(1.0, 3.0)]})).expect("a batch");
    let answer = editor.apply(&batch).expect("the cut is made");
    assert_eq!(answer.ops[0].changed, [first, id]);
    let at = Ticks(390 * 3000);
    assert_eq!(editor.document().images, [ImagePiece { at, ..before }]);
}

#[test]
fn an_answer_names_the_pieces_that_moved_and_not_the_sound_settings() {
    let mut doc = video();
    put(&mut doc, Ticks(15 * 3000));
    put(&mut doc, Ticks(450 * 3000));
    let moved = doc.audio.pieces[1].id.to_string();
    let first = doc.clips[0].id.to_string();
    let mut editor = Editor::new(doc).expect("a sound document");
    let batch = Batch::from_value(json!({"ops": [cut(1.0, 3.0)]})).expect("a batch");
    let answer = editor.apply(&batch).expect("the cut is made");
    assert_eq!(answer.ops[0].changed, [first, moved]);
}

fn some_op(random: &mut Random, doc: &EditDocument) -> Value {
    let end = doc.fps.frame_start(TimeMap::new(doc).frames());
    let mut time = || Ticks(random.from(0, end.0));
    let (a, b) = (time(), time());
    let range = json!({"start": a.min(b).to_seconds(), "end": a.max(b).to_seconds()});
    let clips: Vec<ClipId> = doc.clips.iter().map(|c| c.id).collect();
    let Some(last) = clips.len().checked_sub(1) else {
        return json!({"op": "mono_set", "enabled": true});
    };
    let clip = random.pick(&clips);
    match random.from(0, 6) {
        0 | 1 => json!({"op": "cut", "output_range": range}),
        2 => json!({"op": "split", "output_at": a.to_seconds()}),
        3 => json!({"op": "clip_move", "id": clip, "index": random.from(0, last as i64)}),
        4 => json!({"op": "delete_clip", "id": clip}),
        5 => {
            let percent = random.speed().percent();
            json!({"op": "speed", "output_range": range, "speed_percent": percent})
        }
        _ => json!({"op": "clip_set", "id": clip, "speed_percent": random.speed().percent()}),
    }
}

/// How far the nearest shown moment is from `picture`, and at which frame.
fn nearest(map: &TimeMap, picture: SourceTime) -> Option<(i64, i64)> {
    let all = (0..map.frames()).filter_map(|frame| {
        let (_, shown) = map.source_at(frame)?;
        (shown.source == picture.source).then(|| ((shown.at - picture.at).0.abs(), frame))
    });
    all.min()
}

#[test]
fn in_any_edit_at_any_rate_a_shown_picture_keeps_its_piece() {
    let (mut kept, mut lost, mut turn) = (0, 0, 0);
    for_many(|random, mut doc| {
        turn += 1;
        doc.clips.clear();
        for source in doc.sources.clone() {
            let speed = random.speed();
            let span = random.span(&source, shortest_at(speed));
            let mut clip = Clip::new(doc.next_id.mint(), span);
            clip.speed_percent = speed;
            doc.clips.push(clip);
        }
        let frames = TimeMap::new(&doc).frames();
        if turn % 4 != 0 || frames > 6000 {
            return;
        }
        let end = doc.fps.frame_start(frames);
        for _ in 0..3 {
            put(&mut doc, Ticks(random.from(0, end.0 - 1)));
        }
        let mut editor = Editor::new(doc).expect("a sound document");
        for _ in 0..4 {
            let before = editor.document().clone();
            let op = some_op(random, &before);
            let keeps_speeds = !matches!(op["op"].as_str(), Some("speed" | "clip_set"));
            if !try_apply(&mut editor, &json!([op])) {
                continue;
            }
            let (old, new) = (TimeMap::new(&before), TimeMap::new(editor.document()));
            let fps = before.fps;
            let pieces = before.audio.pieces.iter();
            for (was, is) in pieces.zip(&editor.document().audio.pieces) {
                let (from, to) = (fps.frame_at(was.at), fps.frame_at(is.at));
                let fine = |at: Ticks, frame| (at - fps.frame_start(frame)).0;
                let Some((_, picture)) = old.source_at(from) else {
                    assert_eq!(from - old.frames(), to - new.frames());
                    continue;
                };
                let off = fine(was.at, from) - fine(is.at, to);
                assert!((0..=1).contains(&off), "{off} ticks after {op}");
                if !keeps_speeds {
                    continue;
                }
                match nearest(&new, picture) {
                    Some((ticks, _)) if ticks <= 3 => {
                        let (_, shown) = new.source_at(to).expect("a picture");
                        let off = (shown.at - picture.at).0.abs();
                        assert_eq!(shown.source, picture.source);
                        assert!(off <= 3, "{off} ticks after {op} at {fps:?}");
                        kept += 1;
                    }
                    _ => {
                        let edge = new.clips().iter().any(|c| c.first_frame == to);
                        assert!(edge || to == new.frames(), "{to} after {op}");
                        lost += 1;
                    }
                }
            }
        }
    });
    assert!(kept > 1000 && lost > 200, "{kept} {lost}");
}

#[test]
fn a_piece_under_the_whole_video_stays_at_its_start_and_no_other_does() {
    let change = |ops: Value| {
        let mut doc = video();
        for at in [0, 0, 90_000] {
            put(&mut doc, Ticks(at));
        }
        doc.audio.pieces[0].repeat = Repeat::ToEnd;
        doc.audio.pieces[1].repeat = Repeat::For(Ticks::from_millis(9000));
        doc.audio.pieces[2].repeat = Repeat::ToEnd;
        let mut editor = Editor::new(doc).expect("a sound document");
        assert!(try_apply(&mut editor, &ops));
        let at = |p: &SoundPiece| p.at.0 / 90_000;
        let pieces = editor.document().audio.pieces.iter();
        pieces.map(at).collect::<Vec<_>>()
    };
    let first = video().clips[0].id;
    let later = json!([{"op": "clip_move", "id": first, "index": 2}]);
    assert_eq!(change(later), [0, 18, 19]);
    assert_eq!(change(json!([cut(0.0, 0.5)])), [0, 0, 0]);
}
