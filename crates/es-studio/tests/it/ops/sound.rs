use super::editor::content;
use super::sound_cases::{sound_cases, with_song};
use super::{apply, editor, saved};
use crate::random::{Random, for_many};
use es_model::studio::*;
use es_studio::ops::*;
use es_studio::{FreeSound, Heard, TiedSound, TimeMap, sound_plan};
use serde_json::{Value, json};
use std::collections::HashSet;

const SPEEDS: [u32; 4] = [25, 100, 150, 800];

fn plans(doc: &EditDocument) -> (Vec<TiedSound>, Vec<FreeSound>) {
    let (mut tied, mut free) = (Vec::new(), Vec::new());
    for heard in sound_plan(doc) {
        match heard {
            Heard::Tied(sound) => tied.push(sound),
            Heard::Free(sound) => free.push(sound),
        }
    }
    (tied, free)
}

fn pieces(editor: &Editor) -> &[SoundPiece] {
    &editor.document().audio.pieces
}

fn refused(editor: &mut Editor, op: &Value) -> String {
    apply(editor, json!([op])).expect_err("it is refused")
}

fn least(speed: Speed) -> Ticks {
    Ticks(MIN_CLIP.0 * i64::from(speed.percent().max(100)) / 100)
}

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

#[test]
fn every_sound_op_is_undone_and_made_again() {
    for case in sound_cases() {
        let mut editor = (case.editor)();
        let before = content(editor.document());
        apply(&mut editor, json!([case.right])).unwrap();
        let after = content(editor.document());
        assert_ne!(before, after);
        editor.undo().unwrap();
        assert_eq!(content(editor.document()), before, "{}", case.right);
        editor.redo().unwrap();
        assert_eq!(content(editor.document()), after);
    }
}

#[test]
fn a_freed_sound_is_heard_on_the_same_samples_as_before() {
    let (mut same, mut at_an_end) = (0, 0);
    for_many(|random, mut doc| {
        for source in doc.sources.clone() {
            let mut track = SoundTrack::new(source.id, 0, None);
            track.volume = 0.5;
            doc.audio.tracks.push(track);
        }
        let (id, own) = {
            let index = random.from(0, doc.clips.len() as i64 - 1) as usize;
            let clip = &mut doc.clips[index];
            clip.sounds.push(ClipTrack {
                volume: 1.5,
                ..ClipTrack::new(0)
            });
            (clip.id, clip.span)
        };
        let duration = doc.source(own.source).unwrap().duration;
        let (before, _) = plans(&doc);
        let mut editor = Editor::new(doc).unwrap();
        let free = json!({"op": "sound_free", "clip": id, "audio_index": 0});
        apply(&mut editor, json!([free])).unwrap();
        let (tied, free) = plans(editor.document());
        let [free] = free[..] else {
            panic!("one free sound");
        };
        for (was, is) in before.iter().zip(&tied) {
            assert_eq!(was.sound, is.sound);
            if was.sound.clip != id {
                assert_eq!(was.tracks, is.tracks);
                continue;
            }
            assert_eq!(is.tracks, []);
            assert_eq!(
                (free.first_sample, free.start, free.speed, free.gain),
                (
                    was.sound.first_sample,
                    was.sound.span.start,
                    was.sound.speed,
                    was.tracks[0].gain
                )
            );
            assert_eq!((free.fade_in, free.fade_out), (0, 0));
            let shortest = free.end - free.start == least(free.speed);
            if free.end == duration || shortest {
                assert!(shortest || free.samples <= was.sound.samples);
                at_an_end += 1;
            } else {
                assert_eq!(free.samples, was.sound.samples);
                assert_eq!(free.whole_samples, was.sound.samples);
                same += 1;
            }
        }
    });
    assert!(same > 1000 && at_an_end * 10 < same, "{same} {at_an_end}");
}

