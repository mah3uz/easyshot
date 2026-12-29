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
        project_for(&sandbox.recordings(), &video).unwrap().dir,
        dir.canonicalize().unwrap()
    );
    assert_eq!(sandbox.projects(), 1);
}

#[test]
fn a_video_is_imported_once_however_it_is_reached() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("clip.mp4", "320x180", 1, 0);
    let before = fs::read(&video).unwrap();
    let first = project_for(&sandbox.recordings(), &video).unwrap().dir;
    let source = sources_of(&first).unwrap().remove(0);
    assert_eq!(source.path, video, "the original is linked, not copied");
    let link = sandbox.path("link.mp4");
    symlink(&video, &link).unwrap();
    for again in [&video, &link] {
        assert_eq!(
            project_for(&sandbox.recordings(), again).unwrap().dir,
            first
        );
    }
    assert_eq!(sandbox.projects(), 1);
    assert_eq!(fs::read(&video).unwrap(), before);
}

#[test]
fn a_broken_project_beside_it_is_passed_over() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("clip.mp4", "320x180", 1, 0);
    let first = project_for(&sandbox.recordings(), &video).unwrap().dir;
    let broken = sandbox.recordings().join("broken.easyshotrec");
    fs::create_dir(&broken).unwrap();
    let newest = RecordingCapture {
        created_at: time::OffsetDateTime::now_utc() + time::Duration::DAY,
        ..RecordingCapture::default()
    };
    es_store::recording::write(&broken, &newest).unwrap();
    fs::write(broken.join("edit.json"), "not json").unwrap();
    assert_eq!(
        project_for(&sandbox.recordings(), &video).unwrap().dir,
        first
    );
}

#[test]
fn a_missing_file_makes_no_project() {
    let sandbox = Sandbox::new();
    assert!(project_for(&sandbox.recordings(), &sandbox.path("gone.mp4")).is_err());
    assert_eq!(sandbox.projects(), 0);
}

fn exported_from(sandbox: &Sandbox, name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let project = project_for(
        &sandbox.recordings(),
        &sandbox.video("clip.mp4", "320x180", 1, 0),
    );
    let project = project.unwrap().dir;
    let export = sandbox.video(name, "320x180", 1, 0);
    es_store::exports::remember(&project, &export).unwrap();
    (project, export)
}

#[test]
fn an_exported_video_opens_the_project_it_was_made_from() {
    let sandbox = Sandbox::new();
    let (project, export) = exported_from(&sandbox, "out.mp4");
    let link = sandbox.path("link.mp4");
    symlink(&export, &link).unwrap();
    for video in [&export, &link] {
        let found = project_for(&sandbox.recordings(), video).unwrap();
        assert_eq!((found.dir, found.made_it), (project.clone(), true));
    }
    assert_eq!(sandbox.projects(), 1);
}

#[test]
fn an_export_wins_over_an_empty_project_made_of_it_earlier_and_that_one_stays() {
    let sandbox = Sandbox::new();
    let video = sandbox.video("out.mp4", "320x180", 1, 0);
    let empty = project_for(&sandbox.recordings(), &video).unwrap().dir;
    let real = project_for(
        &sandbox.recordings(),
        &sandbox.video("clip.mp4", "320x180", 1, 0),
    );
    let real = real.unwrap().dir;
    es_store::exports::remember(&real, &video).unwrap();
    assert_eq!(
        project_for(&sandbox.recordings(), &video).unwrap().dir,
        real
    );
    assert!(empty.join("edit.json").is_file());
}

#[test]
fn a_renamed_or_replaced_export_is_an_ordinary_video() {
    let sandbox = Sandbox::new();
    let (project, export) = exported_from(&sandbox, "out.mp4");
    let renamed = sandbox.path("renamed.mp4");
    fs::rename(&export, &renamed).unwrap();
    let found = project_for(&sandbox.recordings(), &renamed).unwrap();
    assert!(!found.made_it && found.dir != project);

    let other_length = sandbox.video("out.mp4", "320x180", 2, 0);
    let found = project_for(&sandbox.recordings(), &other_length).unwrap();
    assert!(!found.made_it && found.dir != project);

    let (project, export) = exported_from(&sandbox, "touched.mp4");
    let file = fs::File::options().write(true).open(&export).unwrap();
    file.set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    let found = project_for(&sandbox.recordings(), &export).unwrap();
    assert!(!found.made_it && found.dir != project);
}

#[test]
fn an_export_of_a_project_that_is_gone_is_an_ordinary_video() {
    let sandbox = Sandbox::new();
    let (project, export) = exported_from(&sandbox, "out.mp4");
    fs::rename(&project, sandbox.path("trashed.easyshotrec")).unwrap();
    let found = project_for(&sandbox.recordings(), &export).unwrap();
    assert!(!found.made_it);
    assert_eq!(sources_of(&found.dir).unwrap()[0].path, export);
}

#[test]
fn a_projects_folder_is_found_as_itself_also_without_its_video() {
    let sandbox = Sandbox::new();
    let (project, export) = exported_from(&sandbox, "out.mp4");
    let of_the_export = es_project::import(
        &sandbox.recordings(),
        &export,
        es_project::Keep::Link,
        &mut |_, _| std::ops::ControlFlow::Continue(()),
    )
    .unwrap();
    fs::remove_file(sandbox.path("clip.mp4")).unwrap();
    for dir in [project, of_the_export] {
        let found = project_for(&sandbox.recordings(), &dir).unwrap();
        assert_eq!((found.dir, found.made_it), (dir, false));
    }
    assert_eq!(sandbox.projects(), 2);
}
