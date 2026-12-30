#![allow(clippy::unwrap_used)]

#[cfg(feature = "gui")]
mod captions;
#[cfg(feature = "gui")]
mod correct;
mod history;
pub(crate) mod live;
#[cfg(feature = "gui")]
mod pictures;
mod skill;
#[cfg(feature = "gui")]
mod words;

use super::*;
use crate::cli::Cli;
use clap::{CommandFactory, Parser};
use es_model::{AudioTrack, RecordingCapture};
use es_store::edit::{EditLock, HeldBy, LockAttempt};
use std::fs;
use std::process::Command;
use tempfile::TempDir;

struct Fixture {
    root: TempDir,
    dir: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        Fixture::lasting(2)
    }

    fn lasting(seconds: u32) -> Fixture {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("demo.easyshot");
        fs::create_dir(&dir).unwrap();
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=s=320x180:r=30:d={seconds}"))
            .args(["-f", "lavfi", "-i", &format!("sine=d={seconds}")])
            .args(["-pix_fmt", "yuv420p"])
            .arg(dir.join("screen.mkv"))
            .status()
            .expect("ffmpeg is needed for these tests");
        assert!(status.success());
        let capture = RecordingCapture {
            fps: 30,
            audio_tracks: vec![AudioTrack::Mic],
            ..RecordingCapture::default()
        };
        es_store::recording::write(&dir, &capture).unwrap();
        let fixture = Fixture { root, dir };
        let config = fixture.paths().config_file();
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(config, "[agent]\nenabled = true\n").unwrap();
        fixture
    }

    fn paths(&self) -> es_store::Paths {
        es_store::Paths::rooted(&self.root.path().join("home"))
    }

    fn own_host(&self) -> Host {
        Host {
            config: Some(self.paths().config_file()),
            paths: Some(self.paths()),
            ..Host::user()
        }
    }

    fn run(&self, verb: StudioVerb) -> (i32, Value) {
        let call = StudioCall { verb, json: true };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_on(&self.own_host(), &call, &mut out, &mut err);
        let out = String::from_utf8(out).unwrap();
        assert_eq!((out.lines().count(), err.len()), (1, 0), "{out}");
        (code, serde_json::from_str(&out).unwrap())
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.path().join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn apply(&self, ops: Value, dry_run: bool, base_rev: Option<u64>) -> (i32, Value) {
        let mut batch = json!({});
        batch["ops"] = ops;
        let ops = self.file("ops.json", &batch.to_string());
        self.run(StudioVerb::Apply {
            project: self.dir.clone(),
            ops,
            dry_run,
            base_rev,
        })
    }

    fn open(&self) -> (i32, Value) {
        self.run(StudioVerb::Open {
            project: self.dir.clone(),
        })
    }

    fn describe(&self, detail: Detail) -> String {
        let (code, reply) = self.run(StudioVerb::Describe {
            project: self.dir.clone(),
            detail,
        });
        assert_eq!(code, 0, "{reply}");
        reply["outline"].as_str().unwrap().to_owned()
    }

    fn check(&self) -> (i32, Value) {
        self.run(StudioVerb::Check {
            project: self.dir.clone(),
        })
    }

    fn markers(&self) -> Vec<String> {
        let project = es_project::open(&self.dir).unwrap();
        let markers = &project.editor.document().markers;
        markers.iter().map(|m| m.name.clone()).collect()
    }

    fn saved(&self) -> bool {
        self.dir.join("edit.json").exists()
    }
}

fn marker(name: &str) -> Value {
    json!({"op": "marker_add", "time": {"source": "src_1", "at": 1}, "name": name})
}

#[test]
fn open_reports_the_facts_and_writes_no_edit() {
    let f = Fixture::new();
    let (code, reply) = f.open();
    assert_eq!(code, 0, "{reply}");
    assert_eq!(
        (&reply["kind"], &reply["rev"], &reply["edited"]),
        (&json!("studio"), &json!(0), &json!(false))
    );
    assert_eq!(
        (&reply["width"], &reply["fps"]),
        (&json!(320), &json!(30.0))
    );
    assert_eq!(reply["sound_tracks"][0]["role"], "mic");
    assert!(!f.saved());

    let gone = f.run(StudioVerb::Open {
        project: f.root.path().join("none.easyshot"),
    });
    assert_eq!((gone.0, &gone.1["error"]["code"]), (5, &json!("not_found")));
    let plain = f.run(StudioVerb::Open {
        project: f.root.path().to_path_buf(),
    });
    assert_eq!(plain.0, 4, "{}", plain.1);
}