#[test]
fn a_clip_that_ends_on_a_frame_is_freed_with_its_own_span() {
    for percent in [25, 100, 200, 400] {
        let mut editor = editor();
        let speed = json!({"op": "clip_set", "id": "clip_4", "speed_percent": percent});
        let free = json!({"op": "sound_free", "clip": "clip_4", "audio_index": 0});
        apply(&mut editor, json!([speed, free])).unwrap();
        let (piece, clip) = (&pieces(&editor)[0], &editor.document().clips[0]);
        assert_eq!(
            (piece.start, piece.end, piece.speed_percent, piece.at),
            (
                clip.span.start,
                clip.span.end,
                clip.speed_percent,
                Ticks::ZERO
            )
        );
    }
}

#[test]
fn a_sound_that_is_not_there_cannot_be_freed() {
    let mut editor = editor();
    let free = json!({"op": "sound_free", "clip": "clip_4", "audio_index": 0});
    let mute = json!({"op": "clip_set", "id": "clip_4", "sped_audio": "mute"});
    assert_eq!(
        apply(&mut editor, json!([mute, free])).unwrap_err(),
        "ops[1].clip: the sound of clip_4 is muted; \
         set its sped_audio to keep_pitch with clip_set first"
    );
    apply(&mut editor, json!([free])).unwrap();
    assert_eq!(
        refused(&mut editor, &free),
        "ops[0].audio_index: sound track 0 of clip_4 is removed; \
         bring it back with clip_sound_set first"
    );
}

#[test]
fn the_middle_of_a_tied_sound_is_cut_out_in_one_batch() {
    let mut editor = editor();
    let (before, _) = plans(editor.document());
    let length = TimeMap::new(editor.document()).frames();
    let cut = json!([
        {"op": "sound_free", "clip": "clip_4", "audio_index": 0, "as": "all"},
        {"op": "sound_split", "id": "all", "output_at": 3.21, "as": "middle"},
        {"op": "sound_split", "id": "middle", "output_at": 4.567, "as": "rest"},
        {"op": "sound_remove", "id": "middle"},
    ]);
    apply(&mut editor, cut).unwrap();
    assert_eq!(TimeMap::new(editor.document()).frames(), length);
    let (tied, free) = plans(editor.document());
    assert_eq!((&tied[0].tracks[..], &tied[1..]), (&[][..], &before[1..]));
    let heard: Vec<_> = free
        .iter()
        .map(|f| (f.first_sample, f.samples, f.start))
        .collect();
    assert_eq!(
        heard,
        [
            (0, 154_080, Ticks::ZERO),
            (219_216, 480_000 - 219_216, ms(4567))
        ],
        "each part plays the moment it played before"
    );
    editor.undo().unwrap();
    assert_eq!(plans(editor.document()), (before, Vec::new()));
}

#[test]
fn a_file_is_entered_once_and_leaves_with_its_last_piece() {
    let mut editor = with_song();
    let add = |duration: f64| {
        json!({"op": "sound_add", "path": "song.ogg", "duration": duration,
        "at": 20, "end": 3})
    };
    let done = apply(&mut editor, json!([add(9.0)])).unwrap();
    assert_eq!(done.ops[0].added, ["sound_15"]);
    assert_eq!(editor.document().audio.files.len(), 1);

    assert_eq!(
        refused(&mut editor, &add(5.0)),
        "ops[0].duration: 5.000 s is too short: sound_14 plays this file up to 7.000 s; \
         trim sound_14 first"
    );
    apply(&mut editor, json!([add(12.0)])).unwrap();
    assert_eq!(editor.document().audio.files[0].duration, ms(12_000));

    let remove = |id: &str| json!({"op": "sound_remove", "id": id});
    apply(&mut editor, json!([remove("sound_14"), remove("sound_15")])).unwrap();
    assert_eq!(editor.document().audio.files.len(), 1, "one still plays it");
    apply(&mut editor, json!([remove("sound_16")])).unwrap();
    assert_eq!(editor.document().audio.files, []);
}

