#![allow(clippy::unwrap_used, clippy::print_stdout)]
use es_model::studio::{EditDocument, EditHistory, HistoryStep, ImagePiece, Ticks};
use es_store::Error;
use es_store::edit::{self, EDIT, EditLock, HeldBy, Holder, LOCK, LockAttempt};
use es_store::edit_history::{self, EDIT_HISTORY};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use time::{Duration, OffsetDateTime};

const V1: &str = include_str!("../../../../tests/fixtures/formats/edit/v1.json");
const NEWER: &str = include_str!("../../../../tests/fixtures/formats/edit/newer.json");
const LOCK_DIR: &str = "EASYSHOT_TEST_EDIT_LOCK_DIR";

fn take(dir: &Path, by: HeldBy) -> EditLock {
    match EditLock::take(dir, by).unwrap() {
        LockAttempt::Taken(lock) => lock,
        LockAttempt::Held(holder) => panic!("held by {holder:?}"),
    }
}

fn held(dir: &Path) -> Option<Holder> {
    match EditLock::take(dir, HeldBy::Window).unwrap() {
        LockAttempt::Taken(_) => panic!("two holders at once"),
        LockAttempt::Held(holder) => holder,
    }
}

fn fixture() -> EditDocument {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(EDIT), V1).unwrap();
    edit::read(dir.path()).unwrap().unwrap().document
}

