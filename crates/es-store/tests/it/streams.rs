#![allow(clippy::unwrap_used)]
use es_model::recording::{KeystrokeSample, PressPhase, RecordingInput};
use es_model::studio::Ticks;
use es_model::{
    ClickRecord, FocusRecord, KeyName, KeyRecord, MarkerRecord, Modifier, PointerLevel,
    PointerRecord, StreamRecord,
};
use es_store::Error;
use es_store::recording::{self, INPUT};
use es_store::streams::{InputMigration, StreamReader, StreamWriter, migrate_input};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const RECORDED: &str = "v1-recorded.json";

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/formats")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn read<R: StreamRecord>(dir: &Path) -> (Vec<R>, bool) {
    let mut reader = StreamReader::<R>::open(dir).unwrap().unwrap();
    let records = reader.by_ref().collect::<Result<_, _>>().unwrap();
    (records, reader.cut_off())
}

fn write<R: StreamRecord>(dir: &Path, records: &[R]) {
    let mut writer = StreamWriter::open(dir).unwrap();
    for r in records {
        writer.append(r).unwrap();
    }
    writer.finish().unwrap();
}

fn at(n: i64) -> PointerRecord {
    PointerRecord {
        t: Ticks(n * 750),
        x: (n % 1000) as f64 / 1000.0,
        y: 0.25,
        shape: (n % 2 == 0).then(|| "zeiger-ü".into()),
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn every_stream_fixture_is_written_back_byte_for_byte() {
    fn same<R: StreamRecord>(fixture_dir: &str, lines: usize) {
        let dir = tempfile::tempdir().unwrap();
        let text = fixture(&format!("{fixture_dir}/v1.jsonl"));
        fs::write(dir.path().join(R::FILE), &text).unwrap();
        let (records, cut_off) = read::<R>(dir.path());
        assert_eq!((records.len(), cut_off), (lines, false));

        let copy = tempfile::tempdir().unwrap();
        write(copy.path(), &records);
        assert_eq!(fs::read_to_string(copy.path().join(R::FILE)).unwrap(), text);
    }
    same::<PointerRecord>("pointer", 3);
    same::<ClickRecord>("clicks", 3);
    same::<KeyRecord>("keys", 4);
    same::<FocusRecord>("focus", 2);
    same::<MarkerRecord>("markers", 1);
}

#[test]
fn a_stream_cut_anywhere_in_its_last_two_lines_reads_and_goes_on_from_a_fresh_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(PointerRecord::FILE);
    let all: Vec<_> = (0..5).map(at).collect();
    write(dir.path(), &all);
    let whole = fs::read(&path).unwrap();
    let line_ends: Vec<usize> = (0..whole.len())
        .filter(|&i| whole[i] == b'\n')
        .map(|i| i + 1)
        .collect();
    for cut in line_ends[line_ends.len() - 3]..=whole.len() {
        fs::write(&path, &whole[..cut]).unwrap();
        let kept = line_ends[1..].iter().filter(|&&end| end - 1 <= cut).count();
        let lost_part = !line_ends.contains(&cut) && !line_ends.contains(&(cut + 1));
        assert_eq!(
            read::<PointerRecord>(dir.path()),
            (all[..kept].to_vec(), lost_part),
            "cut at {cut}"
        );

        let new = at(77);
        write(dir.path(), std::slice::from_ref(&new));
        let expected: Vec<_> = all[..kept].iter().cloned().chain([new]).collect();
        assert_eq!(
            read::<PointerRecord>(dir.path()),
            (expected, false),
            "appended after a cut at {cut}"
        );
    }
}

#[test]
fn a_bad_line_in_the_middle_is_an_error_with_its_number() {
    let dir = tempfile::tempdir().unwrap();
    let head = r#"{"format":"easyshot.pointer","version":1}"#;
    let good = r#"{"t":1,"x":0.5,"y":0.5}"#;
    for bad in ["", "{\"t\":2,\"x\":0.5", r#"{"t":2,"x":7.0,"y":0.5}"#] {
        let text = format!("{head}\n{good}\n{bad}\n{good}\n");
        fs::write(dir.path().join(PointerRecord::FILE), text).unwrap();
        let mut reader = StreamReader::<PointerRecord>::open(dir.path())
            .unwrap()
            .unwrap();
        assert!(reader.next().unwrap().is_ok());
        let Some(Err(Error::Parse { line, message, .. })) = reader.next() else {
            panic!("{bad:?} was read");
        };
        assert_eq!(line, 3);
        assert!(!message.contains("line 1"), "{message}");
        assert!(reader.next().is_none() && !reader.cut_off());
    }
}

#[test]
fn a_stream_of_another_format_or_without_a_header_is_neither_read_nor_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(PointerRecord::FILE);
    for text in [
        "",
        "{\"t\":1,\"x\":0.5,\"y\":0.5}\n",
        "{\"format\":\"easyshot.clicks\",\"version\":1}\n",
        "{\"format\":\"easyshot.pointer\",\"version\":0}\n",
        "{\"format\":\"easyshot.poi",
    ] {
        fs::write(&path, text).unwrap();
        assert!(StreamReader::<PointerRecord>::open(dir.path()).is_err());
        assert!(StreamWriter::<PointerRecord>::open(dir.path()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn a_newer_stream_reads_and_is_never_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(PointerRecord::FILE);
    let newer = "{\"format\":\"easyshot.pointer\",\"version\":2,\"w\":1920}\n\
                 {\"t\":1,\"x\":0.5,\"y\":0.5,\"pressure\":1}\n\
                 {\"at\":2}\n{\"t\":3,\"x\"";
    fs::write(&path, newer).unwrap();
    let mut reader = StreamReader::<PointerRecord>::open(dir.path())
        .unwrap()
        .unwrap();
    assert_eq!(reader.newer_version(), Some(2));
    assert_eq!(reader.next().unwrap().unwrap().t, Ticks(1));
    assert!(matches!(
        reader.next(),
        Some(Err(Error::NewerVersion { version: 2 }))
    ));
    assert!(matches!(
        StreamWriter::<PointerRecord>::open(dir.path()),
        Err(Error::NewerVersion { version: 2 })
    ));
    recording::write(dir.path(), &RecordingInput::default()).unwrap();
    assert_eq!(
        migrate_input(dir.path()).unwrap().pointer,
        PointerLevel::Full
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), newer);
}

#[test]
fn a_flush_makes_every_record_so_far_readable() {
    let dir = tempfile::tempdir().unwrap();
    let mut writer = StreamWriter::<PointerRecord>::open(dir.path()).unwrap();
    writer.append(&at(1)).unwrap();
    assert_eq!(read::<PointerRecord>(dir.path()).0, []);
    writer.flush().unwrap();
    assert_eq!(read(dir.path()), (vec![at(1)], false));
    writer.append(&at(2)).unwrap();
    drop(writer);
    assert_eq!(read(dir.path()), (vec![at(1), at(2)], false));
}

#[test]
fn a_record_no_reader_would_take_is_refused_and_leaves_no_trace() {
    let dir = tempfile::tempdir().unwrap();
    let mut writer = StreamWriter::<PointerRecord>::open(dir.path()).unwrap();
    let nowhere = PointerRecord {
        x: f64::NAN,
        ..at(1)
    };
    assert!(matches!(writer.append(&nowhere), Err(Error::Record(_))));
    writer.append(&at(2)).unwrap();
    writer.finish().unwrap();
    assert_eq!(read(dir.path()), (vec![at(2)], false));
}

#[test]
fn a_second_writer_is_refused_while_the_first_has_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let first = StreamWriter::<PointerRecord>::open(dir.path()).unwrap();
    assert!(StreamWriter::<PointerRecord>::open(dir.path()).is_err());
    assert!(StreamWriter::<ClickRecord>::open(dir.path()).is_ok());
    drop(first);
    assert!(StreamWriter::<PointerRecord>::open(dir.path()).is_ok());
}

#[test]
fn a_new_stream_is_private_and_a_removed_folder_stays_removed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    write::<KeyRecord>(dir.path(), &[]);
    let mode = |name: &str| {
        fs::metadata(dir.path().join(name))
            .unwrap()
            .permissions()
            .mode()
    };
    assert_eq!(mode(KeyRecord::FILE) & 0o077, 0);
    assert_eq!(names(dir.path()), [KeyRecord::FILE]);

    let gone = dir.path().join("discarded.easyshotrec");
    assert!(StreamWriter::<KeyRecord>::open(&gone).is_err());
    assert!(!gone.exists());
}

