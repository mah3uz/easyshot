use crate::recording::{Recording, fixture};
use es_model::studio::EditDocument;
use es_project::{Error, HeldBy, open};
use std::fs;

fn next(doc: &EditDocument) -> EditDocument {
    let mut doc = doc.clone();
    doc.rev += 1;
    doc.audio.mono = !doc.audio.mono;
    doc
}

#[test]
fn a_saved_document_is_what_the_next_open_gives() {
    let recording = Recording::new("capture/v2.json", 2);
    let mut project = open(&recording.dir).unwrap();
    let first = project.editor.document().clone();
    project.file.lock(HeldBy::Window).unwrap();
    project.file.save(&first).unwrap();
    let edited = next(&first);
    project.file.save(&edited).unwrap();
    project.file.save(&edited).unwrap();
    assert_eq!(open(&recording.dir).unwrap().editor.document(), &edited);
}

#[test]
fn nothing_is_saved_without_the_lock() {
    let recording = Recording::new("capture/v1.json", 0);
    let mut window = open(&recording.dir).unwrap();
    let mut agent = open(&recording.dir).unwrap();
    let doc = window.editor.document().clone();
    assert!(matches!(window.file.save(&doc), Err(Error::NotLocked)));

    window.file.lock(HeldBy::Window).unwrap();
    let Err(Error::Locked(Some(holder))) = agent.file.lock(HeldBy::Agent) else {
        panic!("two writers at once");
    };
    assert_eq!(holder.by, HeldBy::Window);
    assert!(matches!(agent.file.save(&doc), Err(Error::NotLocked)));
    assert!(!recording.has("edit.json"));

    window.file.unlock();
    assert!(matches!(window.file.save(&doc), Err(Error::NotLocked)));
    agent.file.lock(HeldBy::Agent).unwrap();
}

#[test]
fn a_change_someone_else_saved_is_never_overwritten() {
    let recording = Recording::new("capture/v1.json", 0);
    let mut late = open(&recording.dir).unwrap();
    let doc = late.editor.document().clone();
    let mut quick = open(&recording.dir).unwrap();
    quick.file.lock(HeldBy::Agent).unwrap();
    quick.file.save(&doc).unwrap();
    quick.file.save(&next(&doc)).unwrap();
    quick.file.unlock();

    let saved = recording.text("edit.json");
    late.file.lock(HeldBy::Window).unwrap();
    assert!(matches!(
        late.file.save(&next(&next(&doc))),
        Err(Error::Conflict {
            expected: None,
            on_disk: Some(1),
        })
    ));
    assert_eq!(recording.text("edit.json"), saved);

    let mut late = {
        drop(late);
        open(&recording.dir).unwrap()
    };
    late.file.lock(HeldBy::Window).unwrap();
    let changed = saved.replace("\"rev\": 1,", "\"rev\": 7,");
    assert_ne!(changed, saved);
    recording.put("edit.json", &changed);
    assert!(matches!(
        late.file.save(&next(&next(&doc))),
        Err(Error::Conflict {
            expected: Some(1),
            on_disk: Some(7),
        })
    ));
    assert_eq!(recording.text("edit.json"), changed);

    fs::remove_file(recording.dir.join("edit.json")).unwrap();
    assert!(matches!(
        late.file.save(&next(&next(&doc))),
        Err(Error::Conflict { on_disk: None, .. })
    ));
    assert!(!recording.has("edit.json"));
}

#[test]
fn a_change_that_keeps_its_rev_is_refused_because_no_one_else_would_notice_it() {
    let recording = Recording::new("capture/v1.json", 0);
    let mut project = open(&recording.dir).unwrap();
    let doc = next(project.editor.document());
    project.file.lock(HeldBy::Window).unwrap();
    project.file.save(&doc).unwrap();
    let saved = recording.text("edit.json");
    let mut same_rev = next(&doc);
    same_rev.rev = doc.rev;
    assert!(matches!(
        project.file.save(&same_rev),
        Err(Error::RevNotRaised(1))
    ));
    assert_eq!(recording.text("edit.json"), saved);
}

#[test]
fn a_document_that_fails_its_check_is_not_written() {
    let recording = Recording::new("capture/v1.json", 0);
    let mut project = open(&recording.dir).unwrap();
    let mut doc = next(project.editor.document());
    doc.clips[0].span.end = doc.clips[0].span.start;
    project.file.lock(HeldBy::Window).unwrap();
    assert!(matches!(project.file.save(&doc), Err(Error::Invalid(_))));
    assert!(!recording.has("edit.json"));
}

#[test]
fn a_newer_or_damaged_edit_is_kept_as_it_is() {
    let recording = Recording::new("capture/v1.json", 0);
    let good = fixture("edit/v1.json");
    let unknown_source = good.replace("\"source\": \"src_2\"", "\"source\": \"src_9\"");
    for text in [
        fixture("edit/newer.json"),
        good[..good.len() / 2].to_owned(),
        unknown_source,
    ] {
        let _ = fs::remove_file(recording.dir.join("edit.json"));
        let mut project = open(&recording.dir).unwrap();
        let doc = next(project.editor.document());
        project.file.lock(HeldBy::Window).unwrap();
        recording.put("edit.json", &text);
        let newer = text.contains("\"version\": 99");
        let expected = |e: &Error| match e {
            Error::Newer { file, version } => newer && (*file, *version) == ("edit.json", 99),
            Error::Damaged { file, .. } => !newer && *file == "edit.json",
            _ => false,
        };
        let opened = open(&recording.dir).unwrap_err();
        assert!(expected(&opened), "{opened}");
        assert!(project.file.save(&doc).is_err());
        assert_eq!(recording.text("edit.json"), text);
    }
}

#[test]
fn a_newer_or_damaged_capture_is_not_guessed_at() {
    let recording = Recording::new("capture/v1.json", 0);
    let newer = fixture("capture/v1.json").replace("\"version\": 1", "\"version\": 99");
    recording.put("capture.json", &newer);
    assert!(matches!(
        open(&recording.dir),
        Err(Error::Newer {
            file: "capture.json",
            version: 99,
        })
    ));
    recording.put("capture.json", "{");
    assert!(matches!(
        open(&recording.dir),
        Err(Error::Damaged {
            file: "capture.json",
            ..
        })
    ));
}

#[test]
fn a_folder_removed_while_open_is_not_made_again() {
    let recording = Recording::new("capture/v1.json", 0);
    let mut project = open(&recording.dir).unwrap();
    let doc = project.editor.document().clone();
    project.file.lock(HeldBy::Window).unwrap();
    fs::remove_dir_all(&recording.dir).unwrap();
    assert!(matches!(project.file.save(&doc), Err(Error::Store(_))));
    assert!(!recording.dir.exists());
}
