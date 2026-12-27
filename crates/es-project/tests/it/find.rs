use crate::import::Sandbox;
use es_model::RecordingCapture;
use es_project::{project_for, sources_of};
use std::fs;
use std::os::unix::fs::symlink;

#[test]
fn a_video_inside_a_finished_recording_is_that_recording() {
    let sandbox = Sandbox::new();
    let dir = sandbox.recordings().join("demo.easyshotrec");
    fs::create_dir_all(&dir).unwrap();
    let video = sandbox.video("recordings/demo.easyshotrec/screen.mkv", "320x180", 1, 0);
    es_store::recording::write(&dir, &RecordingCapture::default()).unwrap();
    assert_eq!(
        project_for(&sandbox.recordings(), &video).unwrap(),
        dir.canonicalize().unwrap()
    );
    assert_eq!(sandbox.projects(), 1);
}

#[test]
fn a_video_is_imported_once_however_it_is_reached() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("clip.mp4", "320x180", 1, 0);
    let before = fs::read(&video).unwrap();
    let first = project_for(&sandbox.recordings(), &video).unwrap();
    let source = sources_of(&first).unwrap().remove(0);
    assert_eq!(source.path, video, "the original is linked, not copied");
    let link = sandbox.path("link.mp4");
    symlink(&video, &link).unwrap();
    for again in [&video, &link] {
        assert_eq!(project_for(&sandbox.recordings(), again).unwrap(), first);
    }
    assert_eq!(sandbox.projects(), 1);
    assert_eq!(fs::read(&video).unwrap(), before);
}

#[test]
fn a_broken_project_beside_it_is_passed_over() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("clip.mp4", "320x180", 1, 0);
    let first = project_for(&sandbox.recordings(), &video).unwrap();
    let broken = sandbox.recordings().join("broken.easyshotrec");
    fs::create_dir(&broken).unwrap();
    let newest = RecordingCapture {
        created_at: time::OffsetDateTime::now_utc() + time::Duration::DAY,
        ..RecordingCapture::default()
    };
    es_store::recording::write(&broken, &newest).unwrap();
    fs::write(broken.join("edit.json"), "not json").unwrap();
    assert_eq!(project_for(&sandbox.recordings(), &video).unwrap(), first);
}

#[test]
fn a_missing_file_makes_no_project() {
    let sandbox = Sandbox::new();
    assert!(project_for(&sandbox.recordings(), &sandbox.path("gone.mp4")).is_err());
    assert_eq!(sandbox.projects(), 0);
}
