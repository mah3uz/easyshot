use super::each::{Case, case};
use super::{apply, editor};
use es_studio::ops::Editor;
use serde_json::{Value, json};

/// The video of `editor` and 6 s of a file, sound_14, from 2 s on.
pub fn with_song() -> Editor {
    let mut editor = editor();
    let song = json!({"op": "sound_add", "path": "song.ogg", "duration": 9, "at": 2,
        "start": 1, "end": 7});
    apply(&mut editor, json!([song])).expect("the song is added");
    let mut doc = editor.document().clone();
    doc.rev = 0;
    Editor::new(doc).expect("a sound document")
}

fn on_song(
    right: Value,
    answer: Value,
    leaves: (&'static str, Value),
    wrong: Value,
    error: &'static str,
) -> Case {
    let mut case = case(right, answer, leaves, wrong, error);
    case.editor = with_song;
    case
}

pub fn sound_cases() -> Vec<Case> {
    let output = |start: f64, end: f64| json!([{"start": start, "end": end}]);
    vec![
        case(
            json!({"op": "clip_sound_set", "clip": "clip_4", "audio_index": 0, "removed": true}),
            json!({"changed": ["clip_4"]}),
            ("/clips/0/sounds/0/removed", true.into()),
            json!({"op": "clip_sound_set", "clip": "clip_4", "audio_index": 0, "volume": 3}),
            "ops[0].volume: 3 is out of range; use a number from 0 to 2",
        ),
        case(
            json!({"op": "sound_free", "clip": "clip_6", "audio_index": 0, "as": "talk"}),
            json!({"changed": ["clip_6"], "added": ["sound_13"], "output": output(16.0, 24.0)}),
            ("/audio/pieces/0/start", 1_080_000.into()),
            json!({"op": "sound_free", "clip": "clip_4", "audio_index": 2}),
            "ops[0].audio_index: src_1 has no sound track 2; use one of 0",
        ),
        case(
            json!({"op": "sound_add", "path": "song.ogg", "duration": 9, "at": 2, "start": 1,
                "end": 7}),
            json!({"added": ["file_13", "sound_14"], "output": output(2.0, 8.0)}),
            ("/audio/files/0/path", "song.ogg".into()),
            json!({"op": "sound_add", "path": "song.ogg", "duration": 9, "at": 2, "end": 9.5}),
            "ops[0].end: 9.500 s is out of reach; use a time from 0.120 s to 9.000 s",
        ),
        on_song(
            json!({"op": "sound_replace", "id": "sound_14", "path": "rain.ogg", "duration": 4}),
            json!({"added": ["file_15"], "changed": ["sound_14"], "removed": ["file_13"],
                "output": output(2.0, 6.0)}),
            ("/audio/files/0/id", "file_15".into()),
            json!({"op": "sound_replace", "id": "sound_14", "path": "rain.ogg",
                "duration": 0.1}),
            "ops[0].duration: 0.100 s is out of range; \
             use a file from 0.120 s to 3600000.000 s long",
        ),
        on_song(
            json!({"op": "sound_move", "id": "sound_14", "at": 30.5}),
            json!({"changed": ["sound_14"], "output": output(30.5, 36.5)}),
            ("/audio/pieces/0/at", 2_745_000.into()),
            json!({"op": "sound_move", "id": "sound_14", "at": -1}),
            "ops[0].at: -1.000 s is out of range; use a time from 0.000 s to 3600000.000 s",
        ),
        on_song(
            json!({"op": "sound_trim", "id": "sound_14", "start": 3}),
            json!({"changed": ["sound_14"], "output": output(4.0, 8.0)}),
            ("/audio/pieces/0/at", 360_000.into()),
            json!({"op": "sound_trim", "id": "sound_14", "start": 6.95}),
            "ops[0].start: 6.950 s is out of reach; use a time from 0.000 s to 6.880 s",
        ),
        on_song(
            json!({"op": "sound_split", "id": "sound_14", "output_at": 5}),
            json!({"changed": ["sound_14"], "added": ["sound_15"], "output_at": 5.0}),
            ("/audio/pieces/1/start", 360_000.into()),
            json!({"op": "sound_split", "id": "sound_14", "output_at": 1}),
            "ops[0].output_at: 1.000 s is out of reach; use a time from 2.120 s to 7.880 s",
        ),
        on_song(
            json!({"op": "sound_set", "id": "sound_14", "volume": 0.5, "speed_percent": 200,
                "fade_in": 1, "repeat": {"for": 9}, "ducking": {"ratio": 4}}),
            json!({"changed": ["sound_14"], "output": output(2.0, 11.0)}),
            ("/audio/pieces/0/fade_in", 90_000.into()),
            json!({"op": "sound_set", "id": "sound_14", "fade_out": 7}),
            "ops[0].fade_out: 7.000 s is out of reach; use a time from 0.000 s to 6.000 s",
        ),
        on_song(
            json!({"op": "sound_duplicate", "id": "sound_14", "as": "again"}),
            json!({"added": ["sound_15"], "output": output(8.0, 14.0)}),
            ("/audio/pieces/1/at", 720_000.into()),
            json!({"op": "sound_duplicate", "id": "sound_1"}),
            "ops[0].id: there is no sound \"sound_1\"; use one of sound_14",
        ),
        on_song(
            json!({"op": "sound_remove", "id": "sound_14"}),
            json!({"removed": ["file_13", "sound_14"]}),
            ("/audio/tracks/0/audio_index", 0.into()),
            json!({"op": "sound_remove", "id": "sound_1"}),
            "ops[0].id: there is no sound \"sound_1\"; use one of sound_14",
        ),
    ]
}
