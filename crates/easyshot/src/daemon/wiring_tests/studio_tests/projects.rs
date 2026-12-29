use super::*;
use crate::daemon::wiring_tests::deck_actions_tests::DirTrash;
use es_app::deck::{DeckAction, DeckItem, Removal};
use es_app::toast::{MemorySink, install_toasts};
use es_shell::gallery::{DesktopFiles, Gallery, Item};

fn gallery(rig: &Rig, cx: &mut TestAppContext) -> Entity<Gallery> {
    open(rig, Route::Home, cx);
    cx.update(|cx| rig.wiring.home().unwrap().read(cx).gallery().clone())
}

fn listed(gallery: &Entity<Gallery>, project: &Path, cx: &mut TestAppContext) -> Option<Item> {
    cx.update(|cx| {
        let shown = gallery.read(cx).shown();
        shown.iter().find(|i| i.file == project).cloned()
    })
}

fn trash(gallery: &Entity<Gallery>, item: &Item, cx: &mut TestAppContext) -> Option<String> {
    cx.update(|cx| gallery.update(cx, |g, cx| g.trash(&[item.id], cx)));
    cx.run_until_parked();
    cx.update(|cx| {
        gallery.update(cx, |g, cx| {
            let error = g.error().map(str::to_owned);
            g.dismiss_error(cx);
            error
        })
    })
}

#[gpui::test]
fn the_gallery_lists_a_studio_project_opens_it_and_trashes_it_only_when_closed(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let bin = tempfile::tempdir().unwrap();
    let rig = rig_files(cx, None, DirTrash::new(bin.path()));
    let gallery = gallery(&rig, cx);
    let clip = video(&rig, "clip.mp4");
    let view = studio(&clip, &rig, cx);
    let project = project_of(&view, &rig, cx);
    let item = listed(&gallery, &project, cx).expect("listed as soon as it is made");
    assert_eq!(item.duration_secs, Some(1.));
    edit(&view, cx);
    let refused = trash(&gallery, &item, cx).expect("a reason");
    assert!(refused.ends_with("Close it there first."), "{refused}");
    drop(view);
    let key = WindowKey::Path(project.clone());
    cx.update(|cx| rig.wiring.windows.close(WindowKind::Studio, &key, cx));
    cx.run_until_parked();
    assert_eq!(markers(&project), 1);

    let moved = rig.dir.path().join("moved.mp4");
    std::fs::rename(&clip, &moved).unwrap();
    cx.update(|cx| gallery.update(cx, |g, cx| g.activate(item.id, cx)));
    cx.run_until_parked();
    let view = cx.update(|_| rig.wiring.studios.views().pop().expect("a Studio window"));
    assert_eq!(projects(&rig), std::slice::from_ref(&project));
    let missing = cx.update(|cx| view.read(cx).sources().read(cx).missing().len());
    assert_eq!(missing, 1, "the Missing bar offers to find the video");
    drop(view);
    let refused = trash(&gallery, &item, cx).expect("a window that holds no lock counts too");
    assert!(refused.ends_with("Close it there first."), "{refused}");
    assert!(quit(&rig, cx));

    assert_eq!(trash(&gallery, &item, cx), None);
    assert!(!project.exists());
    assert!(moved.is_file());
    assert!(listed(&gallery, &project, cx).is_none());
}

const CHILD: &str = "EASYSHOT_TEST_TRASH_CHILD";

