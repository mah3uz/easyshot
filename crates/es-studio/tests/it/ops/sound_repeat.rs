use super::apply;
use super::sound_cases::with_song;
use crate::random::Random;
use es_model::studio::*;
use es_studio::ops::{Batch, Editor, SoundSplit};
use es_studio::{FreeSound, Heard, TimeMap, length_in_video, set_duration, sound_plan};
use serde_json::{Value, json};

/// The song plays 1 s to 7 s of its 9 s from 2 s on; the video is 24 s long.
fn repeating(repeat: &Value) -> Editor {
    let mut editor = with_song();
    apply(&mut editor, json!([set(json!({"repeat": repeat}))])).expect("it repeats");
    editor
}

fn op(name: &str, mut fields: Value) -> Value {
    fields["op"] = name.into();
    fields["id"] = "sound_14".into();
    fields
}

fn set(fields: Value) -> Value {
    op("sound_set", fields)
}

fn trim(fields: Value) -> Value {
    op("sound_trim", fields)
}

fn song(editor: &Editor) -> SoundPiece {
    editor.document().audio.pieces[0].clone()
}

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

#[test]
fn a_sound_is_set_to_repeat_and_answers_with_its_place_in_the_video() {
    let mut editor = with_song();
    let video = TimeMap::new(editor.document()).length().to_seconds();
    for (repeat, kept, end) in [
        (json!("to_end"), Repeat::ToEnd, video),
        (json!({"for": 10.5}), Repeat::For(ms(10_500)), 12.5),
        (json!("no"), Repeat::No, 8.0),
    ] {
        let done = apply(&mut editor, json!([set(json!({"repeat": repeat}))])).unwrap();
        let output = serde_json::to_value(&done.ops[0]).unwrap()["output"].clone();
        assert_eq!(output, json!([{"start": 2.0, "end": end}]));
        assert_eq!(song(&editor).repeat, kept);
    }
    let short = set(json!({"repeat": {"for": 0.1}}));
    assert_eq!(
        apply(&mut editor, json!([short])).unwrap_err(),
        "ops[0].repeat.for: 0.100 s is out of range; use a time from 0.120 s to 3600000.000 s"
    );
}

#[test]
fn ducking_is_changed_in_part_and_taken_away_with_null() {
    let mut editor = with_song();
    let mut to = |fields: Value| {
        apply(&mut editor, json!([set(json!({ "ducking": fields }))]))?;
        Ok::<_, String>(song(&editor).ducking)
    };
    let plain = Ducking::default();
    assert_eq!(to(json!({})).unwrap(), Some(plain));
    let strong = Ducking {
        ratio: 12.0,
        ..plain
    };
    assert_eq!(to(json!({"ratio": 12})).unwrap(), Some(strong));
    let off = Ducking {
        enabled: false,
        ..strong
    };
    assert_eq!(to(json!({"enabled": false})).unwrap(), Some(off));
    assert_eq!(
        to(json!({"ratio": 0.5})).unwrap_err(),
        "ops[0].ducking.ratio: 0.5 is out of range; use a number from 1 to 20"
    );
    assert_eq!(to(Value::Null).unwrap(), None);
}

#[test]
fn the_end_of_a_repeating_sound_is_trimmed_in_the_video() {
    for repeat in [json!("to_end"), json!({"for": 5})] {
        let mut editor = repeating(&repeat);
        let was = song(&editor);
        apply(&mut editor, json!([trim(json!({"end": 17.25}))])).unwrap();
        let repeat = Repeat::For(ms(15_250));
        assert_eq!(song(&editor), SoundPiece { repeat, ..was });
        assert!(
            apply(&mut editor, json!([trim(json!({"end": 2.1}))]))
                .unwrap_err()
                .starts_with("ops[0].end: 2.100 s is out of reach; use a time from 2.120 s")
        );
    }
}

#[test]
fn the_start_of_a_repeating_sound_is_trimmed_in_the_video_and_its_rounds_stay() {
    for (repeat, percent) in [
        (json!("to_end"), 100),
        (json!({"for": 20}), 100),
        (json!({"for": 20}), 200),
    ] {
        let mut editor = repeating(&repeat);
        apply(&mut editor, json!([set(json!({"speed_percent": percent}))])).unwrap();
        let was = song(&editor);
        let end = |editor: &Editor| {
            let piece = song(editor);
            piece.at + length_in_video(editor.document(), &piece)
        };
        let ended = end(&editor);
        for (at, begins) in [
            (9.5, Some(1000 + 7500 * percent / 100 % 6000)),
            (0.5, Some(1000 + 6000 - 1500 * percent / 100)),
            (2.0, None),
        ] {
            apply(&mut editor, json!([trim(json!({"start": at}))])).unwrap();
            let is = song(&editor);
            assert_eq!((is.start, is.end), (was.start, was.end));
            assert_eq!(is.at, Ticks::from_seconds(at).unwrap());
            assert_eq!(is.begins, begins.map(ms), "{percent} % from {at}");
            assert_eq!(end(&editor), ended);
        }
        assert_eq!(song(&editor), was);
    }
    let mut editor = repeating(&json!({"for": 1}));
    assert_eq!(
        apply(&mut editor, json!([trim(json!({"start": 3}))])).unwrap_err(),
        "ops[0].start: 3.000 s is out of reach; use a time from 0.000 s to 2.880 s"
    );
    apply(&mut editor, json!([trim(json!({"start": 10, "end": 11}))])).unwrap();
    let is = song(&editor);
    assert_eq!((is.at, is.repeat), (ms(10_000), Repeat::For(ms(1000))));
    assert_eq!(is.begins, Some(ms(3000)));
}

