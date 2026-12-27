use crate::recording::{Recording, movie};
use es_model::studio::{EditDocument, ItemId, SourceId, Ticks};
use es_project::{
    At, Cancel, Error, HeldBy, Keep, Options, ProjectFile, Worker, append, hear, open, transcribe,
    transcript,
};
use es_whisper::client::Error as WorkerError;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::Command;

const STEP: &str = "EASYSHOT_TEST_TRANSCRIBE_STEP";
const FIRST: &str = "src_1";

pub struct Project {
    pub recording: Recording,
    pub model: PathBuf,
}

fn done(words: &[(&str, i64, i64)]) -> String {
    let words: Vec<String> = words
        .iter()
        .map(|(text, start, end)| {
            let (start, end) = (start * 90, end * 90);
            format!(r#"{{"text":"{text}","start":{start},"end":{end},"confidence":0.5}}"#)
        })
        .collect();
    let words = words.join(",");
    format!(
        r#"echo '{{"reply":"done","transcript":{{"language":"en","segments":[{{"text":"","words":[]}},{{"text":"","words":[{words}]}}]}}}}'"#
    )
}

pub fn fake(script: &str) -> Worker {
    Worker {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
    }
}

impl Project {
    pub fn unsaved(sounds: usize) -> Project {
        let capture = ["capture/v1.json", "capture/v1.json", "capture/v2.json"][sounds];
        let recording = Recording::new(capture, sounds);
        let model = recording.root.join("ggml-test.bin");
        fs::write(&model, "").unwrap();
        Project { recording, model }
    }

    fn with_two_sources() -> Project {
        let project = Project::unsaved(1);
        let other = project.recording.root.join("other.mkv");
        movie(&other, "1", 1);
        let mut opened = open(project.dir()).unwrap();
        opened.file.lock(HeldBy::Window).unwrap();
        let go = &mut |_, _| ControlFlow::Continue(());
        append(&mut opened, &other, Keep::Link, At::End, go).unwrap();
        opened.file.save(opened.editor.document()).unwrap();
        project
    }

    pub fn dir(&self) -> &Path {
        &self.recording.dir
    }

    pub fn options(&self, script: &str) -> Options {
        Options {
            model: self.model.clone(),
            language: Some("en".into()),
            worker: fake(script),
        }
    }

    fn run(&self, source: SourceId, script: &str) -> es_project::Result<()> {
        self.watch(source, script, &Cancel::default(), &mut |_| {})
    }

    fn watch(
        &self,
        source: SourceId,
        script: &str,
        cancel: &Cancel,
        on_progress: &mut dyn FnMut(u8),
    ) -> es_project::Result<()> {
        let options = self.options(script);
        let result = transcribe(
            self.dir(),
            HeldBy::Agent,
            source,
            &options,
            cancel,
            on_progress,
        );
        let cache = fs::read_dir(self.dir().join("cache"));
        assert_eq!(cache.map_or(0, Iterator::count), 0, "a temp folder is left");
        result
    }

    fn change(&self, change: impl FnOnce(&mut EditDocument)) {
        let mut opened = open(self.dir()).unwrap();
        opened.file.lock(HeldBy::Window).unwrap();
        let mut document = opened.editor.document().clone();
        change(&mut document);
        document.rev += 1;
        opened.file.save(&document).unwrap();
    }

    fn words(&self, source: SourceId) -> Vec<(u64, String)> {
        let transcript = transcript(self.dir()).unwrap().unwrap();
        let segments = transcript.source(source).unwrap().segments.iter();
        let words = segments.flat_map(|s| &s.words);
        words.map(|w| (w.id.number(), w.text.clone())).collect()
    }
}

fn first() -> SourceId {
    FIRST.parse().unwrap()
}

fn second(project: &Project) -> SourceId {
    open(project.dir()).unwrap().editor.document().sources[1].id
}

fn numbered(words: &[(u64, &str)]) -> Vec<(u64, String)> {
    words.iter().map(|(n, w)| (*n, (*w).to_owned())).collect()
}

#[test]
fn a_recording_nobody_edited_gets_a_transcript_and_no_edits() {
    let project = Project::unsaved(1);
    let script = format!(
        r#"read -r request; case "$request" in *'"language":"en"'*) ;; *) exit 9;; esac
        for p in 0 50 40 100; do echo "{{\"reply\":\"progress\",\"percent\":$p}}"; done; {}"#,
        done(&[("Hello", 100, 400), ("there.", 1900, 2600)])
    );
    let mut seen = Vec::new();
    let cancel = Cancel::default();
    project
        .watch(first(), &script, &cancel, &mut |p| seen.push(p))
        .unwrap();
    assert_eq!((seen.first(), seen.last()), (Some(&0), Some(&100)));
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
    assert!(seen.contains(&55) && seen.contains(&99), "{seen:?}");

    let transcript = transcript(project.dir()).unwrap().unwrap();
    let source = &transcript.sources[0];
    let duration = source.duration;
    assert_eq!((source.source, source.language.as_str()), (first(), "en"));
    assert_eq!(source.model, "ggml-test");
    assert_eq!(source.segments.len(), 1);
    let last = &source.segments[0].words[1];
    assert_eq!((last.start, last.end), (Ticks::from_millis(1900), duration));
    assert!(!project.recording.has("edit.json"));
}

#[test]
fn a_source_done_again_leaves_the_other_and_its_corrections_and_ids_go_on() {
    let project = Project::with_two_sources();
    let other = second(&project);
    let two = done(&[("one", 0, 100), ("two", 100, 200)]);
    project.run(first(), &two).unwrap();
    project.run(other, &two).unwrap();

    let mut corrected = transcript(project.dir()).unwrap().unwrap();
    corrected.sources[1].segments[0].words[0].correct("won".into());
    let es_store::edit::LockAttempt::Taken(lock) =
        es_store::edit::EditLock::take(project.dir(), HeldBy::Window).unwrap()
    else {
        panic!("the lock is still held");
    };
    lock.write_transcript(&corrected).unwrap();
    drop(lock);

    project.run(first(), &done(&[("three", 0, 100)])).unwrap();
    assert_eq!(project.words(first()), numbered(&[(5, "three")]));
    assert_eq!(project.words(other), numbered(&[(3, "won"), (4, "two")]));
    let now = transcript(project.dir()).unwrap().unwrap();
    assert_eq!(now.source(other), corrected.source(other));
    project.run(first(), &two).unwrap();
    assert_eq!(project.words(first()), numbered(&[(6, "one"), (7, "two")]));
}

#[test]
fn the_words_of_the_document_reach_the_worker() {
    let project = Project::unsaved(1);
    project.change(|doc| doc.captions.word_list = vec!["Hyprland".into()]);
    let script = format!(
        r#"read -r request; case "$request" in *'"words":["Hyprland"]'*) ;; *) exit 9;; esac; {}"#,
        done(&[])
    );
    project.run(first(), &script).unwrap();
    assert!(project.words(first()).is_empty());
}

#[test]
fn a_cancel_in_either_step_keeps_the_old_transcript() {
    let project = Project::unsaved(1);
    project.run(first(), &done(&[("old", 0, 100)])).unwrap();
    let old = project.recording.text("transcript.json");
    let stays = r#"echo '{"reply":"progress","percent":50}'; sleep 600"#;
    for at in [0, 55] {
        let cancel = Cancel::default();
        let mut seen = Vec::new();
        let result = project.watch(first(), stays, &cancel, &mut |p| {
            seen.push(p);
            if p == at {
                cancel.cancel();
            }
        });
        assert!(matches!(result, Err(Error::Cancelled)), "{at}: {result:?}");
        assert_eq!(seen.last(), Some(&at));
        assert_eq!(project.recording.text("transcript.json"), old);
    }
}

#[test]
fn a_cancel_from_another_thread_ends_a_worker_that_says_nothing() {
    let project = Project::unsaved(1);
    let started = project.recording.root.join("started");
    let script = format!("touch {}; exec sleep 600", started.display());
    let cancel = Cancel::default();
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !started.exists() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            cancel.cancel();
        });
        project.watch(first(), &script, &cancel, &mut |_| {})
    });
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(!project.recording.has("transcript.json"));
}

