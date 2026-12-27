use es_store::exports::{EXPORTS, made, remember};
use std::fs;

#[test]
fn every_file_a_project_made_is_known_and_a_newer_note_is_left_alone() {
    let project = tempfile::tempdir().unwrap();
    let first = project.path().join("first.mp4");
    let second = project.path().join("second.mp4");
    fs::write(&first, "one").unwrap();
    fs::write(&second, "two").unwrap();
    remember(project.path(), &first).unwrap();
    remember(project.path(), &second).unwrap();
    assert!(made(project.path(), &first) && made(project.path(), &second));
    fs::write(&first, "another").unwrap();
    assert!(!made(project.path(), &first));

    let newer = r#"{"format":"easyshot.exports","version":9,"files":[]}"#;
    fs::write(project.path().join(EXPORTS), newer).unwrap();
    assert!(remember(project.path(), &second).is_err());
    assert_eq!(
        fs::read_to_string(project.path().join(EXPORTS)).unwrap(),
        newer
    );
}
