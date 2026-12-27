use es_store::Paths;
use es_store::models::{self, Finish, Part};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

const NAME: &str = "model.bin";
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn part_path(paths: &Paths) -> std::path::PathBuf {
    models::file(paths, NAME).with_extension("bin.part")
}

#[test]
fn only_a_file_with_the_right_hash_takes_the_models_place() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::rooted(root.path());
    paths.ensure_all().unwrap();
    assert!(!paths.speech_models_dir().exists());

    let mut part = Part::open(&paths, NAME).unwrap().unwrap();
    let mode = |path: &std::path::Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&paths.speech_models_dir()), 0o700);
    assert_eq!(mode(&part_path(&paths)), 0o600);
    part.append(b"abd").unwrap();
    assert_eq!(part.finish(ABC, || true).unwrap(), Finish::WrongHash);
    assert_eq!(models::size(&paths, NAME).unwrap(), None);
    assert_eq!(models::part_size(&paths, NAME).unwrap(), None);

    let mut part = Part::open(&paths, NAME).unwrap().unwrap();
    part.append(b"ab").unwrap();
    drop(part);
    let mut part = Part::open(&paths, NAME).unwrap().unwrap();
    assert_eq!(part.size(), 2);
    part.append(b"c").unwrap();
    assert_eq!(part.finish(ABC, || false).unwrap(), Finish::Stopped);
    assert_eq!(models::part_size(&paths, NAME).unwrap(), Some(3));

    let part = Part::open(&paths, NAME).unwrap().unwrap();
    assert_eq!(part.finish(ABC, || true).unwrap(), Finish::Ready);
    assert_eq!(models::size(&paths, NAME).unwrap(), Some(3));
    assert_eq!(models::part_size(&paths, NAME).unwrap(), None);
}

#[test]
fn the_full_check_sees_damage_that_keeps_the_size() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::rooted(root.path());
    assert!(!models::matches(&paths, NAME, ABC).unwrap());
    std::fs::create_dir_all(paths.speech_models_dir()).unwrap();
    std::fs::write(models::file(&paths, NAME), b"abc").unwrap();
    assert!(models::matches(&paths, NAME, ABC).unwrap());
    std::fs::write(models::file(&paths, NAME), b"abd").unwrap();
    assert!(!models::matches(&paths, NAME, ABC).unwrap());
}

#[test]
fn a_part_has_one_holder_in_this_process_and_in_others() {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::rooted(root.path());
    let another_process_gets_it = || {
        Command::new("flock")
            .arg("--nonblock")
            .arg(part_path(&paths))
            .arg("true")
            .status()
            .unwrap()
            .success()
    };
    let mut part = Part::open(&paths, NAME).unwrap().unwrap();
    part.append(b"ab").unwrap();
    assert!(Part::open(&paths, NAME).unwrap().is_none());
    assert!(!another_process_gets_it());
    assert!(!models::remove(&paths, NAME).unwrap());
    assert_eq!(models::part_size(&paths, NAME).unwrap(), Some(2));

    drop(part);
    assert!(another_process_gets_it());
    assert!(models::remove(&paths, NAME).unwrap());
    assert_eq!(models::part_size(&paths, NAME).unwrap(), None);
    assert!(models::remove(&paths, NAME).unwrap());
}
