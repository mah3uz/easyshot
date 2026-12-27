use crate::recording::{Recording, fixture, movie};
use es_model::studio::{FrameRate, Ticks};
use es_model::{AudioTrack, PointerLevel};
use es_project::{Error, Warning, open};
use std::fs;
use std::path::PathBuf;

#[test]
fn an_old_recording_opens_as_one_clip_over_all_of_it() {
    for (capture, sounds, roles) in [
        ("capture/v1.json", 1, vec![Some(AudioTrack::System)]),
        (
            "capture/v2.json",
            2,
            vec![Some(AudioTrack::System), Some(AudioTrack::Mic)],
        ),
        ("capture/v2.json", 1, vec![None]),
    ] {
        let recording = Recording::new(capture, sounds);
        let project = open(&recording.dir).unwrap();
        let doc = project.editor.document();
        assert_eq!(doc.check(), Ok(()));
        let [source] = &doc.sources[..] else {
            panic!("{} sources", doc.sources.len());
        };
        assert_eq!(source.path, PathBuf::from("screen.mkv"));
        assert_eq!((source.width, source.height), (320, 180));
        assert_eq!(
            (doc.fps, source.fps),
            (FrameRate::FPS_30, FrameRate::FPS_30)
        );
        assert!((source.duration - Ticks::from_millis(2000)).0.abs() <= 180);
        let [clip] = &doc.clips[..] else {
            panic!("{} clips", doc.clips.len());
        };
        assert_eq!(clip.span.source, source.id);
        assert_eq!(
            (clip.span.start, clip.span.end),
            (Ticks::ZERO, source.duration)
        );
        let found: Vec<_> = doc.audio.tracks.iter().map(|t| t.role).collect();
        assert_eq!(found, roles, "{capture}");

        assert_eq!(project.pointer, PointerLevel::ClicksOnly);
        assert!(project.cursor_in_video);
        assert_eq!(project.warnings, []);
        assert!(recording.has("clicks.jsonl"));
        assert!(!recording.has("edit.json") && !recording.has("edit.lock"));
    }
}

#[test]
fn the_first_document_is_the_same_every_time() {
    let recording = Recording::new("capture/v3.json", 2);
    let first = open(&recording.dir).unwrap();
    let again = open(&recording.dir).unwrap();
    assert_eq!(first.editor.document(), again.editor.document());
    assert!(!first.cursor_in_video);
}

#[test]
fn a_recording_with_skipped_frames_keeps_the_rate_it_was_made_at() {
    let recording = Recording::without_movie("capture/v1.json");
    let gaps = "not(between(n,10,25))*not(eq(n,40))";
    movie(&recording.dir.join("screen.mkv"), gaps, 0);
    let project = open(&recording.dir).unwrap();
    assert_eq!(project.editor.document().fps, FrameRate::FPS_60);
}

#[test]
fn a_movie_outside_the_folder_is_found() {
    let recording = Recording::without_movie("capture/v1.json");
    let outside = recording.root.join("kept elsewhere.mkv");
    movie(&outside, "1", 0);
    let named = format!("{:?}", outside.to_str().unwrap());
    for name in [&*named, "\"../kept elsewhere.mkv\""] {
        let capture = fixture("capture/v1.json").replace("\"screen.mkv\"", name);
        recording.put("capture.json", &capture);
        let project = open(&recording.dir).unwrap();
        let path = &project.editor.document().sources[0].path;
        assert_eq!(format!("{:?}", path.to_str().unwrap()), *name);
    }
}

#[test]
fn a_missing_movie_is_an_error_with_the_path_looked_for() {
    let recording = Recording::without_movie("capture/v1.json");
    let looked_for = recording.dir.join("screen.mkv");
    for edit in [None, Some(fixture("edit/v1.json"))] {
        if let Some(edit) = edit {
            recording.put("edit.json", &edit);
        }
        let Err(Error::MovieMissing(path)) = open(&recording.dir) else {
            panic!("opened without its movie");
        };
        assert_eq!(path, looked_for);
    }
}

#[test]
fn a_missing_appended_source_is_only_a_warning() {
    let recording = Recording::new("capture/v2.json", 0);
    recording.put("edit.json", &fixture("edit/v1.json"));
    let project = open(&recording.dir).unwrap();
    let doc = project.editor.document();
    assert_eq!(doc.rev, 13);
    let missing = |i: usize, path: PathBuf| Warning::MissingFile {
        source: doc.sources[i].id,
        path,
    };
    let camera = recording.dir.join("camera.mkv");
    assert_eq!(
        project.warnings,
        [missing(0, camera), missing(1, "/videos/intro.mp4".into())]
    );
}

#[test]
fn a_folder_that_is_no_finished_recording_is_refused_and_left_alone() {
    let recording = Recording::without_movie("capture/v1.json");
    fs::remove_file(recording.dir.join("capture.json")).unwrap();
    assert!(matches!(open(&recording.dir), Err(Error::Unfinished(_))));
    assert!(!recording.has("clicks.jsonl"));
    for dir in [&recording.root, &recording.root.join("nothing")] {
        assert!(matches!(open(dir), Err(Error::NotARecording(_))));
    }
}

#[test]
fn a_movie_that_does_not_play_is_an_error() {
    let recording = Recording::without_movie("capture/v1.json");
    recording.put("screen.mkv", "not a movie");
    assert!(matches!(open(&recording.dir), Err(Error::Movie { .. })));
}

#[test]
fn pointer_data_that_cannot_be_read_does_not_stop_the_edit() {
    let recording = Recording::new("capture/v1.json", 0);
    recording.put("input.json", "{\"format\":");
    let project = open(&recording.dir).unwrap();
    assert_eq!(project.pointer, PointerLevel::None);
    assert!(matches!(project.warnings[..], [Warning::PointerData(_)]));
    assert_eq!(recording.text("input.json"), "{\"format\":");
}
