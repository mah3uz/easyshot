#![allow(clippy::unwrap_used)]

use crate::gallery_support::*;
use es_model::{RecordingCapture, RecordingProject};
use es_shell::gallery::{GalleryEvent, Item};
use es_store::edit::{EditLock, HeldBy, LockAttempt};
use es_store::recording::{self, IMPORT};
use es_ui::tokens::ThemeMode;
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

struct Imported {
    rig: Rig,
    project: PathBuf,
    original: PathBuf,
    is_open: Rc<Cell<bool>>,
}

fn unconnected() -> Imported {
    let rig = rig_with(1, 2, ThemeMode::Dark, 1080., 740.);
    let original = rig._dir.path().join("holiday.mp4");
    fs::write(&original, b"the only copy").unwrap();
    let project = rig.paths.recordings_dir().join("holiday.easyshotrec");
    fs::create_dir(&project).unwrap();
    let named = RecordingProject {
        display_name: "holiday".into(),
        ..RecordingProject::default()
    };
    recording::write(&project, &named).unwrap();
    fs::write(project.join("edit.json"), r#"{"rev": 3}"#).unwrap();
    let capture = RecordingCapture {
        video_file: String::new(),
        recorder: IMPORT.into(),
        duration_secs: 12.,
        ..RecordingCapture::default()
    };
    recording::write(&project, &capture).unwrap();
    Imported {
        rig,
        project,
        original,
        is_open: Rc::default(),
    }
}

fn imported() -> Imported {
    let mut made = unconnected();
    let is_open = made.is_open.clone();
    made.rig
        .update(|g, cx| g.connect_studio(Rc::new(move |_, _| is_open.get()), cx));
    made
}

impl Imported {
    fn item(&mut self) -> Option<Item> {
        let project = self.project.clone();
        self.rig
            .read(|g| g.shown().iter().find(|i| i.file == project).cloned())
    }

    fn lock(&self, by: HeldBy) -> EditLock {
        match EditLock::take(&self.project, by).unwrap() {
            LockAttempt::Taken(lock) => lock,
            held => panic!("{held:?}"),
        }
    }

    fn error(&mut self) -> String {
        self.rig
            .read(|g| g.error().map(str::to_owned))
            .unwrap_or_default()
    }

    fn assert_stays(&mut self, why: &str) {
        let id = self.item().unwrap().id;
        self.rig.update(|g, cx| g.trash(&[id], cx));
        let gallery = self.rig.gallery.clone();
        self.rig
            .app
            .until("the refusal", |cx| gallery.read(cx).error().is_some());
        assert_eq!(
            self.error(),
            format!("Couldn’t move 1 item to the Trash. {why}")
        );
        assert!(self.project.join("edit.json").exists());
        assert!(self.rig.files.trashed.lock().unwrap().is_empty());
        self.rig.update(|g, cx| g.dismiss_error(cx));
    }
}

#[test]
fn a_project_from_another_video_is_listed_only_with_the_studio() {
    let mut without = unconnected();
    assert!(without.item().is_none());
    assert_eq!(without.rig.read(|g| g.shown().len()), 3);

    let mut with = imported();
    let item = with.item().unwrap();
    assert_eq!(item.file_name(), "holiday", "no folder ending");
    assert_eq!(item.duration_secs, Some(12.));
    let gallery = with.rig.gallery.clone();
    with.rig
        .app
        .until("the Edited mark", |cx| gallery.read(cx).is_edited(item.id));
    fs::remove_file(&with.original).unwrap();
    with.rig.update(|g, cx| g.refresh(cx));
    assert!(with.item().is_some(), "it can still be opened and deleted");
}

#[test]
fn opening_it_opens_the_studio_and_copying_it_says_why_not() {
    let mut made = imported();
    let item = made.item().unwrap();
    let seen: Rc<RefCell<Vec<GalleryEvent>>> = Rc::default();
    let (sink, gallery) = (seen.clone(), made.rig.gallery.clone());
    made.rig.app.cx.update(|cx| {
        cx.subscribe(&gallery, move |_, e: &GalleryEvent, _| {
            sink.borrow_mut().push(e.clone())
        })
        .detach();
    });
    made.rig.update(|g, cx| g.activate(item.id, cx));
    let opened = GalleryEvent::OpenStudio(made.project.clone());
    assert_eq!(*seen.borrow(), std::slice::from_ref(&opened));

    made.rig.update(|g, cx| g.select(Some(item.id), cx));
    made.rig.update(|g, cx| g.copy_selected(cx));
    made.rig.update(|g, cx| g.save_selected(cx));
    assert_eq!(*seen.borrow(), [opened]);
    assert!(made.error().starts_with("A Studio project is not a video"));
}

#[test]
fn the_trash_takes_its_folder_and_never_the_linked_video_and_undo_brings_it_back() {
    let mut made = imported();
    let item = made.item().unwrap();
    drop(made.lock(HeldBy::Window));
    made.rig.trash(&[item.id]);
    assert_eq!(
        *made.rig.files.trashed.lock().unwrap(),
        std::slice::from_ref(&made.project)
    );
    assert!(!made.project.exists());
    assert_eq!(fs::read(&made.original).unwrap(), b"the only copy");

    let undo = made
        .rig
        .read(|g| g.toast().cloned())
        .and_then(|t| t.undo)
        .unwrap();
    made.rig.app.cx.update(|cx| undo.1.run(cx));
    let gallery = made.rig.gallery.clone();
    made.rig.app.until("the project is back", |cx| {
        gallery.read(cx).shown().iter().any(|i| i.id == item.id)
    });
    assert!(made.project.join("edit.json").exists());
    assert_eq!(fs::read(&made.original).unwrap(), b"the only copy");
}

#[test]
fn a_project_that_is_open_or_being_edited_cannot_go_to_the_trash() {
    let mut made = imported();
    made.is_open.set(true);
    made.assert_stays("It is open in the Studio. Close it there first.");
    made.is_open.set(false);

    let lock = made.lock(HeldBy::Window);
    made.assert_stays("It is open in the Studio. Close it there first.");
    drop(lock);
    let lock = made.lock(HeldBy::Agent);
    made.assert_stays("An agent is editing it. Try again when the agent is done.");
    drop(lock);

    let id = made.item().unwrap().id;
    made.rig.trash(&[id]);
    assert!(!made.project.exists());
}
