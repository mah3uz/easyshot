use crate::import::ffmpeg;
use crate::recording::Recording;
use es_engine::sound::render;
use es_model::studio::*;
use es_project::{Error, HeldBy, Project, history, open, relink};
use es_store::edit::{EditLock, LockAttempt};
use es_studio::ops::{Batch, MonoSet, SoundAdd};
use es_studio::{Heard, sound_plan};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use time::OffsetDateTime;

/// A video of 2 s with a sound, and the document it had when its music was a setting.
fn old_project(music: Music) -> (Recording, EditDocument) {
    let recording = Recording::new("capture/v2.json", 1);
    let mut doc = open(&recording.dir).unwrap().editor.document().clone();
    doc.rev = 4;
    doc.audio.music = Some(music);
    write(&recording, &doc);
    (recording, doc)
}

fn write(recording: &Recording, doc: &EditDocument) {
    let mut file = serde_json::to_value(doc).unwrap();
    file["format"] = "easyshot.edit".into();
    file["version"] = 1.into();
    recording.put("edit.json", &file.to_string());
}

fn noise(recording: &Recording, name: &str, seconds: f64) {
    let source = format!("anoisesrc=d={seconds}:a=0.3:seed=5:r=48000");
    ffmpeg(&["-f", "lavfi", "-i", &source], &recording.dir.join(name));
}