fn old_recording(input: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(INPUT), fixture(&format!("input/{input}"))).unwrap();
    dir
}

fn key(ms: i64, mods: &[Modifier], key: KeyName) -> KeyRecord {
    KeyRecord::new(Ticks::from_millis(ms), mods.to_vec(), key).unwrap()
}

#[test]
fn an_old_recording_keeps_its_clicks_and_known_keys() {
    use Modifier::*;
    let dir = old_recording(RECORDED);
    assert_eq!(
        migrate_input(dir.path()).unwrap(),
        InputMigration {
            pointer: PointerLevel::ClicksOnly,
            dropped_keys: 2,
        }
    );
    assert_eq!(
        read::<KeyRecord>(dir.path()).0,
        [
            key(1230, &[Ctrl], KeyName::C),
            key(1500, &[Ctrl, Alt, Shift, Super], KeyName::Left),
            key(2000, &[], KeyName::Enter),
            key(3500, &[Ctrl], KeyName::Space),
        ]
    );
    let click = |ms, x, y, phase| ClickRecord {
        t: Ticks::from_millis(ms),
        x,
        y,
        button: 0,
        phase,
    };
    assert_eq!(
        read::<ClickRecord>(dir.path()).0,
        [
            click(300, None, None, PressPhase::Down),
            click(400, Some(0.25), Some(1.0), PressPhase::Up),
        ]
    );
    assert_eq!(names(dir.path()), ["clicks.jsonl", INPUT, "keys.jsonl"]);
    assert_eq!(
        fs::read_to_string(dir.path().join(INPUT)).unwrap(),
        fixture("input/v1-recorded.json")
    );
}