#[test]
fn a_worker_that_fails_keeps_the_old_transcript() {
    let project = Project::unsaved(1);
    project.run(first(), &done(&[("old", 0, 100)])).unwrap();
    let old = project.recording.text("transcript.json");
    type Expected = fn(&WorkerError) -> bool;
    let ends: [(&str, Expected); 4] = [
        ("kill -KILL $$", |e| matches!(e, WorkerError::OutOfMemory)),
        ("kill -SEGV $$", |e| {
            matches!(e, WorkerError::Crashed { .. })
        }),
        ("echo hello", |e| matches!(e, WorkerError::Nonsense(_))),
        (
            r#"echo '{"reply":"failed","error":{"kind":"processor"}}'"#,
            |e| matches!(e, WorkerError::Engine(_)),
        ),
    ];
    for (script, expected) in ends {
        let result = project.run(first(), script);
        assert!(
            matches!(&result, Err(Error::Transcription(e)) if expected(e)),
            "{script}: {result:?}"
        );
        assert_eq!(project.recording.text("transcript.json"), old);
    }
    let overlapping = done(&[("one", 0, 200), ("two", 100, 300)]);
    assert!(project.run(first(), &overlapping).is_err());
    assert_eq!(project.recording.text("transcript.json"), old);
}

#[test]
fn a_source_that_changed_meanwhile_gets_no_transcript() {
    let words = format!(
        r#"echo '{{"reply":"progress","percent":50}}'; sleep 0.2; {}"#,
        done(&[("late", 0, 100)])
    );
    type Change = fn(&Project);
    let changes: [(&str, Change); 5] = [
        ("removed file", |p| {
            fs::remove_file(p.dir().join("screen.mkv")).unwrap();
        }),
        ("another file", |p| {
            let new = p.recording.root.join("new.mkv");
            fs::copy(p.dir().join("screen.mkv"), &new).unwrap();
            fs::rename(new, p.dir().join("screen.mkv")).unwrap();
        }),
        ("relinked", |p| {
            p.change(|doc| doc.sources[0].path = p.recording.root.join("other.mkv"));
        }),
        ("taken out", |p| {
            p.change(|doc| {
                let gone = doc.sources.remove(0).id;
                doc.clips.retain(|c| c.span.source != gone);
                doc.audio.tracks.retain(|t| t.source != gone);
            });
        }),
        ("edits gone", |p| {
            fs::remove_file(p.dir().join("edit.json")).unwrap();
        }),
    ];
    for (name, change) in changes {
        let project = Project::with_two_sources();
        let result = project.watch(first(), &words, &Cancel::default(), &mut |p| {
            if p == 55 {
                change(&project);
            }
        });
        assert!(
            matches!(result, Err(Error::SourceChanged(id)) if id == first()),
            "{name}: {result:?}"
        );
        assert!(!project.recording.has("transcript.json"), "{name}");
    }
}

