use crate::import::{Sandbox, ffmpeg};
use es_model::studio::{MIN_CLIP, Ticks};
use es_project::{Error, Keep, check_sound, open, relink};
use es_store::edit::HeldBy;
use es_studio::ops::{Batch, SoundAdd};
use std::fs;
use std::path::PathBuf;

fn tone(sandbox: &Sandbox, name: &str, seconds: f64) -> PathBuf {
    let out = sandbox.path(name);
    let sine = format!("sine=d={seconds}");
    ffmpeg(&["-f", "lavfi", "-i", &sine], &out);
    out
}

fn near(found: Ticks, seconds: f64) -> bool {
    (found.to_seconds() - seconds).abs() < 0.06
}

#[test]
fn a_sound_is_as_long_as_it_plays_and_a_video_gives_its_sound() {
    let sandbox = Sandbox::new();
    let dir = sandbox.recordings();
    fs::create_dir_all(&dir).unwrap();
    let cover = sandbox.path("cover.png");
    ffmpeg(
        &["-f", "lavfi", "-i", "color=red:s=64x64", "-frames:v", "1"],
        &cover,
    );
    let plain = tone(&sandbox, "plain.wav", 2.);
    let song = sandbox.path("song.mp3");
    let inputs = ["-i", plain.to_str().unwrap(), "-i", cover.to_str().unwrap()];
    let cover = ["-map", "0", "-map", "1", "-disposition:v", "attached_pic"];
    ffmpeg(&[&inputs[..], &cover].concat(), &song);
    let files = [
        (plain, 2.),
        (song, 2.),
        (tone(&sandbox, "voice.opus", 1.5), 1.5),
        (sandbox.video("talk.mp4", "160x90", 3, 1), 3.),
    ];
    for (file, seconds) in files {
        let found = check_sound(&dir, &file).unwrap();
        assert_eq!(found.path, file);
        assert!(near(found.duration, seconds), "{found:?}");
    }
}

#[test]
fn a_file_without_a_sound_to_use_says_why() {
    let sandbox = Sandbox::new();
    let dir = sandbox.recordings();
    fs::create_dir_all(&dir).unwrap();
    let refuse = |file: PathBuf| check_sound(&dir, &file).unwrap_err();
    let silent = sandbox.video("silent.mp4", "160x90", 1, 0);
    assert!(matches!(refuse(silent), Error::Silent(_)));
    let short = tone(&sandbox, "short.wav", MIN_CLIP.to_seconds() / 2.);
    assert!(matches!(refuse(short), Error::ShortSound(_)));
    let notes = sandbox.path("notes.txt");
    fs::write(&notes, "no sound at all").unwrap();
    assert!(matches!(refuse(notes), Error::Sound { .. }));
    assert!(matches!(refuse(dir.clone()), Error::Folder(_)));
    let gone = sandbox.path("gone.wav");
    assert!(matches!(refuse(gone), Error::File { .. }));
}

#[test]
fn a_lost_sound_is_found_again_when_it_is_long_enough() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("talk.mp4", "160x90", 2, 0);
    let mut project = sandbox.project(&video, Keep::Link);
    let found = check_sound(project.file.dir(), &tone(&sandbox, "bell.wav", 1.)).unwrap();
    let add = SoundAdd {
        path: found.path,
        duration: found.duration,
        at: Ticks::ZERO,
        start: None,
        end: None,
        r#as: None,
    };
    project.editor.apply(&Batch::new([add.into()])).unwrap();
    project.file.save(project.editor.document()).unwrap();
    let id = project.editor.document().audio.files[0].id;
    let dir = project.file.dir().to_path_buf();
    drop(project);

    let short = tone(&sandbox, "short.wav", 0.5);
    let saved = fs::read(dir.join("edit.json")).unwrap();
    let refused = relink(&dir, HeldBy::Window, id, &short).unwrap_err();
    assert!(matches!(refused, Error::Shorter { .. }));
    assert_eq!(fs::read(dir.join("edit.json")).unwrap(), saved);

    let long = tone(&sandbox, "long.wav", 3.);
    relink(&dir, HeldBy::Window, id, &long).unwrap();
    let project = open(&dir).unwrap();
    let audio = &project.editor.document().audio;
    assert_eq!((audio.files.len(), &audio.files[0].path), (1, &long));
    assert!(near(audio.files[0].duration, 3.));
    assert!(near(audio.pieces[0].end, 1.), "it plays the same part");
}
