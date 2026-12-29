use super::*;
use es_app::capture_coordinator::CaptureKind;
use es_shell::studio_start::{StudioStart, StudioStartEvent};

fn start_window(rig: &Rig, cx: &mut TestAppContext) -> Entity<StudioStart> {
    open(rig, Route::Studio(None), cx);
    cx.update(|_| rig.wiring.studios.start().expect("the start window"))
}

fn choose(start: &Entity<StudioStart>, file: &Path, cx: &mut TestAppContext) {
    let file = file.to_owned();
    cx.update(|cx| start.update(cx, |_, cx| cx.emit(StudioStartEvent::Open(file))));
    cx.run_until_parked();
}

fn toasts(cx: &mut TestAppContext) -> Arc<MemorySink> {
    let sink = MemorySink::new();
    cx.update(|cx| install_toasts(sink.clone(), Arc::new(Silent), cx));
    sink
}

#[gpui::test]
fn started_again_it_comes_to_the_front_and_an_open_studio_does_not_replace_it(
    cx: &mut TestAppContext,
) {
    let rig = start(cx);
    let view = studio(&video(&rig, "clip.mp4"), &rig, cx);
    drop(view);
    open(&rig, Route::Studio(None), cx);
    assert_eq!(showing::<StudioStart>(cx), 1);
    let window = cx.windows().pop().unwrap();
    open(&rig, Route::Home, cx);
    open(&rig, Route::Studio(None), cx);
    assert_eq!(showing::<StudioStart>(cx), 1, "not a second one");
    assert_eq!(cx.update(|cx| cx.active_window()), Some(window));
    assert_eq!(showing::<StudioWindow>(cx), 1);
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn a_recent_chosen_with_the_keyboard_opens_the_studio_and_closes_the_start_window(
    cx: &mut TestAppContext,
) {
    let rig = start(cx);
    std::fs::create_dir_all(rig.paths.videos_dir()).unwrap();
    let clip = video(
        &rig,
        rig.paths.videos_dir().join("clip.mp4").to_str().unwrap(),
    );
    let start = start_window(&rig, cx);
    assert_eq!(cx.update(|cx| start.read(cx).recent().unwrap().len()), 1);
    drop(start);
    let window = cx.windows().pop().unwrap();
    let mut shown = gpui::VisualTestContext::from_window(window, cx);
    shown.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 1);
    assert_eq!(showing::<StudioStart>(cx), 0);
    let made = projects(&rig);
    assert_eq!(es_project::sources_of(&made[0]).unwrap()[0].path, clip);

    let start = start_window(&rig, cx);
    let listed = cx.update(|cx| start.read(cx).recent().unwrap().to_vec());
    assert_eq!(listed.len(), 1, "the project stands in for its video");
    choose(&start, &listed[0].file, cx);
    assert_eq!(showing::<StudioWindow>(cx), 1, "the same Studio, in front");
    assert_eq!(showing::<StudioStart>(cx), 0);
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn a_video_that_does_not_open_leaves_the_start_window_and_says_so(cx: &mut TestAppContext) {
    let rig = start(cx);
    let sink = toasts(cx);
    let damaged = rig.paths.videos_dir().join("damaged.mp4");
    std::fs::create_dir_all(rig.paths.videos_dir()).unwrap();
    std::fs::write(&damaged, b"\0\0\0\x18ftypmp42 and nothing more").unwrap();
    let start = start_window(&rig, cx);
    for told in 1..3 {
        cx.update(|cx| start.update(cx, |s, cx| s.open(0, cx)));
        cx.run_until_parked();
        assert_eq!(sink.shown().len(), told, "it can be tried again");
    }
    let picture = rig.dir.path().join("a.png");
    png(&picture);
    for (told, file) in [&picture, &rig.dir.path().join("gone.mp4")]
        .into_iter()
        .enumerate()
    {
        choose(&start, file, cx);
        assert_eq!(showing::<StudioStart>(cx), 1, "{file:?}");
        assert_eq!(showing::<StudioWindow>(cx), 0, "{file:?}");
        assert_eq!(sink.shown().len(), told + 3, "{file:?}");
        assert_eq!(
            sink.shown()[told + 2].title,
            "Can’t open this video in the Studio"
        );
    }
    assert_eq!(projects(&rig), Vec::<PathBuf>::new());

    let clip = video(&rig, "clip.mp4");
    choose(&start, &clip, cx);
    assert_eq!(showing::<StudioWindow>(cx), 1, "a good one still opens");
    assert_eq!(showing::<StudioStart>(cx), 0);
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn the_studios_own_file_picker_is_asked(cx: &mut TestAppContext) {
    let rig = start(cx);
    let clip = video(&rig, "picked.mp4");
    let picked = clip.clone();
    let picker: es_shell::home::OpenPicker = Rc::new(move |_| Task::ready(Some(picked.clone())));
    rig.wiring.studios.picker.replace(Some(picker));
    drop(start_window(&rig, cx));
    let window = cx.windows().pop().unwrap();
    let mut shown = gpui::VisualTestContext::from_window(window, cx);
    shown.simulate_keystrokes("ctrl-o");
    cx.run_until_parked();
    assert_eq!(showing::<StudioWindow>(cx), 1);
    assert_eq!(showing::<StudioStart>(cx), 0);
    assert!(quit(&rig, cx));
}

#[gpui::test]
fn record_screen_asks_for_a_recording(cx: &mut TestAppContext) {
    let rig = start(cx);
    let asked: Rc<std::cell::RefCell<Vec<CaptureKind>>> = Rc::default();
    let log = asked.clone();
    let coordinator = rig.dispatcher.coordinator();
    coordinator.set_gate(Rc::new(move |request, _| {
        log.borrow_mut().push(request.kind);
        Err(Error::Unsupported)
    }));
    let start = start_window(&rig, cx);
    cx.update(|cx| start.update(cx, |_, cx| cx.emit(StudioStartEvent::Record)));
    cx.run_until_parked();
    assert_eq!(*asked.borrow(), [CaptureKind::Recording]);
}