#[test]
fn a_replaced_file_keeps_the_place_the_look_and_the_length_as_far_as_it_goes() {
    let mut editor = with_song();
    let set = json!({"op": "sound_set", "id": "sound_14", "volume": 0.5, "mute": true,
        "speed_percent": 50, "fade_in": 1, "fade_out": 11});
    apply(&mut editor, json!([set])).unwrap();
    let was = pieces(&editor)[0].clone();
    let replace = |duration: i64| json!({"op": "sound_replace", "id": "sound_14", "path": "rain.ogg", "duration": duration});

    apply(&mut editor, json!([replace(60)])).unwrap();
    let file = editor.document().audio.files[0].id;
    let long = SoundPiece {
        media: SoundMedia::File { file },
        start: Ticks::ZERO,
        end: ms(6000),
        ..was
    };
    assert_eq!(pieces(&editor), std::slice::from_ref(&long));

    apply(&mut editor, json!([replace(2)])).unwrap();
    let short = SoundPiece {
        end: ms(2000),
        fade_out: ms(3000),
        ..long
    };
    assert_eq!(pieces(&editor), [short]);
    let files = &editor.document().audio.files;
    assert_eq!(
        (files.len(), files[0].duration),
        (1, ms(2000)),
        "its own use of the file does not hold the new length back"
    );
}

#[test]
fn a_freed_sound_can_be_replaced_by_a_file() {
    let mut editor = editor();
    let ops = json!([
        {"op": "sound_free", "clip": "clip_6", "audio_index": 0, "as": "talk"},
        {"op": "sound_replace", "id": "talk", "path": "voice.ogg", "duration": 20},
    ]);
    apply(&mut editor, ops).unwrap();
    let piece = &pieces(&editor)[0];
    assert_eq!(
        (piece.at, piece.start, piece.end),
        (ms(16_000), Ticks::ZERO, ms(8000))
    );
}

#[test]
fn halves_meet_to_the_sample_and_play_what_the_whole_played() {
    let mut random = Random::new(7);
    for percent in SPEEDS {
        for _ in 0..200 {
            let mut editor = with_song();
            let mut doc = editor.document().clone();
            let piece = &mut doc.audio.pieces[0];
            piece.speed_percent = Speed::from_percent(percent).unwrap();
            piece.at = Ticks(random.from(0, 90_000));
            (piece.start, piece.end) = (
                Ticks(random.from(0, 90_000)),
                Ticks(random.from(400_000, 810_000)),
            );
            let whole = piece.clone();
            editor = Editor::new(doc).unwrap();
            let edge = MIN_CLIP.0 * 100 / i64::from(percent.min(100));
            let at = random.from(edge, whole.length().0 - edge);
            let output_at = whole.at + Ticks(at);
            let split = SoundSplit {
                id: whole.id.into(),
                output_at,
                r#as: None,
            };
            let (_, before) = plans(editor.document());
            editor.apply(&Batch::new([split.into()])).unwrap();
            let [first, second] = pieces(&editor) else {
                panic!("two pieces");
            };
            assert_eq!(second.at, output_at);
            assert_eq!((first.start, first.end), (whole.start, second.start));
            assert_eq!(second.end, whole.end);
            let played = (second.start - whole.start).0 as f64 * 100.0 / f64::from(percent);
            assert!((played - at as f64).abs() <= 2.0, "{played} {at}");

            let (_, after) = plans(editor.document());
            assert_eq!(
                after[0].first_sample + after[0].samples,
                after
                    .get(1)
                    .map_or(before[0].first_sample + before[0].samples, |second| second
                        .first_sample)
            );
        }
    }
}

#[test]
fn a_split_shares_out_the_fades() {
    let halves = |fade_in: f64, fade_out: f64| {
        let mut editor = with_song();
        let set = json!({"op": "sound_set", "id": "sound_14", "fade_in": fade_in,
            "fade_out": fade_out});
        let split = json!({"op": "sound_split", "id": "sound_14", "output_at": 4});
        apply(&mut editor, json!([set, split])).unwrap();
        let fades = pieces(&editor).iter().map(|p| (p.fade_in, p.fade_out));
        fades.collect::<Vec<_>>()
    };
    let none = Ticks::ZERO;
    assert_eq!(halves(1.0, 3.0), [(ms(1000), none), (none, ms(3000))]);
    assert_eq!(halves(3.0, 1.0), [(ms(2000), none), (none, ms(1000))]);
    assert_eq!(halves(0.5, 5.5), [(ms(500), none), (none, ms(4000))]);
}