#[test]
fn other_edits_made_meanwhile_are_no_reason_to_refuse() {
    let project = Project::unsaved(1);
    let words = format!(
        r#"echo '{{"reply":"progress","percent":50}}'; {}"#,
        done(&[("fine", 0, 100)])
    );
    project
        .watch(first(), &words, &Cancel::default(), &mut |p| {
            if p == 55 {
                project.change(|doc| doc.audio.mono = true);
            }
        })
        .unwrap();
    assert_eq!(project.words(first()), numbered(&[(1, "fine")]));
}

#[test]
fn the_lock_is_asked_for_first_and_held_only_for_the_save() {
    let project = Project::unsaved(1);
    let ran = project.recording.root.join("ran");
    let script = format!("touch {}; {}", ran.display(), done(&[("a", 0, 100)]));
    let mut window = open(project.dir()).unwrap();
    window.file.lock(HeldBy::Window).unwrap();
    let refused = project.run(first(), &script);
    assert!(
        matches!(refused, Err(Error::Locked(Some(_)))),
        "{refused:?}"
    );
    assert!(!ran.exists());

    // An open project saves with its own lock what was heard without one.
    let heard = hear(
        project.dir(),
        first(),
        &project.options(&script),
        &Cancel::default(),
        &mut |_| {},
    )
    .unwrap();
    window.file.save_transcript(&heard).unwrap();
    window.file.unlock();
    let unlocked = window.file.save_transcript(&heard);
    assert!(matches!(unlocked, Err(Error::NotLocked)), "{unlocked:?}");

    let mut others: Vec<ProjectFile> = Vec::new();
    project
        .watch(first(), &script, &Cancel::default(), &mut |p| {
            if p < 100 {
                let mut other = open(project.dir()).unwrap().file;
                other.lock(HeldBy::Window).unwrap();
                others.push(other);
                others.clear();
            }
        })
        .unwrap();
}