#[test]
fn a_divided_repeating_sound_goes_on_from_the_same_place_in_its_round() {
    for (repeat, rest) in [
        (json!("to_end"), Repeat::ToEnd),
        (json!({"for": 12}), Repeat::For(ms(2000))),
    ] {
        let mut editor = repeating(&repeat);
        let fades = set(json!({"fade_in": 1, "fade_out": 1.5}));
        let split = |at: f64| json!({"op": "sound_split", "id": "sound_14", "output_at": at});
        apply(&mut editor, json!([fades, split(12.0)])).unwrap();
        let [first, second] = &editor.document().audio.pieces[..] else {
            panic!("two pieces");
        };
        assert_eq!(
            (first.repeat, first.begins),
            (Repeat::For(ms(10_000)), None)
        );
        assert_eq!((second.repeat, second.begins), (rest, Some(ms(5000))));
        assert_eq!((second.start, second.end), (first.start, first.end));
        let none = Ticks::ZERO;
        assert_eq!((first.fade_in, first.fade_out), (ms(1000), none));
        assert_eq!((second.fade_in, second.fade_out), (none, ms(1500)));

        apply(&mut editor, json!([split(8.0)])).unwrap();
        let third = editor.document().audio.pieces[2].clone();
        assert_eq!((third.begins, third.repeat), (None, Repeat::For(ms(4000))));
        assert!(
            apply(&mut editor, json!([split(7.9)]))
                .unwrap_err()
                .ends_with("use a time from 2.120 s to 7.880 s")
        );
        apply(
            &mut editor,
            json!([trim(json!({"start": 3})), set(json!({"repeat": "no"}))]),
        )
        .unwrap();
        assert_eq!(song(&editor).begins, None, "one round, from its start");
    }
}

/// The later half is found again by the plan after any cut, or the halves would not be one sound.
#[test]
fn halves_of_a_repeating_sound_are_one_sound_wherever_and_however_fast_it_is_cut() {
    let mut random = Random::new(11);
    for percent in [25, 70, 100, 150, 800] {
        for turn in 0..100 {
            let mut doc = with_song().document().clone();
            let piece = &mut doc.audio.pieces[0];
            piece.speed_percent = Speed::from_percent(percent).unwrap();
            piece.at = Ticks(random.from(0, 90_000));
            piece.start = Ticks(random.from(0, 90_000));
            piece.end = Ticks(random.from(200_000, 810_000));
            piece.repeat = [Repeat::ToEnd, Repeat::For(ms(17_123))][turn % 2];
            piece.begins = Some(Ticks(random.from(piece.start.0, piece.end.0 - 1)));
            let id = piece.id;
            let mut editor = Editor::new(doc).unwrap();
            for least in [3, 1] {
                let piece = song(&editor);
                let length = length_in_video(editor.document(), &piece);
                let cut = random.from(MIN_CLIP.0 * least, (length - MIN_CLIP).0);
                let split = SoundSplit {
                    id: id.into(),
                    output_at: piece.at + Ticks(cut),
                    r#as: None,
                };
                editor.apply(&Batch::new([split.into()])).unwrap();
            }
            let free = sound_plan(editor.document()).into_iter();
            let free: Vec<FreeSound> = free
                .filter_map(|heard| match heard {
                    Heard::Free(sound) => Some(sound),
                    Heard::Tied(_) => None,
                })
                .collect();
            assert_eq!(free.len(), 3);
            for pair in free.windows(2) {
                assert!(pair[0].is_continued_by(&pair[1]), "{percent} %: {pair:?}");
            }
            assert!(!free[1].is_continued_by(&free[0]));
        }
    }
}

#[test]
fn a_replaced_file_repeats_as_the_old_one_did_and_is_played_whole() {
    for repeat in [json!("to_end"), json!({"for": 12})] {
        let mut editor = repeating(&repeat);
        let ops = json!([
            set(json!({"ducking": {"ratio": 4}})),
            trim(json!({"start": 3}))
        ]);
        apply(&mut editor, ops).unwrap();
        let was = song(&editor);
        let rain = json!({"op": "sound_replace", "id": "sound_14", "path": "rain.ogg",
            "duration": 60});
        apply(&mut editor, json!([rain])).unwrap();
        let is = song(&editor);
        assert_eq!((is.start, is.end), (Ticks::ZERO, ms(60_000)));
        assert_eq!(is.begins, None);
        assert_eq!((is.repeat, is.ducking), (was.repeat, was.ducking));
        assert_eq!(is.at, was.at);
    }
}