fn trim(editor: &mut Editor, start: Option<Ticks>, end: Option<Ticks>) -> Result<Answer, String> {
    let id = pieces(editor)[0].id.into();
    let trim = SoundTrim { id, start, end };
    let done = editor.apply(&Batch::new([trim.into()]));
    done.map_err(|e| e.to_string())
}

#[test]
fn a_trim_reaches_the_shortest_length_and_the_ends_of_the_file_and_no_further() {
    for percent in SPEEDS {
        let editor = || {
            let mut doc = with_song().document().clone();
            doc.audio.pieces[0].speed_percent = Speed::from_percent(percent).unwrap();
            doc.audio.pieces[0].at = ms(10_000);
            Editor::new(doc).unwrap()
        };
        let least = least(Speed::from_percent(percent).unwrap());
        let (begins, ends) = (ms(1000), ms(7000));
        let past = ms(1);
        for (start, end, over) in [
            (Some(Ticks::ZERO), None, -past),
            (Some(ends - least), None, past),
            (None, Some(begins + least), -past),
            (None, Some(ms(9000)), past),
            (Some(ms(9000) - least), Some(ms(9000)), past),
        ] {
            let mut editor = editor();
            let was = pieces(&editor)[0].clone();
            let beyond = trim(
                &mut editor,
                start.map(|t| t + over),
                end.map(|t| if start.is_some() { t } else { t + over }),
            );
            assert!(beyond.unwrap_err().contains("out of reach"), "{percent}");
            assert_eq!(pieces(&editor)[0], was);
            trim(&mut editor, start, end).unwrap();
            let is = &pieces(&editor)[0];
            assert_eq!(
                (is.start, is.end),
                (start.unwrap_or(was.start), end.unwrap_or(was.end))
            );
            match start {
                Some(_) => {
                    let moved = (is.start - was.start).0 as f64 * 100.0 / f64::from(percent);
                    assert!(((is.at - was.at).0 as f64 - moved).abs() <= 1.0);
                }
                None => assert_eq!(is.at, was.at),
            }
            if end.is_none() {
                assert_eq!(is.at + is.length(), was.at + was.length(), "the end stays");
            }
        }
    }
}

#[test]
fn a_start_is_not_trimmed_out_before_the_video() {
    let mut editor = with_song();
    let ops = json!([
        {"op": "sound_move", "id": "sound_14", "at": 0.25},
        {"op": "sound_trim", "id": "sound_14", "start": 0.7},
    ]);
    assert_eq!(
        apply(&mut editor, ops).unwrap_err(),
        "ops[1].start: 0.700 s is out of reach; use a time from 0.750 s to 6.880 s"
    );
    let ops = json!([
        {"op": "sound_move", "id": "sound_14", "at": 0.25},
        {"op": "sound_trim", "id": "sound_14", "start": 0.75},
    ]);
    apply(&mut editor, ops).unwrap();
    assert_eq!(pieces(&editor)[0].at, Ticks::ZERO);
}

#[test]
fn a_faster_sound_shortens_its_old_fades_but_a_given_fade_must_fit() {
    let mut editor = with_song();
    let set = |fields: Value| {
        let mut op = json!({"op": "sound_set", "id": "sound_14"});
        op.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        op
    };
    let fades = |editor: &Editor| (pieces(editor)[0].fade_in, pieces(editor)[0].fade_out);
    apply(
        &mut editor,
        json!([set(json!({"fade_in": 2, "fade_out": 3}))]),
    )
    .unwrap();
    assert_eq!(
        refused(&mut editor, &set(json!({"fade_in": 3.5}))),
        "ops[0].fade_in: 3.500 s is out of reach; use a time from 0.000 s to 3.000 s"
    );
    apply(&mut editor, json!([set(json!({"speed_percent": 200}))])).unwrap();
    assert_eq!(fades(&editor), (ms(2000), ms(1000)));
    let both = set(json!({"fade_in": 0.5, "fade_out": 2.5}));
    apply(&mut editor, json!([both])).unwrap();
    assert_eq!(fades(&editor), (ms(500), ms(2500)));

    apply(
        &mut editor,
        json!([{"op": "sound_trim", "id": "sound_14", "end": 1.3}]),
    )
    .unwrap();
    assert_eq!(
        refused(&mut editor, &set(json!({"speed_percent": 400}))),
        "ops[0].speed_percent: the sound would be 0.075 s long; use a speed up to 250"
    );
    apply(&mut editor, json!([set(json!({"speed_percent": 250}))])).unwrap();
}

