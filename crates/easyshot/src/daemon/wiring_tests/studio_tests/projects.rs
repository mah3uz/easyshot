use super::*;
use crate::daemon::wiring_tests::deck_actions_tests::DirTrash;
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