#[test]
fn a_newer_edit_is_unsupported() {
    let f = Fixture::new();
    f.apply(json!([marker("a")]), false, None);
    let path = f.dir.join("edit.json");
    let text = fs::read_to_string(&path).unwrap();
    let mut newer: Value = serde_json::from_str(&text).unwrap();
    newer["version"] = json!(999);
    fs::write(&path, newer.to_string()).unwrap();
    let (code, reply) = f.run(StudioVerb::Describe {
        project: f.dir.clone(),
        detail: Detail::Summary,
    });
    assert_eq!((code, &reply["error"]["code"]), (6, &json!("unsupported")));
    assert_eq!(f.apply(json!([marker("b")]), false, None).0, 6);
    assert_eq!(fs::read_to_string(&path).unwrap(), newer.to_string());
}

#[test]
fn applies_add_up_and_a_dry_run_or_a_failed_batch_writes_nothing() {
    let f = Fixture::new();
    let (code, dry) = f.apply(json!([marker("a")]), true, None);
    assert_eq!(
        (code, &dry["rev"], &dry["dry_run"]),
        (0, &json!(1), &json!(true))
    );
    assert!(!f.saved());

    let broken = json!([marker("a"), {"op": "split", "time": {"source": "src_9", "at": 1}}]);
    let (code, reply) = f.apply(broken, false, None);
    let message = reply["error"]["message"].as_str().unwrap();
    assert_eq!(code, 4);
    assert!(message.starts_with("ops[1].time.source"), "{message}");
    assert!(!f.saved());

    assert_eq!(f.apply(json!([marker("a")]), false, None).1["rev"], 1);
    let (code, second) = f.apply(json!([marker("b")]), false, Some(1));
    assert_eq!((code, &second["rev"]), (0, &json!(2)));
    assert_eq!(f.markers(), ["a", "b"]);
    assert_eq!(f.open().1["edited"], true);

    let (code, stale) = f.apply(json!([marker("c")]), false, Some(1));
    assert_eq!(code, 4);
    assert!(
        stale["error"]["message"]
            .as_str()
            .unwrap()
            .contains("base_rev")
    );
    assert_eq!(f.markers(), ["a", "b"]);
}

#[test]
fn what_is_saved_before_the_lock_is_kept() {
    let f = Fixture::new();
    let batch = |name| Batch::from_json(&json!({"ops": [marker(name)]}).to_string()).unwrap();
    let mut other = Some(batch("theirs"));
    let done = apply::apply(&f.own_host(), &f.dir, &batch("ours"), false, || {
        if let Some(other) = other.take() {
            apply::apply(&f.own_host(), &f.dir, &other, false, || {}).unwrap();
        }
    });
    assert_eq!(done.unwrap().value["rev"], 2);
    assert_eq!(f.markers(), ["theirs", "ours"]);
}

#[test]
fn a_held_lock_says_who_and_since_when() {
    let f = Fixture::new();
    let lock = EditLock::take(&f.dir, HeldBy::Window).unwrap();
    assert!(matches!(lock, LockAttempt::Taken(_)));
    let (code, reply) = f.apply(json!([marker("a")]), false, None);
    let message = reply["error"]["message"].as_str().unwrap();
    assert_eq!(code, 1);
    assert!(message.contains("held by the window since 2"), "{message}");
    assert!(reply["error"]["hint"].is_string());
    assert!(!f.saved());
}

