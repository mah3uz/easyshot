use es_geom::PVec;
use es_model::studio::*;
use es_model::{
    AnnoShape, AnnoShapeId, ArrowProps, AudioTrack, BackgroundColor, BackgroundStyle, Envelope,
    FormatKind, Header, Migrated, ShapeKind, Swatch, TextAlign, TextProps, migrate,
};
use serde_json::{Value, json};

const FIXTURE: &str = include_str!("../../../../tests/fixtures/formats/edit/v1.json");
const V2: &str = include_str!("../../../../tests/fixtures/formats/edit/v2.json");
const V3: &str = include_str!("../../../../tests/fixtures/formats/edit/v3.json");
const V4: &str = include_str!("../../../../tests/fixtures/formats/edit/v4.json");
const NEWER: &str = include_str!("../../../../tests/fixtures/formats/edit/newer.json");

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

pub fn full() -> EditDocument {
    let mut ids = IdCounter::default();
    let (screen, extra): (SourceId, SourceId) = (ids.mint(), ids.mint());
    let span = |source, start, end| SourceSpan {
        source,
        start: ms(start),
        end: ms(end),
    };
    let at = |source, t| SourceTime { source, at: ms(t) };
    let ntsc = FrameRate::new(30_000, 1001).expect("a rate");

    let mut fast = Clip::new(ids.mint(), span(screen, 30_000, 58_500));
    fast.speed_percent = Speed::from_percent(400).expect("a speed");
    fast.sped_audio = SpedAudio::Mute;
    fast.hide_cursor = true;
    let clips = vec![
        Clip::new(ids.mint(), span(screen, 2_000, 30_000)),
        Clip::new(ids.mint(), span(extra, 0, 20_000)),
        fast,
    ];

    let mut pinned = ZoomCue::new(ids.mint(), span(extra, 1_000, 4_000), CueOrigin::Manual);
    pinned.scale = 2.5;
    pinned.focus = ZoomFocus::Pinned { x: 0.62, y: 0.3 };
    pinned.ease = ZoomEase::Linear;
    let mut auto = ZoomCue::new(ids.mint(), span(screen, 7_700, 10_500), CueOrigin::Auto);
    auto.locked = true;

    let rect = UnitRect {
        x: 0.1,
        y: 0.2,
        w: 0.3,
        h: 0.1,
    };
    let masks = [
        MaskEffect::BLUR,
        MaskEffect::PIXELATE,
        MaskEffect::HIGHLIGHT,
    ]
    .map(|effect| Mask {
        id: ids.mint(),
        span: span(screen, 5_000, 9_000),
        rect,
        effect,
    })
    .to_vec();

    let arrow = AnnoShape {
        id: AnnoShapeId(
            "00000000-0000-4000-8000-000000000001"
                .parse()
                .expect("a uuid"),
        ),
        ..AnnoShape::new(
            200.0,
            120.5,
            ShapeKind::Arrow(ArrowProps {
                end: PVec::new(80.0, -40.0),
                ..ArrowProps::default()
            }),
        )
    };
    let title = TextProps {
        text: "Getting started".into(),
        swatch: Swatch::white(),
        font_size: 96.0,
        align: TextAlign::Middle,
        ..TextProps::default()
    };

    EditDocument {
        rev: 13,
        timebase: Timebase,
        fps: FrameRate::FPS_60,
        sources: vec![
            Source {
                id: screen,
                kind: SourceKind::Recorded,
                path: "screen.mkv".into(),
                camera_path: Some("camera.mkv".into()),
                duration: ms(60_000),
                width: 2560,
                height: 1440,
                rotation: 0,
                fps: FrameRate::FPS_60,
                offsets: Offsets {
                    mic: ms(-120),
                    system: Ticks::ZERO,
                    camera: ms(40),
                },
            },
            Source {
                id: extra,
                kind: SourceKind::Imported,
                path: "/videos/intro.mp4".into(),
                camera_path: None,
                duration: ms(20_000),
                width: 1080,
                height: 1920,
                rotation: 90,
                fps: ntsc,
                offsets: Offsets::default(),
            },
        ],
        clips,
        zoom: Zoom {
            enabled: true,
            speed: ZoomSpeed::Slow,
            cues: vec![auto, pinned],
        },
        masks,
        annotations: vec![Annotation::new(
            ids.mint(),
            span(screen, 12_000, 15_000),
            arrow,
        )],
        title_cards: vec![TitleCard::new(ids.mint(), span(extra, 0, 2_000), title)],
        crop: Some(UnitRect {
            x: 0.0,
            y: 0.05,
            w: 1.0,
            h: 0.95,
        }),
        style: VideoStyle {
            background: BackgroundStyle::Solid(BackgroundColor::custom(0.1, 0.2, 0.3)),
            aspect: VideoAspect::NineSixteen,
            fit: VideoFit::FollowPointer,
            watermark: Some(Watermark::new("assets/logo.png".into())),
            ..VideoStyle::default()
        },
        scenes: vec![
            Scene {
                id: ids.mint(),
                span: span(screen, 0, 10_000),
                layout: Layout::Camera,
                transition: Transition::Cut,
            },
            Scene {
                id: ids.mint(),
                span: span(screen, 10_000, 20_000),
                layout: Layout::SideBySide,
                transition: Transition::Spring,
            },
        ],
        camera: CameraStyle::default(),
        audio: Audio {
            tracks: vec![
                SoundTrack::new(screen, 0, Some(AudioTrack::System)),
                SoundTrack::new(screen, 1, Some(AudioTrack::Mic)),
                SoundTrack::new(extra, 0, None),
            ],
            music: Some(Music::new("assets/theme.ogg".into())),
            denoise: true,
            ..Audio::default()
        },
        captions: Captions {
            enabled: true,
            language: Some("en".into()),
            style: CaptionStyle::highlight(),
            word_list: vec!["easyshot".into(), "Hyprland".into()],
        },
        images: Vec::new(),
        markers: vec![Marker {
            id: ids.mint(),
            time: at(screen, 14_200),
            name: "Settings".into(),
        }],
        cover_frame: Some(at(screen, 13_000)),
        export: ExportSettings {
            format: ExportFormat::WebmAv1,
            size: ExportSize::P2160,
            ..ExportSettings::default()
        },
        range: Some(EditRange {
            start: at(screen, 5_000),
            end: at(extra, 1_000),
        }),
        next_id: ids,
    }
}

