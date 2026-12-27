use es_store::Error;
use es_store::sources::{copy_in, create_project, remove_copy, same_contents};
use std::fs::{self, File};
use std::ops::ControlFlow;
use std::path::Path;

fn count(dir: &Path) -> usize {
    fs::read_dir(dir).expect("listing").count()
}

#[test]
fn two_projects_of_one_name_get_a_folder_each() {
    let dir = tempfile::tempdir().unwrap();
    let first = create_project(dir.path(), "talk").unwrap();
    let second = create_project(dir.path(), "talk").unwrap();
    assert_eq!(first, dir.path().join("talk.easyshotrec"));
    assert_eq!(second, dir.path().join("talk-1.easyshotrec"));
    let hidden = create_project(dir.path(), "..").unwrap();
    assert_eq!(hidden, dir.path().join("video.easyshotrec"));
}

#[test]
fn a_copy_is_whole_or_not_there_and_keeps_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("a.mp4");
    let bytes = vec![7u8; 3 << 20];
    fs::write(&from, &bytes).unwrap();
    let project = create_project(dir.path(), "p").unwrap();

    let mut stop_midway = |done, total| {
        assert_eq!(total, 3 << 20);
        if done > 0 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let cancelled = copy_in(&project, &from, &mut stop_midway);
    assert!(matches!(cancelled, Err(Error::Cancelled)), "{cancelled:?}");
    assert_eq!(count(&project), 0);

    let mut go = |_, _| ControlFlow::Continue(());
    let first = copy_in(&project, &from, &mut go).unwrap();
    let second = copy_in(&project, &from, &mut go).unwrap();
    assert_eq!(first, Path::new("sources/a.mp4"));
    assert_eq!(second, Path::new("sources/a-1.mp4"));
    assert_eq!(fs::read(project.join(&first)).unwrap(), bytes);
    assert_eq!(fs::read(&from).unwrap(), bytes);
    assert!(same_contents(&from, &project.join(&first)).unwrap());
    remove_copy(&project, &second);
    remove_copy(&project, &first);
    assert_eq!(count(&project), 0);
}

#[test]
fn a_file_larger_than_the_free_space_is_refused_before_copying() {
    let dir = tempfile::tempdir().unwrap();
    let project = create_project(dir.path(), "p").unwrap();
    let disk = rustix::fs::statvfs(&project).unwrap();
    let from = dir.path().join("huge.mp4");
    let sparse = File::create(&from).unwrap();
    sparse
        .set_len(disk.f_bavail * disk.f_frsize + (64 << 30))
        .unwrap();
    let mut never = |_, _| -> ControlFlow<()> { panic!("started copying") };
    let refused = copy_in(&project, &from, &mut never);
    assert!(matches!(refused, Err(Error::NoSpace { .. })), "{refused:?}");
    assert_eq!(count(&project), 0);
}