/// The desktop's Trash is found through the environment, so this runs again with one of its own.
#[test]
fn a_linked_original_survives_the_studio_projects_trash_and_its_emptying() {
    let Some(root) = std::env::var_os(CHILD).map(PathBuf::from) else {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let name = std::thread::current().name().unwrap().to_owned();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture"])
            .env(CHILD, &root)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HOME", &root)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(
            root.join("clip.mp4").is_file(),
            "the inner run did its work"
        );
        return;
    };
    let bin = root.join("data/Trash");
    std::fs::create_dir_all(root.join("data")).unwrap();
    let clip = root.join("clip.mp4");
    let status = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
        .args(["testsrc2=s=320x180:r=30:d=1", "-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status();
    assert!(status.unwrap().success());
    let before = std::fs::read(&clip).unwrap();
    let recordings = root.join("recordings");
    let project = es_project::project_for(&recordings, &clip).unwrap().dir;

    let desktop =
        DesktopFiles::new(es_desktop::dbus::Endpoint::session().on_address("unix:path=/none"));
    desktop.trash(&project).unwrap();
    assert!(!project.exists());
    let trashed = bin.join("files/clip.easyshotrec");
    assert!(trashed.join("edit.json").is_file(), "in its own Trash");
    assert_eq!(std::fs::read(&clip).unwrap(), before);
    std::fs::remove_dir_all(&bin).unwrap();
    assert_eq!(std::fs::read(&clip).unwrap(), before);
}

#[gpui::test]
fn a_recordings_card_opens_its_studio_and_never_takes_the_files(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let bin = tempfile::tempdir().unwrap();
    let trash = DirTrash::new(bin.path());
    let rig = rig_files(cx, None, trash.clone());
    let sink = MemorySink::new();
    let _events = cx.update(|cx| {
        install_toasts(sink.clone(), Arc::new(Silent), cx);
        let surfaces = Rc::new(LayerShellSurfaces::new(Arc::new(NoOutputs), None));
        let pins = Rc::new(es_overlays::pin::Pins::new(surfaces, Rc::new(|_, _| {})));
        crate::daemon::routes::deck_events(
            &rig.deck,
            &rig.history,
            &rig.wiring,
            &pins,
            &rig.paths,
            Rc::new(NoClipboard),
            cx,
        )
    });
    let recording = rig.paths.recordings_dir().join("rec.easyshotrec");
    std::fs::create_dir_all(&recording).unwrap();
    let clip = video(&rig, recording.join("video.mp4").to_str().unwrap());
    let capture = es_model::recording::RecordingCapture {
        video_file: "video.mp4".into(),
        ..Default::default()
    };
    es_store::recording::write(&recording, &capture).unwrap();
    let card = DeckItem {
        id: uuid::Uuid::from_u128(7),
        name: "rec".into(),
        file: clip.clone(),
        thumb: clip.clone(),
        kind: es_model::CaptureKind::Region,
        video: true,
        staged: false,
        status: es_app::deck::ItemStatus::Idle,
        auto_dismiss: true,
        saved: None,
    };
    let id = card.id;
    let show = |cx: &mut TestAppContext| {
        cx.update(|cx| rig.deck.update(cx, |d, cx| d.show(card.clone(), cx)));
    };
    let act = |action, cx: &mut TestAppContext| {
        cx.update(|cx| rig.deck.update(cx, |d, cx| d.act(id, action, cx)));
        cx.run_until_parked();
    };
    show(cx);
    act(DeckAction::OpenStudio, cx);
    assert_eq!(showing::<StudioWindow>(cx), 1);
    let made = projects(&rig);
    assert_eq!(made, std::slice::from_ref(&recording), "no second project");
    let view = cx.update(|_| rig.wiring.studios.views().pop().expect("a Studio window"));
    assert_eq!(project_of(&view, &rig, cx), recording);
    drop(view);
    act(DeckAction::OpenStudio, cx);
    assert_eq!(showing::<StudioWindow>(cx), 1, "the same window");

    let before = std::fs::read(&clip).unwrap();
    let kept = |why: &str| {
        assert_eq!(std::fs::read(&clip).unwrap(), before, "{why}");
        assert_eq!(projects(&rig), made, "{why}");
        assert_eq!(trash.trashed(), Vec::<PathBuf>::new(), "{why}");
    };
    act(DeckAction::Delete, cx);
    assert_eq!(cx.update(|cx| rig.deck.read(cx).len()), 1, "the card stays");
    kept("delete");
    for why in [
        Removal::Dismissed,
        Removal::Expired,
        Removal::Evicted,
        Removal::Cleared,
        Removal::Copied,
        Removal::Saved,
        Removal::Edited,
        Removal::Deleted,
    ] {
        show(cx);
        cx.update(|cx| rig.deck.update(cx, |d, cx| d.remove(id, why, cx)));
        cx.run_until_parked();
        kept(&format!("{why:?}"));
    }

    assert!(quit(&rig, cx));
    show(cx);
    act(DeckAction::OpenStudio, cx);
    assert_eq!(showing::<StudioWindow>(cx), 1, "opens again");
    assert!(quit(&rig, cx));
    act(DeckAction::Dismiss, cx);
    assert_eq!(cx.update(|cx| rig.deck.read(cx).len()), 0);
    kept("closed");
}
