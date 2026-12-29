#![allow(clippy::unwrap_used)]
use es_model::studio::{EditDocument, Source, SourceKind};
use es_model::{RecordingCapture, RecordingProject};
use es_store::edit::{EditLock, HeldBy, LockAttempt};
use es_store::recording::{self, IMPORT};
use es_store::{Paths, imports, media};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

struct Library {
    dir: TempDir,
    paths: Paths,
    original: PathBuf,
}

fn library() -> Library {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::rooted(dir.path());
    fs::create_dir_all(paths.recordings_dir()).unwrap();
    let original = dir.path().join("holiday.mp4");
    fs::write(&original, b"the only copy").unwrap();
    Library {
        dir,
        paths,
        original,
    }
}

fn lock(dir: &Path) -> EditLock {
    match EditLock::take(dir, HeldBy::Window).unwrap() {
        LockAttempt::Taken(lock) => lock,
        held => panic!("{held:?}"),
    }
}

fn document(original: &Path, kind: SourceKind) -> EditDocument {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/formats/edit/v1.json");
    let text = fs::read_to_string(fixture).unwrap();
    let fixture: serde_json::Value = serde_json::from_str(&text).unwrap();
    let source: Source = serde_json::from_value(fixture["sources"][0].clone()).unwrap();
    EditDocument {
        sources: vec![Source {
            kind,
            path: original.to_path_buf(),
            ..source
        }],
        ..EditDocument::default()
    }
}

impl Library {
    fn stopped(&self, name: &str) -> PathBuf {
        let dir = self.folder(name);
        let edit = document(&self.original, SourceKind::Imported);
        lock(&dir).write(&edit).unwrap();
        recording::write(&dir, &RecordingProject::default()).unwrap();
        dir
    }

    fn folder(&self, name: &str) -> PathBuf {
        let dir = self.paths.recordings_dir().join(name);
        let dir = dir.with_extension("easyshotrec");
        fs::create_dir(&dir).unwrap();
        dir
    }

    fn finished(&self, name: &str) -> PathBuf {
        let dir = self.stopped(name);
        let capture = RecordingCapture {
            video_file: String::new(),
            recorder: IMPORT.into(),
            duration_secs: 12.5,
            ..RecordingCapture::default()
        };
        recording::write(&dir, &capture).unwrap();
        dir
    }

    fn sweep(&self) -> Vec<PathBuf> {
        let mut removed = imports::sweep(&self.paths.recordings_dir());
        removed.sort();
        assert_eq!(fs::read(&self.original).unwrap(), b"the only copy");
        removed
    }
}

fn names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap();
    let mut names: Vec<_> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn recovering_removes_an_import_stopped_at_any_point() {
    let library = library();
    let whole = library.stopped("whole");
    let locked = library.folder("locked");
    drop(lock(&locked));
    let copying = library.folder("copying");
    drop(lock(&copying));
    fs::create_dir(copying.join("sources")).unwrap();
    fs::write(copying.join("sources/.easyshot-tmp-a1"), b"half").unwrap();
    let writing = library.stopped("writing");
    fs::write(writing.join(".easyshot-tmp-b2"), b"{").unwrap();
    assert_eq!(library.sweep(), [copying, locked, whole, writing]);
    assert_eq!(names(&library.paths.recordings_dir()), [""; 0]);
}

#[test]
fn recovering_keeps_every_file_of_an_import_it_is_not_sure_of() {
    let library = library();
    let foreign = library.stopped("foreign");
    fs::write(foreign.join("notes.txt"), b"mine").unwrap();
    let copied = library.stopped("copied");
    fs::create_dir(copied.join("sources")).unwrap();
    fs::write(copied.join("sources/.easyshot-tmp-a1"), b"half").unwrap();
    fs::write(copied.join("sources/holiday.mp4"), b"whole").unwrap();
    let nested = library.stopped("nested");
    fs::create_dir(nested.join("mine")).unwrap();
    let linked = library.stopped("linked");
    symlink(&library.original, linked.join(".easyshot-tmp-link")).unwrap();
    let away = library.stopped("away");
    let elsewhere = library.dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join(".easyshot-tmp-theirs"), b"theirs").unwrap();
    symlink(&elsewhere, away.join("sources")).unwrap();
    let edited = library.stopped("edited");
    let document = EditDocument {
        rev: 1,
        ..document(&library.original, SourceKind::Imported)
    };
    lock(&edited).write(&document).unwrap();
    let damaged = library.stopped("damaged");
    fs::write(damaged.join("edit.json"), b"not json").unwrap();

    let kept = [foreign, copied, nested, linked, away, edited, damaged];
    let before: Vec<_> = kept.iter().map(|dir| names(dir)).collect();
    assert!(library.sweep().is_empty());
    let after: Vec<_> = kept.iter().map(|dir| names(dir)).collect();
    assert_eq!(after, before);
    assert_eq!(names(&elsewhere), [".easyshot-tmp-theirs"]);
}

#[test]
fn recovering_leaves_recordings_finished_projects_and_a_running_import() {
    let library = library();
    library.finished("finished");
    let recording = library.folder("recording");
    recording::write(&recording, &RecordingProject::default()).unwrap();
    library.folder("starting");
    let of_a_recording = library.folder("lost-capture");
    let edit = document(Path::new("screen.mkv"), SourceKind::Recorded);
    lock(&of_a_recording).write(&edit).unwrap();
    let running = library.stopped("running");
    let importing = lock(&running);
    let outside = library.dir.path().join("outside.easyshotrec");
    fs::rename(library.stopped("outside"), &outside).unwrap();
    symlink(
        &outside,
        library.paths.recordings_dir().join("l.easyshotrec"),
    )
    .unwrap();

    assert!(library.sweep().is_empty());
    assert_eq!(names(&library.paths.recordings_dir()).len(), 6);
    assert_eq!(names(&outside).len(), 3);
    drop(importing);
    assert_eq!(library.sweep(), [running]);
}

#[test]
fn the_list_of_imports_has_the_folder_and_not_the_linked_video() {
    let library = library();
    let project = library.finished("holiday");
    library.stopped("stopped");
    let recording = library.folder("recording");
    recording::write(&recording, &RecordingCapture::default()).unwrap();
    fs::write(recording.join("screen.mkv"), b"v").unwrap();

    let listed = media::imports(&library.paths);
    let [item] = &listed[..] else {
        panic!("{} items", listed.len());
    };
    assert_eq!(item.name, "holiday");
    assert_eq!(item.file, project);
    assert_eq!(item.project.as_ref(), Some(&project));
    assert_eq!(item.duration_secs, Some(12.5));
    assert_eq!(media::pictured(&project), Some(library.original.clone()));
    let videos = media::videos(&library.paths);
    assert_eq!(videos.len(), 1, "only the recording");

    fs::remove_file(&library.original).unwrap();
    assert_eq!(media::imports(&library.paths), listed);
}