pub fn with_sounds() -> EditDocument {
    let mut doc = full();
    let screen = doc.sources[0].id;
    doc.clips[0].sounds = vec![
        ClipTrack {
            volume: 0.5,
            ..ClipTrack::new(1)
        },
        ClipTrack {
            removed: true,
            ..ClipTrack::new(0)
        },
    ];
    let file = doc.next_id.mint();
    doc.audio.files = vec![SoundFile {
        id: file,
        path: "/music/door.wav".into(),
        duration: ms(3_000),
    }];
    let track = SoundMedia::Track {
        source: screen,
        audio_index: 1,
    };
    let freed = doc.next_id.mint();
    let freed = SoundPiece::new(freed, track, ms(30_000), ms(58_500), Ticks(2_520_017));
    let added = doc.next_id.mint();
    let added = SoundPiece::new(
        added,
        SoundMedia::File { file },
        ms(500),
        ms(2_500),
        ms(9_000),
    );
    doc.audio.pieces = vec![
        SoundPiece {
            speed_percent: Speed::from_percent(400).expect("a speed"),
            mute: true,
            ..freed
        },
        SoundPiece {
            volume: 1.5,
            fade_in: ms(300),
            fade_out: ms(1_700),
            ..added
        },
    ];
    doc
}

pub fn with_repeats() -> EditDocument {
    let mut doc = with_sounds();
    doc.audio.pieces[0].repeat = Repeat::For(ms(20_000));
    doc.audio.pieces[0].begins = Some(Ticks(3_000_000));
    doc.audio.pieces[1].repeat = Repeat::ToEnd;
    doc.audio.pieces[1].ducking = Some(Ducking::default());
    doc
}

pub fn with_images() -> EditDocument {
    let mut doc = with_repeats();
    let (under, over) = (doc.next_id.mint(), doc.next_id.mint());
    let under = ImagePiece::new(
        under,
        "/pictures/logo.png".into(),
        (800, 600),
        ms(4_000),
        1.5,
    );
    let over = ImagePiece::new(over, "assets/end.webp".into(), (900, 1600), Ticks(17), 1.5);
    doc.images = vec![
        ImagePiece {
            place: ImagePlace::Free {
                x: 0.75,
                y: 0.25,
                width: 0.4,
            },
            opacity: 0.8,
            corners: 0.05,
            fade_out: ms(1_000),
            ..under
        },
        ImagePiece {
            place: ImagePlace::Fill,
            length: ms(9_000),
            fade_in: Ticks::ZERO,
            ..over
        },
    ];
    doc
}

fn opened(text: &str, version: u32) -> EditDocument {
    let value: Value = serde_json::from_str(text).expect("JSON");
    assert_eq!(value["version"], version);
    let Ok(Migrated::Current(current)) = migrate(FormatKind::Edit, version, value) else {
        panic!("version {version} is not newer");
    };
    let file: Envelope<EditDocument> = serde_json::from_value(current).expect("a document");
    assert_eq!(file.format, FormatKind::Edit.name());
    assert_eq!(file.version, FormatKind::Edit.version());
    assert_eq!(file.body.check(), Ok(()));
    file.body
}