#[test]
fn fades_have_the_room_of_all_the_rounds() {
    let mut editor = repeating(&json!({"for": 12}));
    apply(&mut editor, json!([set(json!({"fade_out": 11}))])).unwrap();
    assert_eq!(song(&editor).fade_out, ms(11_000));
    apply(&mut editor, json!([set(json!({"repeat": "no"}))])).unwrap();
    assert_eq!(song(&editor).fade_out, ms(6000), "one round is left");

    let mut editor = repeating(&json!("to_end"));
    let ops = json!([
        set(json!({"fade_in": 1, "fade_out": 2})),
        {"op": "cut", "output_range": {"start": 2.5, "end": 24}},
    ]);
    apply(&mut editor, ops).expect("a video shorter than the fades is no error");
    assert_eq!(song(&editor).fade_out, ms(2000));
}

#[test]
fn a_duplicate_is_the_same_sound_with_all_its_settings_right_after_the_first() {
    let settings = set(
        json!({"volume": 0.4, "mute": true, "speed_percent": 150, "fade_in": 1,
        "fade_out": 0.5, "ducking": {"ratio": 4}}),
    );
    let duplicate = op("sound_duplicate", json!({}));
    let follows = |editor: &mut Editor| {
        let was = editor.document().audio.clone();
        apply(editor, json!([duplicate])).unwrap();
        let is = &editor.document().audio;
        let first = &was.pieces[0];
        let copy = is.pieces.last().unwrap();
        let same = SoundPiece {
            id: copy.id,
            at: first.at + length_in_video(editor.document(), first),
            ..first.clone()
        };
        assert_ne!(copy.id, first.id);
        assert_eq!(copy, &same);
        assert_eq!(is.pieces[..is.pieces.len() - 1], was.pieces);
        assert_eq!(is.files, was.files);
    };
    let mut editor = with_song();
    apply(&mut editor, json!([settings])).unwrap();
    follows(&mut editor);

    let mut editor = repeating(&json!({"for": 9.5}));
    apply(&mut editor, json!([settings, trim(json!({"start": 3}))])).unwrap();
    assert!(song(&editor).begins.is_some());
    follows(&mut editor);

    let mut doc = with_song().document().clone();
    doc.audio.pieces[0].media = SoundMedia::Track {
        source: doc.sources[0].id,
        audio_index: 0,
    };
    doc.audio.files.clear();
    follows(&mut Editor::new(doc).unwrap());
}

#[test]
fn a_sound_that_goes_to_the_end_is_not_duplicated_until_it_is_ended() {
    let mut editor = repeating(&json!("to_end"));
    let duplicate = op("sound_duplicate", json!({}));
    assert_eq!(
        apply(&mut editor, json!([duplicate])).unwrap_err(),
        "ops[0].id: sound_14 goes on to the end of the video, with no room after it; \
         end it first: give sound_trim an end"
    );
    apply(&mut editor, json!([trim(json!({"end": 10})), duplicate])).unwrap();
    assert_eq!(editor.document().audio.pieces[1].at, ms(10_000));
}

#[test]
fn a_file_of_another_length_is_repeated_whole_only_by_what_repeated_it_whole() {
    let mut doc = with_song().document().clone();
    let ids = &mut doc.next_id;
    let file = doc.audio.files[0].id;
    let mut piece = |start, end, begins, repeat| SoundPiece {
        begins,
        repeat,
        ..SoundPiece::new(
            ids.mint(),
            SoundMedia::File { file },
            ms(start),
            ms(end),
            ms(0),
        )
    };
    let whole = piece(0, 9000, Some(ms(7500)), Repeat::ToEnd);
    let again = piece(0, 9000, Some(ms(8000)), Repeat::For(ms(20_000)));
    let once = piece(0, 9000, None, Repeat::No);
    let part = piece(1000, 9000, None, Repeat::ToEnd);
    let all = [whole, again, once, part];
    doc.audio.pieces = all.to_vec();
    set_duration(&mut doc.audio, file, ms(4000));
    let is = doc.audio.pieces.iter().map(|p| (p.start, p.end, p.begins));
    let want = [
        (ms(0), ms(4000), Some(ms(3500))),
        (ms(0), ms(4000), None),
        (ms(0), ms(9000), None),
        (ms(1000), ms(9000), None),
    ];
    assert_eq!(is.collect::<Vec<_>>(), want);

    let mut editor = Editor::new(EditDocument {
        audio: Audio {
            pieces: vec![all[0].clone()],
            files: with_song().document().audio.files.clone(),
            ..doc.audio.clone()
        },
        ..doc
    })
    .unwrap();
    let add = json!({"op": "sound_add", "path": "song.ogg", "duration": 4, "at": 0});
    apply(&mut editor, json!([add])).expect("the first sound follows its file");
    assert_eq!(song(&editor).end, ms(4000));
}