#[test]
fn a_document_is_written_whole_in_its_envelope_and_reads_back_the_same() {
    let dir = tempfile::tempdir().unwrap();
    assert!(edit::read(dir.path()).unwrap().is_none());
    let document = fixture();
    let lock = take(dir.path(), HeldBy::Window);
    lock.write(&document).unwrap();
    assert_eq!(edit::read(dir.path()).unwrap().unwrap().document, document);
    let raw: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join(EDIT)).unwrap()).unwrap();
    assert_eq!(
        (raw["format"].as_str(), raw["version"].as_u64()),
        (Some("easyshot.edit"), Some(3))
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

/// An easyshot that knows no images opens version 3 and leaves a newer file alone.
#[test]
fn only_an_edit_or_a_history_with_images_is_written_as_version_4() {
    let dir = tempfile::tempdir().unwrap();
    let lock = take(dir.path(), HeldBy::Window);
    let version = |file: &str| {
        let text = fs::read(dir.path().join(file)).unwrap();
        let raw: serde_json::Value = serde_json::from_slice(&text).unwrap();
        (raw["version"].as_u64(), raw.get("images").is_some())
    };
    let plain = fixture();
    let mut with_image = plain.clone();
    let id = with_image.next_id.mint();
    let image = ImagePiece::new(id, "logo.png".into(), (8, 6), Ticks::ZERO, 1.5);
    with_image.images.push(image);
    for (document, expected) in [
        (&plain, (Some(3), false)),
        (&with_image, (Some(4), true)),
        (&plain, (Some(3), false)),
    ] {
        lock.write(document).unwrap();
        assert_eq!(version(EDIT), expected);
        let read = edit::read(dir.path()).unwrap().unwrap();
        assert_eq!((&read.document, read.newer), (document, None));
    }

    let step = HistoryStep {
        document: with_image,
        label: None,
        client_id: None,
        time: OffsetDateTime::UNIX_EPOCH,
    };
    let mut history = EditHistory {
        current: plain,
        undo: vec![step],
        redo: Vec::new(),
    };
    lock.write_history(&mut history).unwrap();
    assert_eq!(version(EDIT_HISTORY).0, Some(4));
    let read = edit_history::read(dir.path()).unwrap().unwrap();
    assert_eq!((&read.history, read.newer), (&history, None));
    history.undo.clear();
    lock.write_history(&mut history).unwrap();
    assert_eq!(version(EDIT_HISTORY).0, Some(3));
}

#[test]
fn a_newer_or_damaged_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(EDIT);
    let lock = take(dir.path(), HeldBy::Window);
    let other = V1.replace("easyshot.edit", "easyshot.capture");
    for text in [NEWER, &V1[..V1.len() / 2], "", &other] {
        fs::write(&path, text).unwrap();
        let read = edit::read(dir.path());
        if text == NEWER {
            assert_eq!(read.unwrap().unwrap().newer, Some(99));
        } else {
            assert!(read.is_err());
        }
        assert!(lock.write(&fixture()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn a_number_json_cannot_hold_does_not_replace_a_good_file() {
    let dir = tempfile::tempdir().unwrap();
    let lock = take(dir.path(), HeldBy::Window);
    let mut document = fixture();
    lock.write(&document).unwrap();
    let before = fs::read(dir.path().join(EDIT)).unwrap();
    document.annotations[0].shape.x = f64::NAN;
    assert_eq!(document.check(), Ok(()));
    assert!(lock.write(&document).is_err());
    assert_eq!(fs::read(dir.path().join(EDIT)).unwrap(), before);
}

#[test]
fn a_removed_folder_is_not_made_again() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("gone.easyshotrec");
    assert!(EditLock::take(&dir, HeldBy::Window).is_err());
    fs::create_dir(&dir).unwrap();
    let lock = take(&dir, HeldBy::Window);
    fs::remove_dir_all(&dir).unwrap();
    assert!(lock.write(&fixture()).is_err());
    assert!(!dir.exists());
}

#[test]
fn a_holder_whose_lock_file_was_replaced_can_no_longer_write() {
    let dir = tempfile::tempdir().unwrap();
    let first = take(dir.path(), HeldBy::Window);
    fs::remove_file(dir.path().join(LOCK)).unwrap();
    let second = take(dir.path(), HeldBy::Agent);
    assert!(matches!(first.write(&fixture()), Err(Error::Io { .. })));
    second.write(&fixture()).unwrap();
}

#[test]
fn a_lock_file_that_links_elsewhere_leaves_that_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("notes.txt");
    fs::write(&other, "mine").unwrap();
    std::os::unix::fs::symlink(&other, dir.path().join(LOCK)).unwrap();
    assert!(EditLock::take(dir.path(), HeldBy::Window).is_err());
    assert_eq!(fs::read_to_string(&other).unwrap(), "mine");
}

#[test]
fn reading_needs_no_lock_and_letting_go_frees_it() {
    let dir = tempfile::tempdir().unwrap();
    let lock = take(dir.path(), HeldBy::Agent);
    lock.write(&fixture()).unwrap();
    assert!(edit::read(dir.path()).unwrap().is_some());
    assert_eq!(held(dir.path()).unwrap().by, HeldBy::Agent);
    drop(lock);
    take(dir.path(), HeldBy::Window);
}

#[test]
fn helper_process_that_holds_the_lock() {
    let Some(dir) = std::env::var_os(LOCK_DIR) else {
        return;
    };
    let _lock = take(Path::new(&dir), HeldBy::Agent);
    println!("\nlocked");
    let _ = std::io::stdin().read(&mut [0]);
}

#[test]
fn another_process_keeps_the_lock_until_it_is_killed() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "edit::helper_process_that_holds_the_lock"])
        .arg("--nocapture")
        .env(LOCK_DIR, dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(other.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.unwrap() == "locked"));

    let holder = held(dir.path()).unwrap();
    assert_eq!(holder.by, HeldBy::Agent);
    let age = OffsetDateTime::now_utc() - holder.since;
    assert!((Duration::ZERO..Duration::minutes(1)).contains(&age));

    other.kill().unwrap();
    other.wait().unwrap();
    take(dir.path(), HeldBy::Window);
}

#[test]
fn a_recording_has_edits_once_its_rev_is_above_zero() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!es_store::edit::has_edits(dir.path()));
    for (rev, expected) in [(0, false), (3, true)] {
        let text = format!(r#"{{"format":"easyshot.edit","version":1,"rev":{rev},"clips":[]}}"#);
        std::fs::write(dir.path().join("edit.json"), text).unwrap();
        assert_eq!(es_store::edit::has_edits(dir.path()), expected, "rev {rev}");
    }
}