fn written(document: EditDocument) -> Value {
    let envelope = Envelope {
        version: document.format_version(),
        ..Envelope::new(FormatKind::Edit, document)
    };
    let text = serde_json::to_string(&envelope).expect("JSON");
    serde_json::from_str(&text).expect("JSON")
}

#[test]
fn the_v4_fixture_keeps_images_with_their_place_and_look() {
    let document = opened(V4, 4);
    assert_eq!(document, with_images());
    let same: Value = serde_json::from_str(V4).unwrap();
    assert_eq!(written(document), same);
}

#[test]
fn the_v3_fixture_keeps_what_repeats_and_what_is_quieter_under_speech() {
    let document = opened(V3, 3);
    assert_eq!(document, with_repeats());
    let same: Value = serde_json::from_str(V3).unwrap();
    assert_eq!(written(document), same);
}

#[test]
fn the_v2_fixture_opens_with_pieces_that_play_once_and_only_its_version_changes() {
    let document = opened(V2, 2);
    assert_eq!(document, with_sounds());
    let mut expected: Value = serde_json::from_str(V2).unwrap();
    expected["version"] = 3.into();
    assert_eq!(written(document), expected);
}

/// An older easyshot would drop the images, so it must see their file as newer, and only theirs.
#[test]
fn only_files_with_images_are_newer_than_the_third_version() {
    assert_eq!(FormatKind::Edit.version(), 4);
    assert_eq!(FormatKind::EditHistory.version(), 4);
    let step = |document| HistoryStep {
        document,
        label: None,
        client_id: None,
        time: time::OffsetDateTime::UNIX_EPOCH,
    };
    let plain = EditHistory {
        current: with_repeats(),
        undo: vec![step(full())],
        redo: vec![step(with_sounds())],
    };
    assert_eq!(plain.format_version(), 3);
    let [mut current, mut undo, mut redo] = [(); 3].map(|()| plain.clone());
    current.current = with_images();
    undo.undo.push(step(with_images()));
    redo.redo.push(step(with_images()));
    for history in [current, undo, redo] {
        assert_eq!(history.format_version(), 4);
    }
}

#[test]
fn the_v1_fixture_opens_as_the_same_document_and_only_its_version_changes() {
    let document = opened(FIXTURE, 1);
    assert_eq!(document, full());
    let mut expected: Value = serde_json::from_str(FIXTURE).unwrap();
    expected["version"] = 3.into();
    assert_eq!(written(document), expected);
}

#[test]
fn a_newer_document_is_read_only_and_never_parsed_as_current() {
    let header: Header = serde_json::from_str(NEWER).unwrap();
    assert_eq!(header.format, FormatKind::Edit.name());
    assert!(serde_json::from_str::<Envelope<EditDocument>>(NEWER).is_err());
    let value = serde_json::from_str(NEWER).unwrap();
    assert_eq!(
        migrate(FormatKind::Edit, header.version, value).unwrap(),
        Migrated::NewerReadOnly { version: 99 }
    );
}

#[test]
fn an_empty_document_is_sound_and_missing_optional_parts_take_their_defaults() {
    let empty = EditDocument::default();
    assert_eq!(empty.check(), Ok(()));
    let bare = json!({
        "rev": 0, "next_id": 1, "timebase": 90000, "fps": {"num": 30, "den": 1},
        "sources": [], "clips": [],
    });
    assert_eq!(
        serde_json::from_value::<EditDocument>(bare.clone()).unwrap(),
        empty
    );
    for needed in ["rev", "next_id", "timebase", "fps", "sources", "clips"] {
        let mut v = bare.clone();
        v.as_object_mut().unwrap().remove(needed);
        assert!(
            serde_json::from_value::<EditDocument>(v).is_err(),
            "a file without {needed} would open as an empty edit"
        );
    }
}

#[test]
fn a_file_with_unknown_words_or_another_timebase_does_not_open() {
    let good = serde_json::to_value(full()).unwrap();
    for (pointer, bad) in [
        ("/timebase", json!(48000)),
        ("/clips/0/speed_percent", json!(900)),
        ("/clips/0/sped_audio", json!("chipmunk")),
        ("/clips/0/span/start", json!(1.5)),
        ("/clips/0/id", json!("zoom_4")),
        ("/zoom/cues/0/focus", json!({"type": "elsewhere"})),
        ("/masks/0/effect", json!({"type": "blur"})),
        ("/sources/0/fps", json!({"num": 0, "den": 1})),
        ("/sources/1/rotation", json!(-90)),
        ("/export/format", json!("avi")),
    ] {
        let mut v = good.clone();
        *v.pointer_mut(pointer).expect(pointer) = bad;
        assert!(
            serde_json::from_value::<EditDocument>(v).is_err(),
            "{pointer}"
        );
    }
}

