#![allow(clippy::unwrap_used)]

use es_model::studio::*;
use es_store::studio_presets::*;
use es_store::{Error, Paths};
use std::fs;
use tempfile::TempDir;
use uuid::Uuid;

fn paths() -> (TempDir, Paths) {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::rooted(root.path());
    (root, paths)
}

fn look(name: &str, padding: f64) -> StudioPreset {
    let mut look = Look::default();
    look.style.padding = padding;
    StudioPreset {
        id: Uuid::new_v4(),
        name: name.into(),
        content: PresetContent::Look(Box::new(look)),
    }
}

fn names(paths: &Paths) -> Vec<String> {
    let listed = list(paths).unwrap();
    let name = |l: &Listed| match &l.entry {
        Entry::Usable(p) => p.name.clone(),
        Entry::Newer(v) => format!("newer {v}"),
        Entry::Damaged(_) => "damaged".into(),
    };
    listed.iter().skip(1).map(name).collect()
}

#[test]
fn a_preset_is_saved_read_renamed_and_deleted() {
    let (_root, paths) = paths();
    let first = save(&paths, &look("Talks", 0.1)).unwrap();
    let second = save(&paths, &look("talks", 0.2)).unwrap();
    assert_eq!(second.name, "talks 2");
    let export = StudioPreset {
        content: PresetContent::Export(ExportSettings::default()),
        ..look("Talks", 0.0)
    };
    assert_eq!(save(&paths, &export).unwrap().name, "Talks");
    assert_eq!(read(&paths, first.id).unwrap(), first);

    assert_eq!(save(&paths, &first).unwrap().name, "Talks");
    assert_eq!(rename(&paths, second.id, " Demo ").unwrap().name, "Demo");
    delete(&paths, first.id).unwrap();
    delete(&paths, export.id).unwrap();
    assert_eq!(names(&paths), ["Demo"]);
}

#[test]
fn the_built_in_preset_is_listed_and_cannot_be_changed() {
    let (_root, paths) = paths();
    let first = &list(&paths).unwrap()[0];
    assert_eq!(first.entry, Entry::Usable(StudioPreset::built_in()));
    assert_eq!(read(&paths, Uuid::nil()).unwrap(), StudioPreset::built_in());
    let built_in = StudioPreset::built_in();
    assert!(matches!(save(&paths, &built_in), Err(Error::BuiltInPreset)));
    let renamed = rename(&paths, Uuid::nil(), "Mine");
    assert!(matches!(renamed, Err(Error::BuiltInPreset)));
    let deleted = delete(&paths, Uuid::nil());
    assert!(matches!(deleted, Err(Error::BuiltInPreset)));
    assert!(!paths.studio_presets_dir().exists());
}

#[test]
fn a_newer_or_damaged_file_is_listed_as_unusable_and_left_as_it_is() {
    let (_root, paths) = paths();
    let preset = save(&paths, &look("Talks", 0.1)).unwrap();
    let dir = paths.studio_presets_dir();
    let path = |id: Uuid| dir.join(format!("{id}.json"));
    let (newer, broken, wild) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let from_the_future = r#"{"format":"easyshot.studio-preset","version":2,"shape":"new"}"#;
    fs::write(path(newer), from_the_future).unwrap();
    fs::write(path(broken), "{not json").unwrap();
    let out_of_range = fs::read_to_string(path(preset.id))
        .unwrap()
        .replace(&preset.id.to_string(), &wild.to_string())
        .replace("\"padding\": 0.1", "\"padding\": 9.0");
    fs::write(path(wild), &out_of_range).unwrap();

    let mut listed = names(&paths);
    listed.sort();
    assert_eq!(listed, ["Talks", "damaged", "damaged", "newer 2"]);

    let over = StudioPreset {
        id: newer,
        ..preset.clone()
    };
    assert!(matches!(
        save(&paths, &over),
        Err(Error::NewerVersion { version: 2 })
    ));
    assert!(rename(&paths, newer, "x").is_err());
    assert!(delete(&paths, newer).is_err());
    assert!(
        save(
            &paths,
            &StudioPreset {
                id: broken,
                ..preset
            }
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(path(newer)).unwrap(), from_the_future);
    assert_eq!(fs::read_to_string(path(broken)).unwrap(), "{not json");
    delete(&paths, broken).unwrap();
}

#[test]
fn a_default_that_is_gone_falls_back_to_the_built_in_look() {
    let (_root, paths) = paths();
    assert_eq!(default_look(&paths), (Look::default(), None));
    let preset = save(&paths, &look("Talks", 0.2)).unwrap();
    set_default(&paths, Some(preset.id)).unwrap();
    assert_eq!(default_id(&paths).unwrap(), Some(preset.id));
    assert_eq!(default_look(&paths).0.style.padding, 0.2);

    delete(&paths, preset.id).unwrap();
    let gone = (Look::default(), Some(DefaultUnusable(preset.id)));
    assert_eq!(default_look(&paths), gone);

    let export = StudioPreset {
        content: PresetContent::Export(ExportSettings::default()),
        ..look("Small", 0.0)
    };
    save(&paths, &export).unwrap();
    let refused = set_default(&paths, Some(export.id));
    assert!(matches!(refused, Err(Error::NotALook)));
    set_default(&paths, None).unwrap();
    assert_eq!(default_look(&paths), (Look::default(), None));

    let newer = r#"{"format":"easyshot.studio-default","version":2}"#;
    fs::write(paths.studio_default_file(), newer).unwrap();
    assert!(set_default(&paths, None).is_err());
    assert_eq!(
        fs::read_to_string(paths.studio_default_file()).unwrap(),
        newer
    );
}
