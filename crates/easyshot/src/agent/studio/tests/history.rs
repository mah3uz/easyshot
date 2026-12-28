use super::*;
use es_model::studio::{EditDocument, ImagePiece, Music, SoundFile};

impl Fixture {
    fn step(&self, undo: bool, steps: u32, base_rev: Option<u64>) -> (i32, Value) {
        let project = self.dir.clone();
        self.run(match undo {
            true => StudioVerb::Undo {
                project,
                steps,
                base_rev,
            },
            false => StudioVerb::Redo {
                project,
                steps,
                base_rev,
            },
        })
    }

    fn undo(&self) -> (i32, Value) {
        self.step(true, 1, None)
    }

    fn history(&self) -> (i32, Value) {
        self.run(StudioVerb::History {
            project: self.dir.clone(),
        })
    }

    fn content(&self) -> Value {
        let mut value = serde_json::to_value(self.document()).unwrap();
        let fields = value.as_object_mut().unwrap();
        fields.remove("rev");
        fields.remove("next_id");
        value
    }

    fn document(&self) -> EditDocument {
        es_project::open(&self.dir)
            .unwrap()
            .editor
            .document()
            .clone()
    }

    fn steps_file(&self) -> PathBuf {
        self.dir.join("edit-history.json")
    }

    fn forge(&self, change: impl FnOnce(&mut EditDocument)) {
        let mut history = es_project::history(&self.dir).unwrap().unwrap();
        change(&mut history.undo.last_mut().unwrap().document);
        let LockAttempt::Taken(lock) = EditLock::take(&self.dir, HeldBy::Agent).unwrap() else {
            panic!("free");
        };
        lock.write_history(&mut history).unwrap();
    }
}

fn message(reply: &Value) -> &str {
    reply["error"]["message"].as_str().unwrap()
}

#[test]
fn undo_and_redo_work_across_calls_and_never_give_an_id_twice() {
    let f = Fixture::new();
    f.apply(json!([marker("a")]), false, None);
    let one = f.content();
    f.apply(json!([marker("b")]), false, None);
    let next_id = f.document().next_id;

    let (code, first) = f.undo();
    assert_eq!((code, &first["rev"]), (0, &json!(3)), "{first}");
    assert_eq!(f.content(), one);
    assert_eq!(first["undone"], json!([null]));
    assert_eq!(first["ops"][0]["removed"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&first["undo_left"], &first["redo_left"]),
        (&json!(1), &json!(1))
    );
    f.undo();
    assert_eq!(f.markers(), [""; 0]);
    let (_, listed) = f.history();
    assert_eq!(listed["redo"].as_array().unwrap().len(), 2);
    assert!(listed["redo"][0]["time"].is_string());
    assert!(listed["redo"][0].get("document").is_none());

    let (code, redone) = f.step(false, 1, Some(4));
    assert_eq!((code, &redone["rev"]), (0, &json!(5)), "{redone}");
    assert_eq!(f.content(), one);
    assert_eq!(f.document().next_id, next_id);

    f.apply(json!([marker("c")]), false, None);
    assert!(message(&f.step(false, 1, None).1).contains("nothing to redo"));
    let ids: Vec<String> = f
        .document()
        .markers
        .iter()
        .map(|m| m.id.to_string())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(
        !ids[1].ends_with(&format!("_{}", next_id.next_number() - 1)),
        "{ids:?}"
    );
}

#[test]
fn several_steps_are_one_save_and_too_many_change_nothing() {
    let f = Fixture::new();
    f.apply(json!([marker("a")]), false, None);
    f.apply(json!([marker("b")]), false, None);
    let before = fs::read(f.dir.join("edit.json")).unwrap();

    let (code, reply) = f.step(true, 3, None);
    assert_eq!(code, 4);
    assert!(message(&reply).contains("is 2, not 3"), "{reply}");
    let (code, stale) = f.step(true, 1, Some(1));
    assert_eq!(code, 4);
    assert!(message(&stale).starts_with("base_rev"), "{stale}");
    assert_eq!(fs::read(f.dir.join("edit.json")).unwrap(), before);

    let (code, both) = f.step(true, 2, None);
    assert_eq!((code, &both["undo_left"]), (0, &json!(0)), "{both}");
    assert_eq!(both["undone"].as_array().unwrap().len(), 2);
    assert_eq!(f.step(false, 2, None).0, 0);
    assert_eq!(f.markers(), ["a", "b"]);
}

