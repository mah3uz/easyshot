use super::drawing::order_case;
use super::image_cases::image_cases;
use super::sound_cases::sound_cases;
use super::{apply, editor, saved};
use es_model::studio::{EditDocument, Music};
use es_studio::ops::*;
use serde_json::{Value, json};

pub struct Case {
    pub editor: fn() -> Editor,
    /// One op, what it is answered with, and one value it leaves in the document.
    pub right: Value,
    answer: Value,
    leaves: (&'static str, Value),
    wrong: Value,
    error: &'static str,
}

pub fn case(
    right: Value,
    answer: Value,
    leaves: (&'static str, Value),
    wrong: Value,
    error: &'static str,
) -> Case {
    Case {
        editor,
        right,
        answer,
        leaves,
        wrong,
        error,
    }
}

/// A file that could not be made a sound piece leaves the music as it was.
fn with_old_music() -> Editor {
    let mut doc = editor().document().clone();
    doc.audio.music = Some(Music::new("theme.ogg".into()));
    Editor::new(doc).expect("a sound document")
}

fn range(start: f64, end: f64) -> Value {
    json!({"source": "src_1", "start": start, "end": end})
}

fn at(at: f64) -> Value {
    json!({"source": "src_1", "at": at})
}

fn clip_cases() -> Vec<Case> {
    vec![
        case(
            json!({"op": "trim", "id": "clip_4", "start": 1.01, "end": 9.0}),
            json!({"changed": ["clip_4"], "range": range(1.0, 9.0)}),
            ("/clips/0/span/start", 90_000.into()),
            json!({"op": "trim", "id": "clip_4", "end": 20.5}),
            "ops[0].end: 20.500 s is outside src_1; use a time from 0 to 20.000 s",
        ),
        case(
            json!({"op": "cut", "output_range": {"start": 2.0, "end": 4.0}}),
            json!({"changed": ["clip_4"], "added": ["clip_13"],
                "output": [{"start": 2.0, "end": 4.0}]}),
            ("/clips/1/span/start", 360_000.into()),
            json!({"op": "cut", "output_range": {"start": 2.0, "end": 30.0}}),
            "ops[0].output_range.end: 30.000 s is outside the video; use a time from 0 to 24.000 s",
        ),
        case(
            json!({"op": "split", "time": at(15.0)}),
            json!({"changed": ["clip_6"], "added": ["clip_13"], "time": at(15.0),
                "output_at": 19.0}),
            ("/clips/3/span/start", 1_350_000.into()),
            json!({"op": "split", "time": at(11.0)}),
            "ops[0].time: no clip shows 11.000 s of src_1; use a time that is in the video",
        ),
        case(
            json!({"op": "delete_clip", "id": "clip_5"}),
            json!({"removed": ["clip_5"]}),
            ("/clips/1/id", "clip_6".into()),
            json!({"op": "delete_clip", "id": "clip_9"}),
            "ops[0].id: there is no clip \"clip_9\"; use one of clip_4, clip_5, clip_6",
        ),
        case(
            json!({"op": "speed", "output_range": {"start": 2.0, "end": 4.0},
                "speed_percent": 400}),
            json!({"changed": ["clip_4"], "added": ["clip_14", "clip_13"],
                "output": [{"start": 2.0, "end": 4.0}]}),
            ("/clips/1/speed_percent", 400.into()),
            json!({"op": "speed", "output_range": {"start": 2.0, "end": 2.2},
                "speed_percent": 400}),
            "ops[0].speed_percent: a clip would be 0.050 s long; the shortest is 0.120 s",
        ),
        case(
            json!({"op": "clip_set", "id": "clip_4", "speed_percent": 150, "hide_cursor": true}),
            json!({"changed": ["clip_4"]}),
            ("/clips/0/hide_cursor", true.into()),
            json!({"op": "clip_set", "id": "clip_4", "speed_percent": 900}),
            "ops[0].speed_percent: a speed is a whole percentage from 25 to 800",
        ),
        case(
            json!({"op": "clip_add", "range": range(3.0, 4.0), "index": 0}),
            json!({"added": ["clip_13"], "range": range(3.0, 4.0)}),
            ("/clips/0/id", "clip_13".into()),
            json!({"op": "clip_add", "range": range(3.0, 3.1)}),
            "ops[0].range: a clip would be 0.100 s long; the shortest is 0.120 s",
        ),
        case(
            json!({"op": "clip_move", "id": "clip_4", "index": 2}),
            json!({"changed": ["clip_4"]}),
            ("/clips/2/id", "clip_4".into()),
            json!({"op": "clip_move", "id": "clip_4", "index": 3}),
            "ops[0].index: there is no place 3; use one from 0 to 2",
        ),
        case(
            json!({"op": "source_add", "kind": "imported", "path": "/v/a.mp4", "duration": 5.0,
                "width": 640, "height": 480, "fps": {"num": 25, "den": 1},
                "sound_tracks": ["mic", null]}),
            json!({"added": ["src_13"], "changed": ["audio"]}),
            ("/audio/tracks/2/audio_index", 1.into()),
            json!({"op": "source_add", "kind": "imported", "path": "/v/a.mp4", "duration": 0.0,
                "width": 640, "height": 480, "fps": {"num": 25, "den": 1}}),
            "ops[0].duration: 0.000 s is out of range; \
             use a time from 0.000 s to 3600000.000 s",
        ),
        case(
            json!({"op": "source_offset", "id": "src_1", "offsets": {"mic": -0.12}}),
            json!({"changed": ["src_1"]}),
            ("/sources/0/offsets/mic", (-10_800).into()),
            json!({"op": "source_offset", "id": "src_1", "offsets": {"mic": 2.5}}),
            "ops[0].offsets.mic: 2.500 s is out of range; use a time from -2.000 s to 2.000 s",
        ),
    ]
}

fn lane_cases() -> Vec<Case> {
    vec![
        case(
            json!({"op": "zoom_add", "range": range(5.0, 7.0), "scale": 2.0,
                "focus": {"pinned": {"x": 0.62, "y": 0.3}}, "ease": "linear"}),
            json!({"added": ["zoom_13"], "range": range(5.0, 7.0)}),
            ("/zoom/cues/1/focus/x", 0.62.into()),
            json!({"op": "zoom_add", "range": range(5.0, 7.0),
                "focus": {"pinned": {"x": 1.5, "y": 0.3}}}),
            "ops[0].focus.pinned.x: 1.5 is out of range; use a number from 0 to 1",
        ),
        case(
            json!({"op": "zoom_move", "id": "zoom_7", "range": range(2.0, 4.0)}),
            json!({"changed": ["zoom_7"], "range": range(2.0, 4.0)}),
            ("/zoom/cues/0/span/end", 360_000.into()),
            json!({"op": "zoom_move", "id": "zoom_7", "range": range(2.0, 91.2)}),
            "ops[0].range.end: 91.200 s is outside src_1; use a time from 0 to 20.000 s",
        ),
        case(
            json!({"op": "zoom_set", "id": "zoom_7", "scale": 2.4}),
            json!({"changed": ["zoom_7"]}),
            ("/zoom/cues/0/scale", 2.4.into()),
            json!({"op": "zoom_set", "id": "zoom_7", "scale": 9}),
            "ops[0].scale: 9 is out of range; use a number from 1 to 4",
        ),
        case(
            json!({"op": "zoom_remove", "id": "zoom_7"}),
            json!({"removed": ["zoom_7"]}),
            ("/zoom/cues", json!([])),
            json!({"op": "zoom_remove", "id": "zoom_77"}),
            "ops[0].id: there is no zoom \"zoom_77\"; use one of zoom_7",
        ),
        case(
            json!({"op": "zoom_apply_all", "scale": 3.0, "speed": "slow"}),
            json!({"changed": ["zoom_7", "zoom"]}),
            ("/zoom/cues/0/scale", 3.0.into()),
            json!({"op": "zoom_apply_all", "scale": 0.5}),
            "ops[0].scale: 0.5 is out of range; use a number from 1 to 4",
        ),
        case(
            json!({"op": "auto_zoom", "cues": [{"range": range(8.0, 9.0), "scale": 1.5}]}),
            json!({"added": ["zoom_13"]}),
            ("/zoom/cues/1/origin", "auto".into()),
            json!({"op": "auto_zoom", "cues": [{"range": range(9.0, 8.0)}]}),
            "ops[0].cues[0].range.end: 8.000 s is not at least one frame after the start, 9.000 s",
        ),
        case(
            json!({"op": "mask_add", "range": range(5.0, 9.0), "rect": [0.0, 0.0, 0.5, 0.5],
                "effect": {"highlight": {"dim": 0.6}}}),
            json!({"added": ["mask_13"], "range": range(5.0, 9.0)}),
            ("/masks/1/rect/w", 0.5.into()),
            json!({"op": "mask_add", "range": range(5.0, 9.0), "rect": [0.9, 0.0, 0.5, 0.5],
                "effect": {"highlight": {"dim": 0.6}}}),
            "ops[0].rect: [0.9,0.0,0.5,0.5] is empty or leaves the picture; \
             use [x, y, w, h] from 0 to 1, with x + w and y + h up to 1",
        ),
        case(
            json!({"op": "mask_set", "id": "mask_8", "effect": {"pixelate": {"block": 0.02}}}),
            json!({"changed": ["mask_8"]}),
            ("/masks/0/effect/type", "pixelate".into()),
            json!({"op": "mask_set", "id": "mask_8", "effect": {"pixelate": {"block": 0.5}}}),
            "ops[0].effect.pixelate.block: 0.5 is out of range; \
             use a number from 0.003703703703703704 to 0.07407407407407407",
        ),
        case(
            json!({"op": "mask_remove", "id": "mask_8"}),
            json!({"removed": ["mask_8"]}),
            ("/masks", json!([])),
            json!({"op": "mask_remove", "id": "zoom_7"}),
            "ops[0].id: there is no mask \"zoom_7\"; use one of mask_8",
        ),
        case(
            json!({"op": "annotation_add", "range": range(7.0, 8.0), "fade_in": 0.5,
                "shape": {"kind": {"numbered": {"value": 2}}}}),
            json!({"added": ["ann_13"], "range": range(7.0, 8.0)}),
            ("/annotations/1/shape/kind/value", 2.into()),
            json!({"op": "annotation_add", "range": range(7.0, 8.0),
                "shape": {"kind": {"redaction": {}}}}),
            "ops[0].shape.kind: a redaction or highlight belongs in masks",
        ),
        case(
            json!({"op": "annotation_set", "id": "ann_9",
                "shape": {"kind": {"arrow": {"end": {"y": 40}}}}}),
            json!({"changed": ["ann_9"]}),
            ("/annotations/0/shape/kind/stroke_width", 3.0.into()),
            json!({"op": "annotation_set", "id": "ann_9",
                "shape": {"kind": {"arrow": {"color": "green"}}}}),
            "ops[0].shape.kind.arrow.color: \
             \"green\" is not a colour; use #rrggbb or #rrggbbaa",
        ),
        order_case(),
        case(
            json!({"op": "annotation_remove", "id": "ann_9"}),
            json!({"removed": ["ann_9"]}),
            ("/annotations", json!([])),
            json!({"op": "annotation_remove"}),
            "ops[0]: missing field `id`",
        ),
        case(
            json!({"op": "title_card_add", "range": range(4.0, 6.0),
                "text": {"text": "Next", "color": "#ffffff80"}}),
            json!({"added": ["title_13"], "range": range(4.0, 6.0)}),
            ("/title_cards/1/text/text", "Next".into()),
            json!({"op": "title_card_add", "range": range(4.0, 6.0), "fade_out": -1,
                "text": {"text": "Next"}}),
            "ops[0].fade_out: -1.000 s is out of range; \
             use a time from 0.000 s to 3600000.000 s",
        ),
        case(
            json!({"op": "title_card_set", "id": "title_10", "text": {"text": "Bye"}}),
            json!({"changed": ["title_10"]}),
            ("/title_cards/0/text/font_size", 90.0.into()),
            json!({"op": "title_card_set", "id": "title_10", "text": {"size": 3}}),
            "ops[0].text.size: unknown field `size`, expected one of `text`, `color`, \
             `font_size`, `font_family`, `is_bold`, `is_italic`, `is_underline`, `align`, `w`, \
             `auto_size`, `fill`, `border`, `padding`",
        ),
        case(
            json!({"op": "title_card_remove", "id": "title_10"}),
            json!({"removed": ["title_10"]}),
            ("/title_cards", json!([])),
            json!({"op": "title_card_remove", "id": 10}),
            "ops[0].id: invalid type: integer `10`, expected a string",
        ),
        case(
            json!({"op": "marker_add", "time": at(14.19), "name": "intro ends"}),
            json!({"added": ["marker_13"], "time": at(14.2)}),
            ("/markers/1/time/at", 1_278_000.into()),
            json!({"op": "marker_add", "time": {"source": "src_8", "at": 1}, "name": ""}),
            "ops[0].time.source: there is no source \"src_8\"; use one of src_1, src_2, src_3",
        ),
        case(
            json!({"op": "marker_set", "id": "marker_11", "name": "six", "time": at(6.0)}),
            json!({"changed": ["marker_11"], "time": at(6.0)}),
            ("/markers/0/name", "six".into()),
            json!({"op": "marker_set", "id": "marker_11", "name": null}),
            "ops[0].name: invalid type: null, expected a string",
        ),
        case(
            json!({"op": "marker_remove", "id": "marker_11"}),
            json!({"removed": ["marker_11"]}),
            ("/markers", json!([])),
            json!({"op": "marker_remove", "id": "marker_1"}),
            "ops[0].id: there is no marker \"marker_1\"; use one of marker_11",
        ),
        case(
            json!({"op": "scene_set", "range": range(3.0, 5.0), "layout": "screen"}),
            json!({"changed": ["scene_12"], "added": ["scene_13", "scene_14"],
                "range": range(3.0, 5.0)}),
            ("/scenes/1/span/start", 450_000.into()),
            json!({"op": "scene_set", "range": range(3.0, 5.0)}),
            "ops[0]: missing field `layout`",
        ),
    ]
}

fn setting_cases() -> Vec<Case> {
    vec![
        case(
            json!({"op": "style_set", "padding": 0.08, "aspect": "sixteen_nine",
                "background": {"gradient": {"colors": ["#1b1f3a", "#3b2a6b"]}}}),
            json!({"changed": ["style"]}),
            ("/style/background/colors/1/red", (59.0 / 255.0).into()),
            json!({"op": "style_set", "padding": 0.8}),
            "ops[0].padding: 0.8 is out of range; use a number from 0 to 0.45",
        ),
        case(
            json!({"op": "cursor_set", "scale": 1.4, "ripple": {"enabled": true}}),
            json!({"changed": ["style.cursor"]}),
            ("/style/cursor/ripple/enabled", true.into()),
            json!({"op": "cursor_set", "ripple": {"strength": 2}}),
            "ops[0].ripple.strength: 2 is out of range; use a number from 0 to 1",
        ),
        case(
            json!({"op": "keys_set", "show": true, "linger": 1.2}),
            json!({"changed": ["style.keys"]}),
            ("/style/keys/linger", 108_000.into()),
            json!({"op": "keys_set", "linger": -1}),
            "ops[0].linger: -1.000 s is out of range; use a time from 0.000 s to 3600000.000 s",
        ),
        case(
            json!({"op": "watermark_set", "image": "logo.png", "corner": "top_left"}),
            json!({"changed": ["style.watermark"]}),
            ("/style/watermark/corner", "top_left".into()),
            json!({"op": "watermark_set", "size": 0.2}),
            "ops[0].image: is missing, and there is none yet; give a file path",
        ),
        case(
            json!({"op": "preset_apply",
                "preset": {"look": {"style": {"padding": 0.1}, "zoom": {"enabled": false}}}}),
            json!({"changed": ["zoom", "style"]}),
            ("/style/padding", 0.1.into()),
            json!({"op": "preset_apply", "preset": {"look": {"style": {"padding": 0.8}}}}),
            "ops[0].style.padding: 0.8 is out of range; use a number from 0 to 0.45",
        ),
        case(
            json!({"op": "crop_set", "rect": [0.0, 0.05, 1.0, 0.95]}),
            json!({"changed": ["crop"]}),
            ("/crop/h", 0.95.into()),
            json!({"op": "crop_set", "rect": [0, 0, 0, 1]}),
            "ops[0].rect: [0.0,0.0,0.0,1.0] is empty or leaves the picture; \
             use [x, y, w, h] from 0 to 1, with x + w and y + h up to 1",
        ),
        case(
            json!({"op": "camera_set", "size": 0.3, "shape": "square"}),
            json!({"changed": ["camera"]}),
            ("/camera/size", 0.3.into()),
            json!({"op": "camera_set", "size": 3}),
            "ops[0].size: 3 is out of range; use a number from 0.05 to 1",
        ),
        case(
            json!({"op": "audio_set", "source": "src_1", "audio_index": 0, "volume": 0.9}),
            json!({"changed": ["audio"]}),
            ("/audio/tracks/0/volume", 0.9.into()),
            json!({"op": "audio_set", "source": "src_1", "audio_index": 4, "mute": true}),
            "ops[0].audio_index: src_1 has no sound track 4; use one of 0",
        ),
        Case {
            editor: with_old_music,
            ..case(
                json!({"op": "music_set", "path": null}),
                json!({"changed": ["audio"]}),
                ("/audio/denoise", false.into()),
                json!({"op": "music_set", "path": "theme.ogg", "volume": 0.5}),
                "ops[0].op: music is one of the sounds now: add it with sound_add, and sound_set \
                 with \"repeat\": \"to_end\" and \"ducking\": {}; change it with sound_set, \
                 sound_replace and sound_remove",
            )
        },
        case(
            json!({"op": "denoise_set", "enabled": true}),
            json!({"changed": ["audio"]}),
            ("/audio/denoise", true.into()),
            json!({"op": "denoise_set", "enabled": "yes"}),
            "ops[0].enabled: invalid type: string \"yes\", expected a boolean",
        ),
        case(
            json!({"op": "mono_set", "enabled": true}),
            json!({"changed": ["audio"]}),
            ("/audio/mono", true.into()),
            json!({"op": "mono_set"}),
            "ops[0]: missing field `enabled`",
        ),
        case(
            json!({"op": "loudness_set", "enabled": true, "target_lufs": -18}),
            json!({"changed": ["audio"]}),
            ("/audio/loudness/target_lufs", (-18.0).into()),
            json!({"op": "loudness_set", "target_lufs": -3}),
            "ops[0].target_lufs: -3 is out of range; use a number from -24 to -14",
        ),
        case(
            json!({"op": "captions_enable", "enabled": true, "language": "en"}),
            json!({"changed": ["captions"]}),
            ("/captions/language", "en".into()),
            json!({"op": "captions_enable", "enabled": true, "lang": "en"}),
            "ops[0].lang: unknown field `lang`, expected `enabled` or `language`",
        ),
        case(
            json!({"op": "caption_style", "spoken_word_color": "#ffd12e", "max_lines": 1}),
            json!({"changed": ["captions"]}),
            ("/captions/style/max_lines", 1.into()),
            json!({"op": "caption_style", "size": 0.9}),
            "ops[0].size: 0.9 is out of range; use a number from 0.01 to 0.5",
        ),
        case(
            json!({"op": "word_list_set", "words": ["easyshot"]}),
            json!({"changed": ["captions"]}),
            ("/captions/word_list/0", "easyshot".into()),
            json!({"op": "word_list_set", "words": ["easyshot", 3]}),
            "ops[0].words[1]: invalid type: integer `3`, expected a string",
        ),
        case(
            json!({"op": "cover_set", "time": at(13.0)}),
            json!({"changed": ["cover_frame"], "time": at(13.0)}),
            ("/cover_frame/at", 1_170_000.into()),
            json!({"op": "cover_set", "time": at(-1.0)}),
            "ops[0].time.at: -1.000 s is outside src_1; use a time from 0 to 20.000 s",
        ),
        case(
            json!({"op": "export_set", "size": "4k", "format": "webm_av1"}),
            json!({"changed": ["export"]}),
            ("/export/size", "4k".into()),
            json!({"op": "export_set", "size": "8k"}),
            "ops[0].size: unknown variant `8k`, expected one of `720p`, `1080p`, `4k`",
        ),
        case(
            json!({"op": "range_set", "range": {"start": at(5.0), "end": at(13.0)}}),
            json!({"changed": ["range"], "range_start": at(5.0), "range_end": at(13.0)}),
            ("/range/end/at", 1_170_000.into()),
            json!({"op": "range_set", "range": {"start": at(5.0), "end": at(4.0)}}),
            "ops[0].range.end.at: 4.000 s is not after the start, 5.000 s",
        ),
    ]
}

pub fn cases() -> Vec<Case> {
    let mut cases = clip_cases();
    cases.extend(lane_cases());
    cases.extend(setting_cases());
    cases.extend(sound_cases());
    cases.extend(image_cases());
    cases
}

#[test]
fn every_op_does_its_edit_and_says_what_it_touched() {
    let mut names: Vec<String> = Vec::new();
    for case in cases() {
        let mut editor = (case.editor)();
        let op = &case.right;
        let answer = apply(&mut editor, json!([op])).unwrap_or_else(|e| panic!("{op}: {e}"));
        assert_eq!(
            serde_json::to_value(&answer.ops[0]).unwrap(),
            case.answer,
            "{op}"
        );
        let doc = serde_json::to_value(editor.document()).unwrap();
        let (pointer, value) = case.leaves;
        assert_eq!(doc.pointer(pointer), Some(&value), "{op}");
        let read: EditDocument = serde_json::from_value(doc).unwrap();
        assert_eq!(&read, editor.document());
        names.push(op["op"].as_str().unwrap().into());
    }
    names.sort();
    let mut all = Op::NAMES.to_vec();
    all.sort_unstable();
    assert_eq!(names, all);
}

#[test]
fn every_op_is_refused_with_the_path_the_value_and_what_is_allowed() {
    for case in cases() {
        let mut editor = (case.editor)();
        let before = saved(&editor);
        let op = &case.wrong;
        let error = apply(&mut editor, json!([op])).expect_err("it is refused");
        assert_eq!(error, case.error, "{op}");
        assert_eq!(saved(&editor), before);
        assert_eq!(editor.undo_step(), None);
    }
}
