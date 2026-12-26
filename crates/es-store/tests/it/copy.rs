use es_store::copy::copy_new;
use std::fs;

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("listing")
        .map(|e| {
            e.expect("listing")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_taken_name_is_numbered_and_the_earlier_file_is_kept() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let source = from.path().join("a");
    fs::write(&source, b"new").unwrap();
    fs::write(to.path().join("shot.png"), b"old").unwrap();
    let path = copy_new(&source, to.path(), "shot.png").unwrap();
    assert_eq!(path, to.path().join("shot-1.png"));
    assert_eq!(fs::read(to.path().join("shot.png")).unwrap(), b"old");
    assert_eq!(fs::read(path).unwrap(), b"new");
}

#[test]
fn a_hostile_name_stays_in_the_folder() {
    let root = tempfile::tempdir().unwrap();
    let to = root.path().join("to");
    fs::create_dir(&to).unwrap();
    let source = root.path().join("source");
    fs::write(&source, b"x").unwrap();
    for name in ["../escape.png", "/etc/x.png", "..", ".", "", "a\0b.png"] {
        let path = copy_new(&source, &to, name).unwrap();
        assert_eq!(path.parent(), Some(to.as_path()), "{name:?}");
    }
    assert_eq!(names(root.path()), ["source", "to"]);
}

#[test]
fn a_copy_that_fails_leaves_nothing() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    assert!(copy_new(&from.path().join("gone"), to.path(), "a.png").is_err());
    // A directory opens but cannot be read, so this fails after the temp file exists.
    assert!(copy_new(from.path(), to.path(), "b.png").is_err());
    assert!(names(to.path()).is_empty());
}