#[test]
fn a_save_by_someone_else_is_never_undone() {
    let f = Fixture::new();
    assert!(message(&f.undo().1).ends_with("nothing to undo"));
    f.apply(json!([marker("a")]), false, None);
    let mut project = es_project::open(&f.dir).unwrap();
    project.file.lock(es_project::HeldBy::Window).unwrap();
    let batch = json!({"ops": [marker("theirs")]}).to_string();
    let batch = Batch::from_json(&batch).unwrap();
    project.editor.apply(&batch).unwrap();
    project.file.save(project.editor.document()).unwrap();
    drop(project);

    let (code, reply) = f.undo();
    assert_eq!(code, 4);
    assert!(message(&reply).contains("changed since"), "{reply}");
    assert_eq!(f.markers(), ["a", "theirs"]);
    assert_eq!(f.history().1["undo"], json!([]));
    f.apply(json!([marker("b")]), false, None);
    assert_eq!(f.step(true, 2, None).0, 4, "the dropped step stays dropped");
}

#[test]
fn a_history_that_cannot_be_written_keeps_the_edit_and_warns() {
    let f = Fixture::new();
    fs::create_dir(f.steps_file()).unwrap();
    let (code, reply) = f.apply(json!([marker("a")]), false, None);
    assert_eq!(code, 0, "{reply}");
    let warning = reply["warnings"][0].as_str().unwrap();
    assert!(warning.contains("undo history is not"), "{warning}");
    assert_eq!(f.markers(), ["a"]);
}

#[test]
fn a_damaged_or_linked_history_is_replaced_and_a_newer_one_is_left() {
    let f = Fixture::new();
    f.apply(json!([marker("a")]), false, None);
    let good = fs::read_to_string(f.steps_file()).unwrap();

    let mut bad: Value = serde_json::from_str(&good).unwrap();
    bad["undo"][0]["document"]["style"]["padding"] = json!(9);
    for damaged in ["{".to_owned(), bad.to_string()] {
        fs::write(f.steps_file(), damaged).unwrap();
        assert!(message(&f.undo().1).ends_with("nothing to undo"));
    }
    assert_eq!(f.apply(json!([marker("b")]), false, None).0, 0);
    assert_eq!(f.history().1["undo"].as_array().unwrap().len(), 1);

    let outside = f.file("outside.json", &fs::read_to_string(f.steps_file()).unwrap());
    let kept = fs::read_to_string(&outside).unwrap();
    fs::remove_file(f.steps_file()).unwrap();
    std::os::unix::fs::symlink(&outside, f.steps_file()).unwrap();
    assert!(message(&f.undo().1).ends_with("nothing to undo"));
    f.apply(json!([marker("c")]), false, None);
    assert!(!f.steps_file().is_symlink());
    assert_eq!(fs::read_to_string(&outside).unwrap(), kept);

    let mut newer: Value = serde_json::from_str(&good).unwrap();
    newer["version"] = json!(999);
    fs::write(f.steps_file(), newer.to_string()).unwrap();
    for (code, reply) in [f.undo(), f.step(false, 1, None), f.history()] {
        assert_eq!((code, &reply["error"]["code"]), (6, &json!("unsupported")));
    }
    let (code, reply) = f.apply(json!([marker("d")]), false, None);
    assert_eq!(code, 0, "{reply}");
    assert!(reply["warnings"][0].as_str().unwrap().contains("newer"));
    assert_eq!(
        fs::read_to_string(f.steps_file()).unwrap(),
        newer.to_string()
    );
}

#[test]
fn the_history_keeps_the_newest_steps_within_its_limits() {
    let f = Fixture::new();
    for i in 0..52 {
        f.apply(json!([marker(&i.to_string())]), false, None);
    }
    let listed = f.history().1;
    assert_eq!(listed["undo"].as_array().unwrap().len(), 50);

    let big = "x".repeat(900_000);
    let mut history = es_project::history(&f.dir).unwrap().unwrap();
    history.undo.truncate(12);
    for step in &mut history.undo {
        step.document.markers = f.document().markers[..1].to_vec();
        step.document.markers[0].name.clone_from(&big);
    }
    history.undo[11].label = Some("newest".into());
    let LockAttempt::Taken(lock) = EditLock::take(&f.dir, HeldBy::Agent).unwrap() else {
        panic!("free");
    };
    lock.write_history(&mut history).unwrap();
    let size = fs::metadata(f.steps_file()).unwrap().len();
    assert!(size <= 8 << 20 && size > 7 << 20, "{size}");
    assert!(history.undo.len() < 12);
    let newest = history.undo.last().unwrap();
    assert_eq!(newest.label.as_deref(), Some("newest"));
}