#[test]
fn a_sound_too_short_to_divide_says_so() {
    let mut editor = with_song();
    let ops = json!([
        {"op": "sound_trim", "id": "sound_14", "end": 1.2},
        {"op": "sound_split", "id": "sound_14", "output_at": 2.1},
    ]);
    assert_eq!(
        apply(&mut editor, ops).unwrap_err(),
        "ops[1].id: sound_14 is 0.200 s long, too short to divide; each half needs 0.120 s"
    );
}

#[test]
fn the_sound_of_a_clip_is_silenced_removed_and_brought_back() {
    let mut editor = editor();
    let before = content(editor.document());
    let set = |fields: Value| {
        let mut op = json!({"op": "clip_sound_set", "clip": "clip_4", "audio_index": 0});
        op.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        json!([op])
    };
    for (change, back) in [
        (json!({"mute": true}), json!({"mute": false})),
        (json!({"removed": true}), json!({"removed": false})),
        (json!({"volume": 0}), json!({"volume": 1})),
    ] {
        apply(&mut editor, set(change)).unwrap();
        assert_eq!(plans(editor.document()).0[0].tracks, []);
        apply(&mut editor, set(back)).unwrap();
        assert_eq!(plans(editor.document()).0[0].tracks.len(), 1);
        assert_eq!(content(editor.document()), before, "no entry is left");
    }
    apply(&mut editor, set(json!({"volume": 0.5, "removed": true}))).unwrap();
    apply(&mut editor, set(json!({"removed": false}))).unwrap();
    assert_eq!(plans(editor.document()).0[0].tracks[0].gain, 0.5);
}

#[test]
fn a_batch_of_sound_ops_that_fails_half_way_changes_nothing() {
    let mut editor = with_song();
    let before = saved(&editor);
    let error = apply(
        &mut editor,
        json!([
            {"op": "sound_free", "clip": "clip_4", "audio_index": 0, "as": "talk"},
            {"op": "sound_split", "id": "talk", "output_at": 4},
            {"op": "sound_replace", "id": "sound_14", "path": "rain.ogg", "duration": 4},
            {"op": "sound_remove", "id": "sound_14"},
            {"op": "sound_move", "id": "sound_14", "at": 3},
        ]),
    );
    assert!(error.unwrap_err().starts_with("ops[4].id: "));
    assert_eq!(saved(&editor), before);
    assert_eq!(editor.undo_step(), None);
}

