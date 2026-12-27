use super::*;
use crate::daemon::quit::{Asked, outcome};
use es_shell::gallery::GalleryEvent;
use es_studio::ops::{Batch, MarkerAdd, Moment, Op};
use es_studio_ui::StudioWindow;
use es_studio_ui::window::Answer;
use std::os::unix::fs::PermissionsExt;

fn video(rig: &Rig, name: &str) -> PathBuf {
    let out = rig.dir.path().join(name);
    let status = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
        .args(["testsrc2=s=320x180:r=30:d=1", "-pix_fmt", "yuv420p"])
        .arg(&out)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success());
    out
}

fn press(video: &Path, cx: &mut TestAppContext) {
    cx.update(|cx| crate::daemon::windows::studio::open(video, cx));
}

fn studio(video: &Path, rig: &Rig, cx: &mut TestAppContext) -> Entity<StudioWindow> {
    press(video, cx);
    cx.run_until_parked();
    cx.update(|_| rig.wiring.studios.views().pop().expect("a Studio window"))
}

fn projects(rig: &Rig) -> Vec<PathBuf> {
    std::fs::read_dir(rig.paths.recordings_dir())
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default()
}

fn project_of(view: &Entity<StudioWindow>, rig: &Rig, cx: &mut TestAppContext) -> PathBuf {
    let name = cx.update(|cx| view.read(cx).session().read(cx).name());
    let found = projects(rig).into_iter().find(|p| {
        p.file_stem()
            .is_some_and(|s| s.to_string_lossy() == name.as_str())
    });
    found.expect("the window's project")
}

fn edit(view: &Entity<StudioWindow>, cx: &mut TestAppContext) {
    let add = MarkerAdd {
        time: Moment {
            source: "src_1"
                .parse::<es_model::studio::SourceId>()
                .unwrap()
                .into(),
            at: es_model::studio::Ticks::ZERO,
        },
        name: "kept".into(),
        r#as: None,
    };
    let batch = Batch::new([Op::from(add)]);
    cx.update(|cx| {
        let session = view.read(cx).session().clone();
        session.update(cx, |s, cx| s.apply(&batch, cx)).unwrap();
    });
}

fn markers(project: &Path) -> usize {
    let file = es_store::edit::read(project).unwrap().unwrap();
    file.document.markers.len()
}

fn quit(rig: &Rig, cx: &mut TestAppContext) -> bool {
    let asked = Asked::default();
    cx.update(|cx| {
        cx.set_global(asked.clone());
        rig.wiring.quit(cx);
    });
    cx.run_until_parked();
    outcome(&asked, None).is_ok()
}

fn start(cx: &mut TestAppContext) -> Rig {
    cx.executor().allow_parking();
    rig(cx)
}

#[gpui::test]
fn the_gallery_opens_the_videos_project_and_a_second_press_focuses_it(cx: &mut TestAppContext) {
    let rig = start(cx);
    let clip = video(&rig, "clip.mp4");
    open(&rig, Route::Home, cx);
    let gallery = cx.update(|cx| rig.wiring.home().unwrap().read(cx).gallery().clone());
    cx.update(|cx| {
        for _ in 0..2 {
            gallery.update(cx, |_, cx| cx.emit(GalleryEvent::OpenStudio(clip.clone())));
        }
    });
    cx.run_until_parked();
    cx.update(|cx| gallery.update(cx, |_, cx| cx.emit(GalleryEvent::OpenStudio(clip.clone()))));
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 1);
    let made = projects(&rig);
    assert_eq!(made.len(), 1);
    assert_eq!(es_project::sources_of(&made[0]).unwrap()[0].path, clip);
    assert!(quit(&rig, cx));
}

#[cfg(feature = "player")]
#[gpui::test]
fn the_trim_viewers_button_opens_its_own_video(cx: &mut TestAppContext) {
    use crate::daemon::recording::ui::on_viewer_event;
    use es_overlays::player::PlayerEvent;
    let rig = start(cx);
    let clip = video(&rig, "viewed.mp4");
    cx.update(|cx| on_viewer_event(&PlayerEvent::OpenStudio, &clip, None, cx));
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 1);
    let made = projects(&rig);
    assert_eq!(es_project::sources_of(&made[0]).unwrap()[0].path, clip);
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn a_video_that_cannot_be_opened_says_so(cx: &mut TestAppContext) {
    let rig = start(cx);
    let sink = MemorySink::new();
    cx.update(|cx| install_toasts(sink.clone(), Arc::new(Silent), cx));
    let gone = rig.dir.path().join("gone.mp4");
    press(&gone, cx);
    press(&gone, cx);
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 0);
    assert_eq!(
        sink.shown().len(),
        1,
        "a second press while opening does nothing"
    );
    assert_eq!(sink.shown()[0].title, "Can’t open this video in the Studio");
}

#[gpui::test]
fn closing_through_the_registry_saves_first(cx: &mut TestAppContext) {
    let rig = start(cx);
    let view = studio(&video(&rig, "clip.mp4"), &rig, cx);
    let project = project_of(&view, &rig, cx);
    edit(&view, cx);
    drop(view);
    let key = WindowKey::Path(project.clone());
    cx.update(|cx| rig.wiring.windows.close(WindowKind::Studio, &key, cx));
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 0);
    assert_eq!(markers(&project), 1);
}

#[gpui::test]
fn quitting_saves_an_open_studio_and_ends(cx: &mut TestAppContext) {
    let rig = start(cx);
    let view = studio(&video(&rig, "clip.mp4"), &rig, cx);
    let project = project_of(&view, &rig, cx);
    edit(&view, cx);
    drop(view);
    assert!(quit(&rig, cx));
    assert_eq!(markers(&project), 1);
    assert_eq!(showing::<StudioWindow>(cx), 0);
}

#[gpui::test]
fn a_quit_refused_by_a_later_window_leaves_no_dead_studio(cx: &mut TestAppContext) {
    let rig = start(cx);
    let first = studio(&video(&rig, "first.mp4"), &rig, cx);
    let second = studio(&video(&rig, "second.mp4"), &rig, cx);
    let project = project_of(&second, &rig, cx);
    edit(&second, cx);
    let writable = |yes| {
        let mode = std::fs::Permissions::from_mode(if yes { 0o700 } else { 0o500 });
        std::fs::set_permissions(&project, mode).unwrap();
    };
    writable(false);
    drop(first);
    assert!(!quit(&rig, cx));
    assert!(cx.update(|cx| second.read(cx).is_asking()));
    cx.update(|cx| second.update(cx, |v, cx| v.answer(Answer::Cancel, cx)));
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 1, "only the one that refused");
    assert_eq!(
        cx.update(|_| rig.wiring.studios.views()),
        std::slice::from_ref(&second)
    );
    writable(true);
    drop(second);
    assert!(quit(&rig, cx));
    assert_eq!(markers(&project), 1);
}