#[test]
fn a_path_in_an_op_stays_in_the_project_or_names_a_real_file() {
    let f = Fixture::new();
    let outside = f.file("outside.png", "x");
    fs::write(f.dir.join("inside.png"), "x").unwrap();
    std::os::unix::fs::symlink(&outside, f.dir.join("link.png")).unwrap();
    let watermark = |p: &Path| json!({"op": "watermark_set", "image": p});

    for bad in [
        Path::new("../outside.png"),
        Path::new("link.png"),
        Path::new("none.png"),
        &f.root.path().join("none.png"),
        f.root.path(),
    ] {
        let (code, reply) = f.apply(json!([marker("a"), watermark(bad)]), true, None);
        let message = reply["error"]["message"].as_str().unwrap();
        assert_eq!(code, 4, "{bad:?}");
        assert!(message.starts_with("ops[1].image:"), "{message}");
    }
    for good in [Path::new("inside.png"), &outside] {
        let (code, reply) = f.apply(json!([watermark(good)]), true, None);
        assert_eq!(code, 0, "{good:?} {reply}");
    }
    for (op, field) in [
        (
            json!({"op": "preset_apply", "preset": {"look": {"style": {
                "watermark": {"image": "link.png", "corner": "top_left", "size": 0.2,
                    "opacity": 1}}}}}),
            "ops[0].preset.look.style.watermark.image:",
        ),
        (
            json!({"op": "preset_apply", "preset": {"look": {"style": {
                "background": {"type": "wallpaper", "path": "none.png"}}}}}),
            "ops[0].preset.look.style.background.path:",
        ),
        (
            json!({"op": "music_set", "path": "inside.png"}),
            "ops[0].op: music is one of the sounds now: add it with sound_add",
        ),
        (
            json!({"op": "style_set", "background": {"wallpaper": {"path": "link.png"}}}),
            "ops[0].background.wallpaper.path:",
        ),
        (
            json!({"op": "source_add", "kind": "imported", "path": "inside.png", "duration": 1,
                "width": 2, "height": 2, "fps": {"num": 30, "den": 1}}),
            "ops[0].op: source_add is not available",
        ),
        (
            json!({"op": "sound_add", "path": "link.png", "duration": 1, "at": 0}),
            "ops[0].path:",
        ),
        (
            json!({"op": "sound_replace", "id": "sound_1", "path": "../outside.png",
                "duration": 1}),
            "ops[0].path:",
        ),
        (
            json!({"op": "image_add", "path": "link.png", "width": 2, "height": 2, "at": 0}),
            "ops[0].path:",
        ),
        (
            json!({"op": "image_replace", "id": "image_1", "path": "../outside.png",
                "width": 2, "height": 2}),
            "ops[0].path:",
        ),
    ] {
        let (code, reply) = f.apply(json!([op]), true, None);
        let message = reply["error"]["message"].as_str().unwrap();
        assert_eq!(code, 4);
        assert!(message.starts_with(field), "{message}");
    }
}

#[test]
fn ops_over_the_size_limit_or_missing_are_refused() {
    let f = Fixture::new();
    for (ops, expected) in [
        (f.file("big.json", &" ".repeat((1 << 20) + 1)), 4),
        (f.root.path().join("none.json"), 5),
    ] {
        let (code, reply) = f.run(StudioVerb::Apply {
            project: f.dir.clone(),
            ops,
            dry_run: false,
            base_rev: None,
        });
        assert_eq!(code, expected, "{reply}");
    }
}

#[test]
fn the_outline_of_a_full_document_stays_short_and_holds_text_as_data() {
    let f = Fixture::new();
    let long = format!("one\n\u{1b}two \"three\" {}", "x".repeat(200));
    let mut ops: Vec<Value> = (0..60).map(|_| marker(&long)).collect();
    for i in 0..30 {
        let at = f64::from(i) * 0.06;
        ops.push(json!({"op": "zoom_add",
            "range": {"source": "src_1", "start": at, "end": at + 0.05}}));
    }
    assert_eq!(f.apply(Value::from(ops), false, None).0, 0);

    let short = f.describe(Detail::Summary);
    assert!(short.lines().count() <= 40, "{short}");
    assert!(short.contains("Markers (60): marker_"), "{short}");
    assert!(short.contains("and 54 more"), "{short}");
    assert!(!short.contains('\u{1b}'));
    assert!(short.contains("\"one  two 'three' xxx"), "{short}");
    assert!(!short.contains(&"x".repeat(41)), "{short}");

    let full = f.describe(Detail::Full);
    let listed = |prefix: &str| full.lines().filter(|l| l.starts_with(prefix)).count();
    assert_eq!((listed("  marker_"), listed("  zoom_")), (60, 30), "{full}");
}