#[test]
fn what_cannot_work_is_said_before_any_work() {
    let project = Project::unsaved(1);
    let ran = project.recording.root.join("ran");
    let script = format!("touch {}", ran.display());

    let mut options = project.options(&script);
    options.model = project.recording.root.join("ggml-none.bin");
    let cancel = Cancel::default();
    let none = hear(project.dir(), first(), &options, &cancel, &mut |_| {});
    assert!(matches!(none, Err(Error::ModelMissing(model)) if model == options.model));

    let unknown = project.run("src_9".parse().unwrap(), &script);
    assert!(matches!(unknown, Err(Error::NoSuchSource(_))));

    let silent = Project::unsaved(0).run(first(), &script);
    assert!(matches!(silent, Err(Error::NoSound(_))), "{silent:?}");

    let newer = crate::recording::fixture("transcript/newer.json");
    for text in [newer.as_str(), "{"] {
        project.recording.put("transcript.json", text);
        let result = project.run(first(), &script);
        if text == newer {
            assert!(matches!(result, Err(Error::Newer { version: 99, .. })));
        } else {
            assert!(matches!(result, Err(Error::Damaged { .. })), "{result:?}");
        }
        assert_eq!(project.recording.text("transcript.json"), text);
    }
    assert!(!ran.exists());
}

#[test]
fn one_project_has_one_transcription_at_a_time() {
    let project = Project::unsaved(1);
    let words = done(&[("a", 0, 100)]);
    let options = project.options(&words);
    let mut tried = false;
    project
        .watch(first(), &words, &Cancel::default(), &mut |p| {
            if p == 0 {
                let cancel = Cancel::default();
                let second = hear(project.dir(), first(), &options, &cancel, &mut |_| {});
                assert!(matches!(second, Err(Error::AlreadyTranscribing)));
                tried = true;
            }
        })
        .unwrap();
    assert!(tried);
}

fn again(step: &str, program: &Path, before: &mut Command) -> bool {
    let test = format!("transcribe::{step}");
    let status = before
        .arg(program)
        .args(["--exact", &test, "--nocapture"])
        .env(STEP, step)
        .status();
    status.unwrap().success()
}

fn in_step(step: &str) -> bool {
    std::env::var(STEP).is_ok_and(|now| now == step)
}