#[test]
fn an_old_recording_with_pointer_travel_keeps_all_of_it() {
    let dir = old_recording("v1.json");
    let done = migrate_input(dir.path()).unwrap();
    assert_eq!((done.pointer, done.dropped_keys), (PointerLevel::Full, 0));
    let places: Vec<_> = read::<PointerRecord>(dir.path())
        .0
        .iter()
        .map(|p| (p.t, p.x, p.y))
        .collect();
    assert_eq!(
        places,
        [(Ticks(0), 0.5, 0.5), (Ticks::from_millis(250), 0.52, 0.51)]
    );
}

#[test]
fn a_migration_stopped_anywhere_ends_the_same_when_run_again() {
    let dir = old_recording("v1.json");
    let done = migrate_input(dir.path()).unwrap();
    let streams = [PointerRecord::FILE, ClickRecord::FILE, KeyRecord::FILE];
    let paths: Vec<PathBuf> = streams.iter().map(|f| dir.path().join(f)).collect();
    let contents = || {
        paths
            .iter()
            .map(|p| fs::read(p).unwrap())
            .collect::<Vec<_>>()
    };
    let complete = contents();
    for missing in 0..1 << paths.len() {
        for (i, p) in paths.iter().enumerate() {
            if missing & (1 << i) != 0 {
                fs::remove_file(p).unwrap();
            }
        }
        fs::write(dir.path().join(".easyshot-tmp-left"), "{\"format\":").unwrap();
        assert_eq!(migrate_input(dir.path()).unwrap(), done);
        assert_eq!(contents(), complete, "missing streams {missing:03b}");
    }
}

#[test]
fn a_stream_that_exists_is_never_overwritten() {
    let dir = old_recording("v1.json");
    let recorded = [at(1), at(2), at(3)];
    write(dir.path(), &recorded);
    let mut writer = StreamWriter::<ClickRecord>::open(dir.path()).unwrap();
    migrate_input(dir.path()).unwrap();
    writer.flush().unwrap();
    assert_eq!(read::<PointerRecord>(dir.path()).0, recorded);
    assert!(read::<ClickRecord>(dir.path()).0.is_empty());
    assert_eq!(read::<KeyRecord>(dir.path()).0.len(), 1);
}

#[test]
fn a_typed_password_never_reaches_the_keys_stream() {
    let dir = tempfile::tempdir().unwrap();
    let typed = |modifiers: &[&str]| {
        "password"
            .chars()
            .map(|c| KeystrokeSample {
                time: 1.0,
                modifiers: modifiers.iter().map(|m| (*m).to_owned()).collect(),
                key: c.to_uppercase().collect(),
            })
            .collect::<Vec<_>>()
    };
    let input = RecordingInput {
        keystrokes: [typed(&[]), typed(&["⇧"]), typed(&["shift"])].concat(),
        ..RecordingInput::default()
    };
    recording::write(dir.path(), &input).unwrap();
    let done = migrate_input(dir.path()).unwrap();
    assert_eq!((done.pointer, done.dropped_keys), (PointerLevel::None, 24));
    assert_eq!(
        fs::read_to_string(dir.path().join(KeyRecord::FILE)).unwrap(),
        "{\"format\":\"easyshot.keys\",\"version\":1}\n"
    );
}

#[test]
fn an_input_file_that_cannot_be_read_makes_no_stream() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        migrate_input(dir.path()).unwrap(),
        InputMigration {
            pointer: PointerLevel::None,
            dropped_keys: 0,
        }
    );
    for text in [
        "{\"format\":\"easyshot.input\",\"version\":1,\"pre",
        "{\"format\":\"easyshot.input\",\"version\":2,\"presses\":[]}",
    ] {
        fs::write(dir.path().join(INPUT), text).unwrap();
        assert!(migrate_input(dir.path()).is_err());
        assert_eq!(names(dir.path()), [INPUT]);
        assert_eq!(fs::read_to_string(dir.path().join(INPUT)).unwrap(), text);
    }
}

#[test]
fn an_hour_of_pointer_data_reads_fast_and_a_piece_at_a_time() {
    const LINES: i64 = 400_000;
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &(0..LINES).map(at).collect::<Vec<_>>());

    let start = Instant::now();
    let count = StreamReader::<PointerRecord>::open(dir.path())
        .unwrap()
        .unwrap()
        .map(|r| r.unwrap().t)
        .filter(|t| t.0 % 750 == 0)
        .count();
    let took = start.elapsed();
    assert_eq!(count as i64, LINES);
    assert!(took < Duration::from_secs(1), "{took:?}");

    let mut reader = StreamReader::<PointerRecord>::open(dir.path())
        .unwrap()
        .unwrap();
    assert_eq!(reader.next().unwrap().unwrap(), at(0));
    let file = fs::OpenOptions::new()
        .write(true)
        .open(dir.path().join(PointerRecord::FILE))
        .unwrap();
    file.set_len(200_000).unwrap();
    assert!(
        reader.map(Result::unwrap).count() < 10_000,
        "the reader held the part of the file that was removed"
    );
}
