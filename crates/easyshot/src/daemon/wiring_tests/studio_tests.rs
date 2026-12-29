#[path = "studio_agent_tests.rs"]
mod agent;

use super::*;
use crate::daemon::quit::{Asked, outcome};
use es_app::share::ShareFailure;
use es_shell::gallery::GalleryEvent;
use es_studio::ops::{Batch, MarkerAdd, Moment, Op};
use es_studio_ui::StudioWindow;
use es_studio_ui::window::Answer;
use std::os::unix::fs::PermissionsExt;

mod projects;
mod start;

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

/// Runs the daemon until `done`, for the player and the drawing of a frame, which have threads.
fn until(cx: &mut TestAppContext, what: &str, done: impl Fn(&mut TestAppContext) -> bool) {
    let started = std::time::Instant::now();
    loop {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        assert!(started.elapsed().as_secs() < 30, "no {what}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn frames_of_a_video(rig: &Rig, cx: &mut TestAppContext) -> Option<Entity<es_studio_ui::Frames>> {
    if let Err(error) = es_compose::Compositor::new() {
        eprintln!("skipped: {error}");
        return None;
    }
    let view = studio(&video(rig, "clip.mp4"), rig, cx);
    until(cx, "video", |cx| {
        cx.update(|cx| view.read(cx).playback().read(cx).has_video())
    });
    Some(cx.update(|cx| view.read(cx).frames().clone()))
}

#[gpui::test]
fn a_frame_of_the_studio_is_copied_as_a_picture(cx: &mut TestAppContext) {
    let rig = start(cx);
    let Some(frames) = frames_of_a_video(&rig, cx) else {
        return;
    };
    COPIED.take();
    cx.update(|cx| frames.update(cx, |f, cx| f.copy(cx)));
    until(cx, "copy", |cx| {
        cx.update(|cx| frames.read(cx).said().is_some())
    });
    let said = cx.update(|cx| frames.read(cx).said().cloned());
    assert_eq!(said.as_deref(), Some("Frame copied"));
    let copied = COPIED.take();
    let [ClipItem::Png(png)] = &copied[..] else {
        panic!("{} items", copied.len());
    };
    let picture = image::load_from_memory(png).unwrap();
    assert_eq!((picture.width(), picture.height()), (320, 180));
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn the_compositors_close_request_writes_the_last_edit_and_a_second_opening_has_it(
    cx: &mut TestAppContext,
) {
    let rig = start(cx);
    let clip = video(&rig, "clip.mp4");
    let view = studio(&clip, &rig, cx);
    let project = project_of(&view, &rig, cx);
    edit(&view, cx);
    drop(view);
    let window = cx.windows().pop().expect("the Studio window");
    let mut shown = gpui::VisualTestContext::from_window(window, cx);
    assert!(!shown.simulate_close(), "it closes itself, after saving");
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 0);
    assert_eq!(markers(&project), 1);
    let again = studio(&clip, &rig, cx);
    let shown = cx.update(|cx| {
        let session = again.read(cx).session().read(cx);
        session.document().map(|d| d.markers.len())
    });
    assert_eq!(shown, Some(1));
    drop(again);
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn a_frame_of_the_studio_becomes_a_capture_in_the_image_editor(cx: &mut TestAppContext) {
    let rig = start(cx);
    let Some(frames) = frames_of_a_video(&rig, cx) else {
        return;
    };
    cx.update(|cx| frames.update(cx, |f, cx| f.open_in_editor(cx)));
    until(cx, "editor", |cx| {
        cx.update(|_| rig.wiring.editor_count() == 1)
    });
    let kept = cx.update(|cx| rig.history.read(cx).entries().to_vec());
    let [entry] = &kept[..] else {
        panic!("{} captures", kept.len());
    };
    assert!(entry.file.starts_with(rig.paths.library_dir()));
    assert_eq!(entry.name, "clip 00.00.00");
    assert!(is_open(
        &rig,
        WindowKind::Editor,
        &WindowKey::Path(entry.file.clone()),
        cx
    ));
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn an_exported_video_opens_its_project_and_the_window_says_so(cx: &mut TestAppContext) {
    let rig = start(cx);
    let first = studio(&video(&rig, "clip.mp4"), &rig, cx);
    let project = project_of(&first, &rig, cx);
    assert!(!cx.update(|cx| first.read(cx).says_made_from()));
    drop(first);
    let export = video(&rig, "out.mp4");
    es_store::exports::remember(&project, &export).unwrap();
    press(&export, cx);
    cx.run_until_parked();
    assert_eq!(projects(&rig).len(), 1);
    let views = cx.update(|_| rig.wiring.studios.views());
    assert_eq!(views.len(), 1);
    assert!(cx.update(|cx| views[0].read(cx).says_made_from()));
    edit(&views[0], cx);
    cx.run_until_parked();
    assert!(!cx.update(|cx| views[0].read(cx).says_made_from()));
    drop(views);
    assert!(quit(&rig, cx));
}

/// Never uploads, whatever the flow asks of it.
struct NoTargets;

impl es_app::share::Targets for NoTargets {
    fn open(
        &self,
        _: es_model::ShareMode,
        _: &es_model::ShareCfg,
    ) -> std::result::Result<Box<dyn es_app::share::Target>, ShareFailure> {
        Err(ShareFailure::NotConfigured)
    }
    fn caps(
        &self,
        _: es_model::ShareMode,
        _: &es_model::ShareCfg,
    ) -> std::result::Result<es_app::share::Caps, ShareFailure> {
        Err(ShareFailure::NotConfigured)
    }
    fn test_bucket(&self, _: &es_model::ShareCfg) -> std::result::Result<(), ShareFailure> {
        Err(ShareFailure::NotConfigured)
    }
    fn saved_keys(&self) -> Option<es_app::share::KeyPlace> {
        None
    }
    fn save_keys(
        &self,
        _: &es_model::BucketKeys,
    ) -> std::result::Result<es_app::share::KeyPlace, ShareFailure> {
        Err(ShareFailure::NotConfigured)
    }
    fn remove_keys(&self) -> std::result::Result<(), ShareFailure> {
        Ok(())
    }
}

fn install_sharing(rig: &Rig, cx: &mut TestAppContext) {
    cx.update(|cx| {
        let clipboard: Rc<dyn ClipboardSink> = Rc::new(NoClipboard);
        let shares = cx.new(|cx| {
            es_app::share::Shares::new(
                &rig.paths,
                rig.settings.clone(),
                rig.history.clone(),
                clipboard.clone(),
                Arc::new(NoTargets),
                cx,
            )
        });
        let surfaces = Rc::new(LayerShellSurfaces::new(Arc::new(NoOutputs), None));
        crate::daemon::share::install(
            shares,
            &rig.deck,
            rig.deck_surface.clone(),
            surfaces,
            rig.wiring.clone(),
            clipboard,
            cx,
        );
    });
}

#[gpui::test]
fn share_after_an_export_opens_the_popover_for_that_file_and_says_when_it_is_gone(
    cx: &mut TestAppContext,
) {
    if let Err(error) = es_compose::Compositor::new() {
        eprintln!("skipped: {error}");
        return;
    }
    let rig = start(cx);
    install_sharing(&rig, cx);
    let view = studio(&video(&rig, "clip.mp4"), &rig, cx);
    let export = cx.update(|cx| view.read(cx).export().clone());
    until(cx, "clips", |cx| {
        cx.update(|cx| export.update(cx, |e, cx| e.can_start(cx)))
    });
    cx.update(|cx| export.update(cx, |e, cx| e.start(cx)));
    until(cx, "export", |cx| {
        cx.update(|cx| export.read(cx).now().is_none())
    });
    let file = cx.update(|cx| export.read(cx).done().map(|done| done.path.clone()));
    let file = file.expect("an exported file");

    cx.update(|cx| export.update(cx, |e, cx| e.share(cx)));
    cx.run_until_parked();
    let window = cx.windows().pop().expect("the Studio window");
    let mut shown = gpui::VisualTestContext::from_window(window, cx);
    assert!(cx.update(|cx| crate::daemon::share::popover(cx).is_some()));
    shown.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.update(|cx| crate::daemon::share::popover(cx).is_none()));
    assert!(
        cx.update(|cx| export.read(cx).is_open()),
        "only the popover"
    );

    cx.update(|cx| export.update(cx, |e, cx| e.share(cx)));
    cx.run_until_parked();
    let popover = cx.update(|cx| crate::daemon::share::popover(cx).expect("the popover"));
    std::fs::remove_file(&file).unwrap();
    let ask = es_ui::components::ShareEvent::Share { title: None };
    cx.update(|cx| popover.update(cx, |_, cx| cx.emit(ask)));
    cx.run_until_parked();
    let said = cx.update(|cx| popover.read(cx).view().clone());
    assert_eq!(
        said,
        es_ui::components::ShareView::Failed {
            message: "easyshot couldn’t read the file to share.".into(),
            wait: None,
        }
    );
    drop((view, export, popover));
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn without_sharing_installed_the_studio_asks_for_none(cx: &mut TestAppContext) {
    if let Err(error) = es_compose::Compositor::new() {
        eprintln!("skipped: {error}");
        return;
    }
    let rig = start(cx);
    let view = studio(&video(&rig, "clip.mp4"), &rig, cx);
    let export = cx.update(|cx| view.read(cx).export().clone());
    until(cx, "clips", |cx| {
        cx.update(|cx| export.update(cx, |e, cx| e.can_start(cx)))
    });
    cx.update(|cx| export.update(cx, |e, cx| e.start(cx)));
    until(cx, "export", |cx| {
        cx.update(|cx| export.read(cx).now().is_none())
    });
    let asked = Rc::new(std::cell::Cell::new(false));
    let into = asked.clone();
    cx.update(|cx| {
        cx.subscribe(&export, move |_, _: &es_studio_ui::ShareRequested, _| {
            into.set(true)
        })
        .detach();
        export.update(cx, |e, cx| e.share(cx));
    });
    cx.run_until_parked();
    assert!(!asked.get());
    drop((view, export));
    assert!(quit(&rig, cx));
}