#[test]
fn a_machine_without_ffmpeg_says_so() {
    if !in_step("a_machine_without_ffmpeg_says_so") {
        let project = Project::unsaved(1);
        project.change(|_| {});
        let mut env = Command::new("/usr/bin/env");
        env.args(["PATH=/nonexistent"])
            .env("EASYSHOT_TEST_DIR", project.dir());
        let this = std::env::current_exe().unwrap();
        assert!(again("a_machine_without_ffmpeg_says_so", &this, &mut env));
        return;
    }
    let dir = PathBuf::from(std::env::var_os("EASYSHOT_TEST_DIR").unwrap());
    let options = Options {
        model: dir.join("edit.json"),
        language: None,
        worker: fake("exit 0"),
    };
    let result = hear(&dir, first(), &options, &Cancel::default(), &mut |_| {});
    assert!(matches!(result, Err(Error::ToolMissing(_))), "{result:?}");
    assert_eq!(fs::read_dir(dir.join("cache")).unwrap().count(), 0);
}

#[test]
fn an_app_replaced_while_it_runs_says_so() {
    if !in_step("an_app_replaced_while_it_runs_says_so") {
        assert!(Worker::this_app().is_ok());
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("app");
        fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let mut env = Command::new("/usr/bin/env");
        assert!(again(
            "an_app_replaced_while_it_runs_says_so",
            &copy,
            &mut env
        ));
        return;
    }
    let this = std::env::current_exe().unwrap();
    let new = this.with_extension("new");
    fs::write(&new, "another version").unwrap();
    fs::rename(&new, &this).unwrap();
    assert!(matches!(Worker::this_app(), Err(Error::AppReplaced)));
}

#[test]
fn a_disk_that_fills_up_in_either_step_keeps_the_old_transcript() {
    let name = "a_disk_that_fills_up_in_either_step_keeps_the_old_transcript";
    if !in_step(name) {
        let disk = tempfile::tempdir().unwrap();
        let mount = r#"mount -t tmpfs -o size=4m tmpfs "$DISK" && exec "$@""#;
        let mut own = Command::new("unshare");
        own.args(["-rm", "sh", "-c", mount, "sh"])
            .env("DISK", disk.path());
        let mounts = Command::new("unshare")
            .args(["-rm", "sh", "-c", mount, "sh", "true"])
            .env("DISK", disk.path())
            .status();
        if !mounts.is_ok_and(|s| s.success()) {
            eprintln!("skipped {name}: no small disk can be mounted here");
            return;
        }
        own.env("TMPDIR", disk.path());
        let this = std::env::current_exe().unwrap();
        assert!(again(name, &this, &mut own));
        return;
    }
    let project = Project::unsaved(1);
    project.run(first(), &done(&[("old", 0, 100)])).unwrap();
    let old = project.recording.text("transcript.json");
    let filler = project.recording.root.join("filler");
    let fill = || fs::write(&filler, vec![1; 8 << 20]).unwrap_err();
    let words = done(&[("new", 0, 100)]);

    let result = project.watch(first(), &words, &Cancel::default(), &mut |p| {
        if p == 0 {
            fill();
        }
    });
    let full = matches!(result, Err(Error::Store(es_store::Error::NoSpace { .. })));
    assert!(full, "{result:?}");
    assert_eq!(project.recording.text("transcript.json"), old);

    let refused = project.run(first(), &words);
    assert!(refused.is_err(), "{refused:?}");
    fs::remove_file(&filler).unwrap();

    let (options, cancel) = (project.options(&words), Cancel::default());
    let heard = hear(project.dir(), first(), &options, &cancel, &mut |_| {}).unwrap();
    let mut file = open(project.dir()).unwrap().file;
    file.lock(HeldBy::Window).unwrap();
    fill();
    let result = file.save_transcript(&heard);
    assert!(matches!(result, Err(Error::Store(_))), "{result:?}");
    assert_eq!(project.recording.text("transcript.json"), old);
    let names = fs::read_dir(project.dir()).unwrap();
    let names: Vec<_> = names.map(|e| e.unwrap().file_name()).collect();
    assert!(!names.iter().any(|n| n.to_string_lossy().contains("tmp")));
    fs::remove_file(&filler).unwrap();
    file.save_transcript(&heard).unwrap();
}