#[test]
fn the_outline_names_sound_pieces_and_changed_clip_sound_when_there_are_any() {
    let f = Fixture::new();
    fs::write(f.dir.join("song.ogg"), "x").unwrap();
    let plain = f.describe(Detail::Summary);
    assert!(!plain.contains("ound pieces"), "{plain}");
    let clip = es_project::open(&f.dir).unwrap();
    let clip = clip.editor.document().clips[0].id;
    let (code, reply) = f.apply(
        json!([
            {"op": "split", "output_at": 1, "as": "later"},
            {"op": "clip_sound_set", "clip": "later", "audio_index": 0, "volume": 0.5},
            {"op": "sound_free", "clip": clip, "audio_index": 0},
            {"op": "sound_add", "path": "song.ogg", "duration": 3, "at": 0.5, "as": "song"},
            {"op": "sound_set", "id": "song", "volume": 0.8, "mute": true},
        ]),
        false,
        None,
    );
    assert_eq!(code, 0, "{reply}");
    let added = |op: usize, i: usize| reply["ops"][op]["added"][i].as_str().unwrap();
    let (later, free, song) = (added(0, 0), added(2, 0), added(3, 1));
    let outline = f.describe(Detail::Summary);
    for line in [
        format!("Changed clip sound (2): {clip} track 0 removed | {later} track 0 50%"),
        format!(
            "Sound pieces, in seconds of the video (2): {free} src_1 track 0 0-1 100% | \
             {song} \"song.ogg\" 0.5-3.5 80% muted"
        ),
    ] {
        assert!(outline.lines().any(|l| l == line), "{line}\n{outline}");
    }
    assert_eq!(outline.lines().count(), plain.lines().count() + 2);

    let on = json!({"op": "sound_set", "id": song, "repeat": "to_end", "ducking": {}});
    let (code, reply) = f.apply(json!([on]), false, None);
    assert_eq!(code, 0, "{reply}");
    let to_end = format!("{song} \"song.ogg\" 0.5-2 80% muted repeats quieter under speech");
    let outline = f.describe(Detail::Summary);
    assert!(outline.contains(&to_end), "{to_end}\n{outline}");
}

#[test]
fn the_outline_names_images_when_there_are_any() {
    let f = Fixture::new();
    fs::write(f.dir.join("logo.png"), "x").unwrap();
    let plain = f.describe(Detail::Summary);
    assert!(!plain.contains("Images"), "{plain}");
    let add = |at| {
        json!({"op": "image_add", "path": "logo.png", "width": 400, "height": 100,
        "at": at, "length": 1})
    };
    let mut over = add(1.0);
    over["place"] = json!("fill");
    let (code, reply) = f.apply(json!([add(0.5), over]), false, None);
    assert_eq!(code, 0, "{reply}");
    let id = |op: usize| reply["ops"][op]["added"][0].as_str().unwrap();
    let faint = json!({"op": "image_set", "id": id(1), "opacity": 0.4});
    assert_eq!(f.apply(json!([faint]), false, None).0, 0);
    let line = format!(
        "Images, in seconds of the video, a later one over an earlier one (2): \
         {} \"logo.png\" 400x100 0.5-1.5 at 0.5,0.5 width 0.5 | \
         {} \"logo.png\" 400x100 1-2 fill opacity 0.4",
        id(0),
        id(1)
    );
    let outline = f.describe(Detail::Summary);
    assert!(outline.lines().any(|l| l == line), "{line}\n{outline}");
    assert_eq!(outline.lines().count(), plain.lines().count() + 1);
}