#[test]
fn an_id_is_not_given_again_after_its_item_is_deleted_and_the_file_reopened() {
    let mut doc = full();
    let gone = doc.markers.pop().unwrap().id;
    let mut doc: EditDocument =
        serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
    let next: MarkerId = doc.next_id.mint();
    assert_eq!(next.number(), gone.number() + 1);
    assert_eq!(doc.check(), Ok(()));
}

#[test]
fn defaults_equal_the_documented_ones() {
    let doc = EditDocument::default();
    let c = &doc.style.cursor;
    assert_eq!(
        (c.smoothing, c.scale, c.click_scale),
        (Smoothing::Mellow, 1.0, 0.8)
    );
    assert_eq!(
        [c.idle_delay, c.idle_fade_out, c.idle_fade_in, c.click_time],
        [ms(2000), ms(400), ms(250), ms(130)]
    );
    assert!(c.show && !c.hide_idle && !c.ripple.enabled);
    assert_eq!(c.ripple.duration, ms(600));
    let keys = &doc.style.keys;
    assert_eq!((keys.linger, keys.fade), (ms(800), ms(150)));
    assert_eq!(
        (doc.style.padding, doc.style.corner_radius * 1080.0),
        (0.07, 12.0)
    );
    let cam = &doc.camera;
    assert_eq!(
        (cam.default_layout, cam.shape),
        (Layout::Pip, CameraShape::Circle)
    );
    assert_eq!(
        (cam.corner, cam.size, cam.zoom_scale),
        (Corner::BottomRight, 0.22, 0.7)
    );
    assert_eq!(doc.audio.loudness.target_lufs, -16.0);
    let captions = &doc.captions.style;
    assert_eq!((captions.max_chars, captions.max_lines), (42, 2));
    assert_eq!(doc.export.size.short_side(), 1080);
    assert_eq!(doc.export.fps, FrameRate::FPS_30);
    assert_eq!(full().zoom.cues[0].scale, 1.8);
    let a = &full().annotations[0];
    assert_eq!((a.fade_in, a.fade_out), (ms(200), ms(200)));
    let percents = Speed::PRESETS.map(Speed::percent);
    assert_eq!(percents, [25, 50, 100, 150, 200, 400, 800]);
}

fn parts<'a>(root: &'a Value, schema: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(schema);
    if let Some(r) = schema["$ref"].as_str() {
        parts(root, root.pointer(&r[1..]).expect("a definition"), out);
    }
    for key in ["oneOf", "anyOf"] {
        for s in schema[key].as_array().into_iter().flatten() {
            parts(root, s, out);
        }
    }
}

fn undescribed(root: &Value, schemas: &[&Value], value: &Value, path: &str) -> Vec<String> {
    let mut all = Vec::new();
    for s in schemas {
        parts(root, s, &mut all);
    }
    match value {
        Value::Object(fields) => fields
            .iter()
            .flat_map(|(name, v)| {
                let path = format!("{path}.{name}");
                let named: Vec<_> = all
                    .iter()
                    .filter_map(|s| s["properties"].get(name))
                    .collect();
                if named.is_empty() {
                    vec![path]
                } else {
                    undescribed(root, &named, v, &path)
                }
            })
            .collect(),
        Value::Array(items) => {
            let of: Vec<_> = all.iter().filter_map(|s| s.get("items")).collect();
            items
                .iter()
                .flat_map(|v| undescribed(root, &of, v, &format!("{path}[]")))
                .collect()
        }
        _ => Vec::new(),
    }
}

#[test]
fn the_schema_describes_every_field_the_file_has() {
    let schema = serde_json::to_value(EditDocument::json_schema()).unwrap();
    let file: Value = serde_json::from_str(V4).unwrap();
    assert_eq!(undescribed(&schema, &[&schema], &file, "$"), [""; 0]);

    let defs = &schema["$defs"];
    assert_eq!(defs["ClipId"]["pattern"], "^clip_[1-9][0-9]*$");
    assert_eq!(defs["Timebase"]["const"], 90_000);
    assert_eq!(defs["Speed"]["maximum"], 800);
    let required = schema["required"].as_array().unwrap();
    assert!(required.contains(&json!("clips")) && !required.contains(&json!("crop")));
}