#[test]
fn a_held_lock_or_a_dry_run_leaves_the_history_alone() {
    let f = Fixture::new();
    f.apply(json!([marker("a")]), true, None);
    assert!(!f.steps_file().exists());
    f.apply(json!([marker("a")]), false, None);
    let steps = fs::read(f.steps_file()).unwrap();
    f.apply(json!([marker("b")]), true, None);

    let lock = EditLock::take(&f.dir, HeldBy::Window).unwrap();
    assert!(matches!(lock, LockAttempt::Taken(_)));
    let (code, reply) = f.undo();
    assert_eq!(code, 1);
    assert!(message(&reply).contains("held by the window"), "{reply}");
    assert_eq!(f.history().0, 0, "listing needs no lock");
    assert_eq!(fs::read(f.steps_file()).unwrap(), steps);
    assert_eq!(f.markers(), ["a"]);
}

#[test]
fn a_step_may_not_bring_a_path_out_of_the_folder() {
    let f = Fixture::new();
    f.file("outside.png", "x");
    f.apply(json!([marker("a")]), false, None);
    let file = SoundFile {
        id: "file_1".parse().unwrap(),
        path: "../outside.png".into(),
        duration: es_model::studio::Ticks::from_millis(1000),
    };
    f.forge(|doc| doc.audio.files = vec![file]);
    let (code, reply) = f.undo();
    assert_eq!(code, 4, "{reply}");
    let expected = "cannot undo: audio.files.path:";
    assert!(message(&reply).starts_with(expected), "{reply}");
    f.forge(|doc| doc.audio.files.clear());
    let id = "image_1".parse().unwrap();
    let at = es_model::studio::Ticks::ZERO;
    let image = ImagePiece::new(id, "../outside.png".into(), (2, 2), at, 1.0);
    f.forge(|doc| doc.images = vec![image]);
    let (code, reply) = f.undo();
    assert_eq!(code, 4, "{reply}");
    let expected = "cannot undo: images.path:";
    assert!(message(&reply).starts_with(expected), "{reply}");
    f.forge(|doc| doc.images.clear());
    for bad in ["../outside.png", "none.png"] {
        f.forge(|doc| {
            doc.style.background = es_model::BackgroundStyle::Wallpaper { path: bad.into() }
        });
        let (code, reply) = f.undo();
        assert_eq!(code, 4, "{reply}");
        let expected = "cannot undo: style.background.path:";
        assert!(message(&reply).starts_with(expected), "{reply}");
        assert_eq!(f.markers(), ["a"]);
    }

    fs::write(f.dir.join("in.png"), "x").unwrap();
    let sound = json!({"op": "sound_add", "path": "in.png", "duration": 1, "at": 0});
    assert_eq!(f.apply(json!([sound]), false, None).0, 0);
    f.apply(json!([marker("b")]), false, None);
    fs::remove_file(f.dir.join("in.png")).unwrap();
    let (code, reply) = f.undo();
    assert_eq!(code, 0, "the replaced document held it: {reply}");
}

#[test]
fn an_agent_edits_and_undoes_a_project_whose_music_was_a_setting() {
    let f = Fixture::new();
    f.apply(json!([marker("a")]), false, None);
    f.apply(json!([marker("b")]), false, None);
    fs::copy(f.dir.join("screen.mkv"), f.dir.join("song.mkv")).unwrap();
    let LockAttempt::Taken(lock) = EditLock::take(&f.dir, HeldBy::Agent).unwrap() else {
        panic!("free");
    };
    let mut history = es_project::history(&f.dir).unwrap().unwrap();
    let music = Some(Music::new("song.mkv".into()));
    history.current.audio.music.clone_from(&music);
    history.undo[1].document.audio.music = music;
    lock.write(&history.current).unwrap();
    lock.write_history(&mut history).unwrap();
    drop(lock);

    let outline = f.describe(Detail::Summary);
    assert!(
        outline.contains("song.mkv\" 0-2 30% repeats quieter"),
        "{outline}"
    );
    assert!(!outline.contains("| music"), "{outline}");
    assert_eq!(f.history().1["undo"].as_array().unwrap().len(), 2);
    let id = f.document().audio.pieces[0].id;
    let rev = f.open().1["rev"].as_u64();
    let quieter = json!({"op": "sound_set", "id": id, "volume": 0.1});
    let (code, reply) = f.apply(json!([quieter]), false, rev);
    assert_eq!(code, 0, "{reply}");
    let volumes = |f: &Fixture| {
        let audio = f.document().audio;
        assert_eq!(audio.music, None);
        audio
            .pieces
            .iter()
            .map(|p| (p.id, p.volume))
            .collect::<Vec<_>>()
    };
    for left in [vec![(id, 0.1)], vec![(id, 0.3)], vec![(id, 0.3)], vec![]] {
        assert_eq!(volumes(&f), left);
        f.undo();
    }
}