fn some_op(random: &mut Random, doc: &EditDocument) -> Value {
    let clips: Vec<ClipId> = doc.clips.iter().map(|c| c.id).collect();
    let sounds: Vec<SoundId> = doc.audio.pieces.iter().map(|p| p.id).collect();
    let mut time = |max: i64| random.from(0, max * 1000) as f64 / 1000.0;
    let (a, b, c) = (time(20), time(20), time(4));
    let (path, duration) = (format!("{}.ogg", random.from(1, 3)), random.from(1, 20));
    let percent = random.speed().percent();
    let add = json!({"op": "sound_add", "path": path, "duration": duration, "at": a});
    if clips.is_empty() || sounds.is_empty() {
        return add;
    }
    let (clip, id) = (random.pick(&clips), random.pick(&sounds));
    let repeat =
        [json!("no"), json!("to_end"), json!({ "for": c })][random.from(0, 2) as usize].clone();
    match random.from(0, 15) {
        0 | 1 => json!({"op": "sound_free", "clip": clip, "audio_index": 0}),
        2 => add,
        3 => json!({"op": "sound_replace", "id": id, "path": path, "duration": duration}),
        4 => json!({"op": "sound_move", "id": id, "at": a}),
        5 => json!({"op": "sound_trim", "id": id, "start": a}),
        6 => json!({"op": "sound_trim", "id": id, "start": a.min(b), "end": a.max(b)}),
        7 | 8 => json!({"op": "sound_split", "id": id, "output_at": a}),
        9 => json!({"op": "sound_set", "id": id, "fade_in": c, "speed_percent": percent}),
        10 => json!({"op": "sound_remove", "id": id}),
        11 => json!({"op": "clip_sound_set", "clip": clip, "audio_index": 0, "removed": c < 2.0}),
        12 => json!({"op": "cut", "output_range": {"start": a.min(b), "end": a.max(b)}}),
        14 => json!({"op": "sound_duplicate", "id": id}),
        13 => json!({"op": "clip_set", "id": clip, "speed_percent": percent}),
        _ => json!({"op": "sound_set", "id": id, "repeat": repeat, "fade_out": c}),
    }
}

/// What repeats a whole file is as long as the file is after another op measured it anew.
fn follows_its_file(before: &EditDocument, after: &EditDocument, id: &str) -> bool {
    let find = |doc: &EditDocument| {
        let mut pieces = doc.audio.pieces.iter();
        pieces.find(|p| p.id.to_string() == id).cloned()
    };
    let (Some(was), Some(is)) = (find(before), find(after)) else {
        return false;
    };
    let SoundMedia::File { file } = was.media else {
        return false;
    };
    let length = |doc: &EditDocument| doc.audio.file(file).map(|f| f.duration);
    let (end, begins) = (is.end, is.begins);
    was.repeat != Repeat::No
        && (was.start, Some(was.end)) == (Ticks::ZERO, length(before))
        && length(after) == Some(end)
        && is == SoundPiece { end, begins, ..was }
}

#[test]
fn random_sound_ops_keep_the_document_sound_and_touch_only_what_they_name() {
    let (mut done, mut refused, mut turn) = (0, 0, 0);
    for_many(|random, mut doc| {
        turn += 1;
        if turn % 4 != 0 {
            return;
        }
        for source in doc.sources.clone() {
            doc.audio.tracks.push(SoundTrack::new(source.id, 0, None));
        }
        let mut editor = Editor::new(doc).unwrap();
        let mut states = vec![content(editor.document())];
        for _ in 0..16 {
            let before = editor.document().clone();
            let op = some_op(random, &before);
            let Ok(answer) = apply(&mut editor, json!([op])) else {
                assert_eq!(editor.document(), &before);
                refused += 1;
                continue;
            };
            done += 1;
            let doc = editor.document();
            assert_eq!(doc.check(), Ok(()), "{op}");
            states.push(content(doc));
            let used: HashSet<_> = doc.audio.pieces.iter().map(|p| p.media).collect();
            let paths: HashSet<_> = doc.audio.files.iter().map(|f| &f.path).collect();
            assert_eq!(paths.len(), doc.audio.files.len(), "{op}");
            for file in &doc.audio.files {
                let media = SoundMedia::File { file: file.id };
                assert!(used.contains(&media), "{op}");
            }
            for clip in &doc.clips {
                let normal = |s: &ClipTrack| *s == ClipTrack::new(s.audio_index);
                assert!(!clip.sounds.iter().any(normal), "{op}");
            }
            if op["op"].as_str().unwrap().contains("sound") {
                let mut changed = answer.ops[0].changed.clone();
                changed.retain(|id| !follows_its_file(&before, doc, id));
                assert!(changed.len() <= 2, "{op}: {:?}", answer.ops[0]);
                assert_eq!(answer.length_before, answer.length_after);
            }
        }
        for state in states.iter().rev().skip(1) {
            editor.undo().unwrap();
            assert_eq!(&content(editor.document()), state);
        }
    });
    assert!(done > 1000 && refused > 200, "{done} {refused}");
}
