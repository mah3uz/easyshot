#![allow(clippy::unwrap_used, clippy::print_stdout)]
use es_model::studio::{Ticks, Transcript};
use es_store::Error;
use es_store::edit::{EditLock, HeldBy, LOCK, LockAttempt};
use es_store::transcript::{self, TRANSCRIPT, Work};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};

const V1: &str = include_str!("../../../../tests/fixtures/formats/transcript/v1.json");
const NEWER: &str = include_str!("../../../../tests/fixtures/formats/transcript/newer.json");
const WORK_DIR: &str = "EASYSHOT_TEST_TRANSCRIBE_WORK_DIR";

fn take(dir: &Path) -> EditLock {
    match EditLock::take(dir, HeldBy::Window).unwrap() {
        LockAttempt::Taken(lock) => lock,
        LockAttempt::Held(holder) => panic!("held by {holder:?}"),
    }
}

fn fixture() -> Transcript {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(TRANSCRIPT), V1).unwrap();
    transcript::read(dir.path()).unwrap().unwrap().transcript
}

fn names(dir: &Path) -> Vec<String> {
    let names = fs::read_dir(dir).unwrap();
    let mut names: Vec<_> = names
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_transcript_is_written_whole_in_its_envelope_and_reads_back_the_same() {
    let dir = tempfile::tempdir().unwrap();
    assert!(transcript::read(dir.path()).unwrap().is_none());
    take(dir.path()).write_transcript(&fixture()).unwrap();
    assert_eq!(fs::read_to_string(dir.path().join(TRANSCRIPT)).unwrap(), V1);
    assert_eq!(names(dir.path()), [LOCK, TRANSCRIPT]);
}

#[test]
fn a_newer_damaged_or_invalid_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(TRANSCRIPT);
    let lock = take(dir.path());
    let other = V1.replace("easyshot.transcript", "easyshot.edit");
    let twice = V1.replace("\"w_3\"", "\"w_1\"");
    for text in [NEWER, &V1[..V1.len() / 2], "", &other, &twice] {
        fs::write(&path, text).unwrap();
        let read = transcript::read(dir.path());
        if text == NEWER {
            assert_eq!(read.unwrap().unwrap().newer, Some(99));
        } else {
            assert!(read.is_err(), "{text}");
        }
        assert!(lock.write_transcript(&fixture()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn an_invalid_transcript_does_not_replace_a_good_file() {
    let dir = tempfile::tempdir().unwrap();
    let lock = take(dir.path());
    lock.write_transcript(&fixture()).unwrap();
    let mut transcript = fixture();
    transcript.sources[0].duration = Ticks(1);
    assert!(matches!(
        lock.write_transcript(&transcript),
        Err(Error::Transcript(_))
    ));
    assert_eq!(fs::read_to_string(dir.path().join(TRANSCRIPT)).unwrap(), V1);
}

#[test]
fn a_transcript_is_not_written_into_a_removed_folder_or_under_a_lost_lock() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("gone.easyshotrec");
    fs::create_dir(&dir).unwrap();
    let lock = take(&dir);
    fs::remove_file(dir.join(LOCK)).unwrap();
    let _second = take(&dir);
    assert!(lock.write_transcript(&fixture()).is_err());
    assert!(!dir.join(TRANSCRIPT).exists());
    fs::remove_dir_all(&dir).unwrap();
    assert!(lock.write_transcript(&fixture()).is_err());
    assert!(!dir.exists());
}

#[test]
fn work_is_private_and_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let work = Work::begin(dir.path()).unwrap().unwrap();
    let mut sound = work.sound(8).unwrap();
    sound.append(b"12345678").unwrap();
    assert_eq!(sound.written(), 8);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let folder = sound.path().parent().unwrap().to_path_buf();
    assert_eq!((mode(&folder), mode(sound.path())), (0o700, 0o600));
    assert!(folder.starts_with(dir.path().join("cache")));
    drop(work);
    assert!(names(&dir.path().join("cache")).is_empty());
}

#[test]
fn more_sound_than_the_disk_can_hold_is_refused_before_it_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let work = Work::begin(dir.path()).unwrap().unwrap();
    let refused = work.sound(u64::MAX);
    assert!(matches!(refused, Err(Error::NoSpace { needed, .. }) if needed == u64::MAX));
    assert!(names(&dir.path().join("cache/transcribe")).is_empty());
}

#[test]
fn a_cache_folder_that_links_elsewhere_is_refused_and_its_target_left_alone() {
    let root = tempfile::tempdir().unwrap();
    let other = root.path().join("other");
    fs::create_dir_all(other.join("transcribe")).unwrap();
    fs::write(other.join("transcribe/mine"), "mine").unwrap();
    for name in ["cache", "cache/transcribe"] {
        let dir = root.path().join(name.replace('/', "-"));
        fs::create_dir(&dir).unwrap();
        if name != "cache" {
            fs::create_dir(dir.join("cache")).unwrap();
        }
        symlink(&other, dir.join(name)).unwrap();
        assert!(Work::begin(&dir).is_err(), "{name}");
    }
    assert_eq!(
        fs::read_to_string(other.join("transcribe/mine")).unwrap(),
        "mine"
    );
}

#[test]
fn helper_process_that_is_at_work() {
    let Some(dir) = std::env::var_os(WORK_DIR) else {
        return;
    };
    let work = Work::begin(Path::new(&dir)).unwrap().unwrap();
    work.sound(4).unwrap().append(b"1234").unwrap();
    println!("\nworking");
    let _ = std::io::stdin().read(&mut [0]);
}

#[test]
fn a_second_run_waits_its_turn_and_clears_what_a_killed_one_left() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "transcript::helper_process_that_is_at_work"])
        .arg("--nocapture")
        .env(WORK_DIR, dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(other.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.unwrap() == "working"));

    let folder = dir.path().join("cache/transcribe");
    assert!(Work::begin(dir.path()).unwrap().is_none());
    assert_eq!(names(&folder), ["sound.f32"]);

    other.kill().unwrap();
    other.wait().unwrap();
    assert_eq!(names(&folder), ["sound.f32"]);
    fs::create_dir(folder.join("deeper")).unwrap();
    let work = Work::begin(dir.path()).unwrap().unwrap();
    assert!(names(&folder).is_empty());
    drop(work);
    assert!(!folder.exists());
}

#[test]
fn runs_that_start_while_another_ends_never_share_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                for _ in 0..2_000 {
                    if let Some(work) = Work::begin(dir.path()).unwrap() {
                        work.sound(1).unwrap().append(b"x").unwrap();
                    }
                }
            });
        }
    });
    assert!(names(&dir.path().join("cache")).is_empty());
}