#[test]
fn an_image_given_without_its_size_gets_that_of_its_file() {
    let f = Fixture::new();
    let picture = |name: &str, width, height| {
        let image = image::RgbImage::new(width, height);
        image.save(f.dir.join(name)).unwrap();
    };
    picture("logo.png", 40, 10);
    picture("photo.jpg", 30, 60);
    fs::write(f.dir.join("words.png"), "x").unwrap();
    let sizes = || -> Vec<_> {
        let project = es_project::open(&f.dir).unwrap();
        let images = &project.editor.document().images;
        images.iter().map(|i| (i.width, i.height)).collect()
    };
    let add = json!({"op": "image_add", "path": "logo.png", "at": 0, "as": "logo"});
    let given = json!({"op": "image_add", "path": "logo.png", "at": 0, "width": 4, "height": 3});
    let (code, reply) = f.apply(json!([add, given]), false, None);
    assert_eq!((code, sizes()), (0, vec![(40, 10), (4, 3)]), "{reply}");
    let id = &reply["ops"][0]["added"][0];
    let replace = json!({"op": "image_replace", "id": id, "path": "photo.jpg"});
    let (code, reply) = f.apply(json!([replace]), false, None);
    assert_eq!((code, sizes()), (0, vec![(30, 60), (4, 3)]), "{reply}");

    let half = json!({"op": "image_add", "path": "logo.png", "at": 0, "width": 4});
    let words = json!({"op": "image_add", "path": "words.png", "at": 0});
    for (op, field) in [(half, "ops[0].height: "), (words, "ops[0].path: ")] {
        let (code, reply) = f.apply(json!([op]), true, None);
        let message = reply["error"]["message"].as_str().unwrap();
        assert_eq!(code, 4);
        assert!(message.starts_with(field), "{message}");
    }
}

#[test]
fn check_lists_what_is_wrong() {
    let f = Fixture::new();
    f.apply(json!([marker("a")]), false, None);
    let (code, good) = f.check();
    assert_eq!((code, &good["valid"]), (0, &json!(true)), "{good}");

    let path = f.dir.join("edit.json");
    let mut bad: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    bad["style"]["padding"] = json!(9);
    bad["style"]["shadow"] = json!(9);
    fs::write(&path, bad.to_string()).unwrap();
    let (code, reply) = f.check();
    assert_eq!((code, &reply["valid"]), (1, &json!(false)), "{reply}");
    assert_eq!(reply["errors"].as_array().unwrap().len(), 2);
}

#[test]
fn schema_is_printed_for_the_two_names_only() {
    let f = Fixture::new();
    for what in [SchemaOf::Edit, SchemaOf::Ops] {
        let (code, reply) = f.run(StudioVerb::Schema { what });
        assert_eq!(code, 0);
        assert!(reply["schema"]["properties"].is_object(), "{reply}");
    }
    assert!(Cli::try_parse_from(["easyshot", "agent", "studio", "schema", "both"]).is_err());
}

#[test]
fn a_closed_recording_is_neither_read_nor_edited_while_agent_access_is_off() {
    let f = Fixture::new();
    let config = f.paths().config_file();
    for text in ["", "[agent]\nenabled = false\n", "not a config"] {
        fs::write(&config, text).unwrap();
        for (code, reply) in [f.open(), f.apply(json!([marker("a")]), false, None)] {
            assert_eq!((code, &reply["error"]["code"]), (7, &json!("access_off")));
            let hint = reply["error"]["hint"].as_str().unwrap();
            assert!(hint.contains("Settings › Agents"), "{hint}");
        }
        assert!(!f.saved());
    }
    fs::remove_file(&config).unwrap();
    assert_eq!(f.open().0, 7);
}

#[test]
fn a_project_an_agent_makes_starts_with_the_look_for_new_videos() {
    use es_model::studio::{Look, PresetContent, StudioPreset};
    use es_store::studio_presets;
    let f = Fixture::new();
    let mut look = Look::default();
    look.style.padding = 0.31;
    let preset = StudioPreset {
        id: serde_json::from_value(json!("00000000-0000-0000-0000-000000000007")).unwrap(),
        name: "Talks".into(),
        content: PresetContent::Look(Box::new(look)),
    };
    let saved = studio_presets::save(&f.paths(), &preset).unwrap();
    studio_presets::set_default(&f.paths(), Some(saved.id)).unwrap();
    assert_eq!(f.open().1["warnings"], json!([]));

    studio_presets::delete(&f.paths(), saved.id).unwrap();
    let told = f.open().1["warnings"].to_string();
    assert!(told.contains("look for new videos"), "{told}");

    studio_presets::save(&f.paths(), &preset).unwrap();
    let (code, reply) = f.apply(json!([marker("a")]), false, None);
    assert_eq!(code, 0, "{reply}");
    studio_presets::set_default(&f.paths(), None).unwrap();
    let project = es_project::open(&f.dir).unwrap();
    assert_eq!(project.editor.document().style.padding, 0.31);
    studio_presets::delete(&f.paths(), saved.id).unwrap();
    assert_eq!(f.open().1["warnings"], json!([]), "it is edited now");
}