fn heard(recording: &Recording, doc: &EditDocument) -> Vec<f32> {
    let work = tempfile::tempdir().unwrap();
    let cancel = AtomicBool::new(false);
    let made = render(doc, &recording.dir, work.path(), &mut |_| {}, &cancel);
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(made.unwrap().expect("a sound"))
        .args(["-f", "f32le", "pipe:1"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let (samples, _) = out.stdout.as_chunks();
    samples.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

fn assert_same_sound(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    let apart = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    let apart = apart.fold(0.0, f32::max);
    assert!(apart < 1e-6, "{apart}");
}

fn document(project: &Project) -> &EditDocument {
    project.editor.document()
}

fn only_piece(doc: &EditDocument) -> (&SoundFile, &SoundPiece) {
    assert_eq!(doc.audio.music, None);
    let ([file], [piece]) = (&doc.audio.files[..], &doc.audio.pieces[..]) else {
        panic!("{:?}", doc.audio);
    };
    assert_eq!(piece.media, SoundMedia::File { file: file.id });
    (file, piece)
}

fn edit_and_save(project: &mut Project) {
    project.file.lock(HeldBy::Window).unwrap();
    let edit = MonoSet { enabled: false };
    project.editor.apply(&Batch::new([edit.into()])).unwrap();
    project.file.save(project.editor.document()).unwrap();
    project.file.unlock();
}

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

#[test]
fn old_music_opens_as_one_piece_once_and_sounds_as_it_did() {
    let mut loud = Music::new("bed.wav".into());
    (loud.volume, loud.ducking.ratio) = (0.8, 3.0);
    for music in [Music::new("bed.wav".into()), loud] {
        let (recording, old) = old_project(music.clone());
        noise(&recording, "bed.wav", 0.7);
        let on_disk = recording.text("edit.json");
        let mut project = open(&recording.dir).unwrap();
        assert_eq!(
            recording.text("edit.json"),
            on_disk,
            "opening writes nothing"
        );
        assert!(project.editor.undo_step().is_none());

        let opened = document(&project).clone();
        let (file, piece) = only_piece(&opened);
        assert_eq!((&file.path, file.duration), (&music.path, ms(700)));
        assert_eq!(
            (piece.start, piece.end, piece.at),
            (Ticks::ZERO, ms(700), Ticks::ZERO)
        );
        assert_eq!((piece.repeat, piece.fade_out), (Repeat::ToEnd, ms(2000)));
        assert_eq!(
            (piece.volume, piece.ducking),
            (music.volume, Some(music.ducking))
        );
        let (plan, old_plan) = (sound_plan(&opened), sound_plan(&old));
        let [recorded @ .., Heard::Free(_)] = &plan[..] else {
            panic!("{plan:?}");
        };
        assert_eq!(recorded, old_plan, "the recorded sound is as it was");
        assert_same_sound(&heard(&recording, &old), &heard(&recording, &opened));

        edit_and_save(&mut project);
        assert!(!recording.text("edit.json").contains("\"music\""));
        let again = open(&recording.dir).unwrap();
        assert_eq!(document(&again), document(&project));
        assert_eq!(sound_plan(document(&again)), sound_plan(&opened));
        assert_eq!(only_piece(document(&again)), only_piece(&opened));
    }
}

/// The window compares the two until they agree, and never finishes opening if they cannot.
#[test]
fn what_is_read_under_the_lock_is_what_was_opened_and_can_be_saved_as_it_is() {
    for name in ["bed.wav", "gone.wav", "short.wav"] {
        let (recording, _) = old_project(Music::new(name.into()));
        noise(&recording, "bed.wav", 0.7);
        noise(&recording, "short.wav", 0.05);
        let mut project = open(&recording.dir).unwrap();
        project.file.lock(HeldBy::Window).unwrap();
        let read = project.file.reread().unwrap().unwrap();
        assert_eq!(&read, document(&project), "{name}");
        project.file.save(&read).unwrap();
        assert_eq!(document(&open(&recording.dir).unwrap()), &read, "{name}");
    }
}

#[test]
fn lost_music_is_as_long_as_the_video_until_its_file_is_found() {
    let (recording, old) = old_project(Music::new("gone.wav".into()));
    let mut project = open(&recording.dir).unwrap();
    let video = document(&project).sources[0].duration;
    let (file, piece) = only_piece(document(&project));
    assert_eq!(
        (file.duration, piece.end, piece.repeat),
        (video, video, Repeat::ToEnd)
    );
    let id = file.id;

    for (name, seconds) in [("shorter.wav", 0.5), ("longer.wav", 3.0)] {
        noise(&recording, name, seconds);
        write(&recording, &old);
        relink(
            &recording.dir,
            HeldBy::Window,
            id,
            &recording.dir.join(name),
        )
        .unwrap();
        let found = open(&recording.dir).unwrap();
        let (file, piece) = only_piece(document(&found));
        let length = Ticks::from_seconds(seconds).unwrap();
        assert_eq!(
            (file.path.as_path(), file.duration),
            (Path::new(name), length)
        );
        assert_eq!((piece.end, piece.repeat), (length, Repeat::ToEnd));
        let mut as_music = old.clone();
        as_music.audio.music = Some(Music::new(name.into()));
        assert_same_sound(
            &heard(&recording, &as_music),
            &heard(&recording, document(&found)),
        );
    }

    write(&recording, &old);
    edit_and_save(&mut project);
    noise(&recording, "gone.wav", 0.7);
    let back = open(&recording.dir).unwrap();
    assert_same_sound(
        &heard(&recording, &old),
        &heard(&recording, document(&back)),
    );
}

#[test]
fn a_found_file_that_is_shorter_is_refused_only_for_a_sound_that_does_not_repeat_all_of_it() {
    let (recording, _) = old_project(Music::new("bed.wav".into()));
    noise(&recording, "bed.wav", 1.5);
    noise(&recording, "new.wav", 1.0);
    let new = recording.dir.join("new.wav");
    let opened = document(&open(&recording.dir).unwrap()).clone();
    let id = only_piece(&opened).0.id;
    let put = |change: fn(&mut SoundPiece)| {
        let mut doc = opened.clone();
        change(&mut doc.audio.pieces[0]);
        doc.check().unwrap();
        write(&recording, &doc);
        relink(&recording.dir, HeldBy::Window, id, &new)
    };
    put(|p| p.begins = Some(ms(1300))).unwrap();
    let found = open(&recording.dir).unwrap();
    let (_, piece) = only_piece(document(&found));
    assert_eq!((piece.end, piece.begins), (ms(1000), Some(ms(300))));
    for change in [
        (|p| (p.repeat, p.fade_out) = (Repeat::No, Ticks::ZERO)) as fn(&mut SoundPiece),
        |p| p.start = ms(100),
    ] {
        assert!(matches!(put(change), Err(Error::Shorter { .. })));
    }
}

#[test]
fn music_that_cannot_be_a_piece_stays_and_the_project_opens_and_saves() {
    let (recording, old) = old_project(Music::new("odd.wav".into()));
    for is_short in [true, false] {
        write(&recording, &old);
        if is_short {
            noise(&recording, "odd.wav", 0.05);
        } else {
            recording.put("odd.wav", "no sound at all");
        }
        let mut project = open(&recording.dir).unwrap();
        assert_eq!(document(&project), &old);
        edit_and_save(&mut project);
        let again = open(&recording.dir).unwrap();
        assert_eq!(document(&again).audio.music, old.audio.music);
        assert_eq!(document(&again).audio.pieces, []);
    }
}

#[test]
fn a_project_that_cannot_be_written_keeps_its_music_on_the_disk() {
    let (recording, old) = old_project(Music::new("bed.wav".into()));
    noise(&recording, "bed.wav", 0.7);
    let on_disk = recording.text("edit.json");
    let LockAttempt::Taken(held) = EditLock::take(&recording.dir, HeldBy::Agent).unwrap() else {
        panic!("free");
    };
    let mut project = open(&recording.dir).unwrap();
    assert!(matches!(
        project.file.lock(HeldBy::Window),
        Err(Error::Locked(_))
    ));
    assert!(matches!(
        project.file.save(project.editor.document()),
        Err(Error::NotLocked)
    ));
    assert_same_sound(
        &heard(&recording, &old),
        &heard(&recording, document(&project)),
    );
    assert_eq!(recording.text("edit.json"), on_disk);
    drop(held);

    let mut newer: serde_json::Value = serde_json::from_str(&on_disk).unwrap();
    newer["version"] = 999.into();
    recording.put("edit.json", &newer.to_string());
    assert!(matches!(open(&recording.dir), Err(Error::Newer { .. })));
    let id = only_piece(document(&project)).0.id;
    let bed = recording.dir.join("bed.wav");
    let refused = relink(&recording.dir, HeldBy::Window, id, &bed);
    assert!(matches!(refused, Err(Error::Newer { .. })));
    assert_eq!(recording.text("edit.json"), newer.to_string());
}

fn step(document: EditDocument) -> HistoryStep {
    HistoryStep {
        document,
        label: None,
        client_id: None,
        time: OffsetDateTime::UNIX_EPOCH,
    }
}

fn keep_steps(recording: &Recording, mut history: EditHistory) {
    write(recording, &history.current);
    let LockAttempt::Taken(lock) = EditLock::take(&recording.dir, HeldBy::Agent).unwrap() else {
        panic!("free");
    };
    lock.write_history(&mut history).unwrap();
}

/// None, then `first.wav`, then `second.wav`, then louder: what `music_set` left behind.
fn documents(old: &EditDocument) -> [EditDocument; 4] {
    let with = |rev, music| {
        let mut doc = old.clone();
        doc.rev = rev;
        doc.audio.music = music;
        doc
    };
    let mut louder = Music::new("second.wav".into());
    louder.volume = 0.9;
    [
        with(1, None),
        with(2, Some(Music::new("first.wav".into()))),
        with(3, Some(Music::new("second.wav".into()))),
        with(4, Some(louder)),
    ]
}

#[test]
fn steps_from_when_music_was_a_setting_are_undone_and_redone_as_steps_of_the_piece() {
    let (recording, old) = old_project(Music::new("second.wav".into()));
    noise(&recording, "first.wav", 0.5);
    noise(&recording, "second.wav", 0.7);
    let [none, first, second, louder] = documents(&old);
    keep_steps(
        &recording,
        EditHistory {
            current: second.clone(),
            undo: vec![step(none), step(first.clone())],
            redo: vec![step(louder.clone())],
        },
    );
    let mut project = open(&recording.dir).unwrap();
    let piece = only_piece(document(&project)).1.id;
    let kept = history(&recording.dir).unwrap().unwrap();
    assert!(
        project.editor.keep(kept),
        "the steps belong to what was opened"
    );
    project.file.lock(HeldBy::Window).unwrap();

    project.editor.redo().unwrap();
    assert_eq!(only_piece(document(&project)).1.volume, 0.9);
    assert_same_sound(
        &heard(&recording, &louder),
        &heard(&recording, document(&project)),
    );
    project.editor.undo().unwrap();
    project.editor.undo().unwrap();
    let (file, is) = only_piece(document(&project));
    assert_eq!(
        (file.path.as_path(), is.id),
        (Path::new("first.wav"), piece)
    );
    assert_same_sound(
        &heard(&recording, &first),
        &heard(&recording, document(&project)),
    );
    project.file.save(project.editor.document()).unwrap();
    project.file.save_history(&project.editor).unwrap();
    project.editor.undo().unwrap();
    assert_eq!(document(&project).audio.pieces, []);
    assert_eq!(document(&project).audio.music, None);

    let again = open(&recording.dir).unwrap();
    let kept = history(&recording.dir).unwrap().unwrap();
    assert_eq!(&kept.current, document(&again));
    assert_eq!((kept.undo.len(), kept.redo.len()), (1, 2));
}

#[test]
fn a_new_sound_never_gets_the_id_of_music_that_an_undo_brings_back() {
    let (recording, old) = old_project(Music::new("first.wav".into()));
    noise(&recording, "first.wav", 0.5);
    let [none, first, ..] = documents(&old);
    let current = EditDocument { rev: 5, ..none };
    let undo = vec![step(first)];
    let redo = Vec::new();
    keep_steps(
        &recording,
        EditHistory {
            current,
            undo,
            redo,
        },
    );
    let mut project = open(&recording.dir).unwrap();
    let kept = history(&recording.dir).unwrap().unwrap();
    assert!(project.editor.keep(kept));
    let add = SoundAdd {
        path: "first.wav".into(),
        duration: ms(500),
        at: Ticks::ZERO,
        start: None,
        end: None,
        r#as: None,
    };
    project.editor.apply(&Batch::new([add.into()])).unwrap();
    let new = only_piece(document(&project)).1.id;
    project.editor.undo().unwrap();
    project.editor.undo().unwrap();
    let back = only_piece(document(&project)).1.id;
    assert_ne!(back, new);
    document(&project).check().unwrap();
    project.file.lock(HeldBy::Window).unwrap();
    project.file.save(project.editor.document()).unwrap();
    assert_eq!(document(&open(&recording.dir).unwrap()), document(&project));
}

#[test]
fn a_step_whose_music_cannot_be_a_piece_brings_it_back_as_it_was() {
    let (recording, old) = old_project(Music::new("first.wav".into()));
    recording.put("first.wav", "no sound at all");
    let [none, first, ..] = documents(&old);
    let music = first.audio.music.clone();
    let current = EditDocument { rev: 5, ..none };
    let undo = vec![step(first)];
    let redo = Vec::new();
    keep_steps(
        &recording,
        EditHistory {
            current,
            undo,
            redo,
        },
    );
    let mut project = open(&recording.dir).unwrap();
    let kept = history(&recording.dir).unwrap().unwrap();
    assert!(project.editor.keep(kept));
    project.editor.undo().unwrap();
    assert_eq!(document(&project).audio.music, music);
}

#[test]
fn music_from_a_file_that_is_among_the_sounds_already_shares_it() {
    let (recording, mut old) = old_project(Music::new("bed.wav".into()));
    noise(&recording, "bed.wav", 0.7);
    let file = SoundFile {
        id: old.next_id.mint(),
        path: "bed.wav".into(),
        duration: ms(700),
    };
    let media = SoundMedia::File { file: file.id };
    let piece = SoundPiece::new(old.next_id.mint(), media, ms(100), ms(600), ms(300));
    old.audio.files.push(file);
    old.audio.pieces.push(piece);
    write(&recording, &old);
    let project = open(&recording.dir).unwrap();
    let audio = &document(&project).audio;
    assert_eq!((audio.files.len(), audio.pieces.len()), (1, 2));
    assert_eq!(
        (audio.pieces[1].media, audio.pieces[1].end),
        (media, ms(700))
    );
    assert_same_sound(
        &heard(&recording, &old),
        &heard(&recording, document(&project)),
    );
}
