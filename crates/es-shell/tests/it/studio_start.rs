#![allow(clippy::unwrap_used, clippy::expect_used)]

use es_app::history::History;
use es_model::{RecordingCapture, RecordingProject};
use es_shell::gallery::DesktopFiles;
use es_shell::home::OpenPicker;
use es_shell::studio_start::{self, StudioStart, StudioStartDeps, StudioStartEvent, WINDOW_SIZE};
use es_store::Paths;
use es_store::recording::{self, IMPORT};
use es_testkit::Headless;
use es_ui::tokens::ThemeMode;
use gpui::{
    AppContext, Entity, ExternalPaths, FileDropEvent, KeyDownEvent, Keystroke, PlatformInput, Task,
    point, px,
};
use gpui_component::Root;
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

fn video(file: &Path, source: &str, secs: f64, old: u64) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i", source])
        .args(["-t", &secs.to_string(), "-r", "5", "-pix_fmt", "yuv420p"])
        .arg(file)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success(), "{source}");
    aged(file, old);
}

fn aged(file: &Path, old: u64) {
    let file = File::options().append(true).open(file).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(old))
        .unwrap();
}

struct Project<'a> {
    name: &'a str,
    recorder: &'a str,
    secs: f64,
    old: u64,
    rev: u64,
    source: Option<&'a Path>,
}

fn project(paths: &Paths, p: &Project) -> PathBuf {
    let dir = paths
        .recordings_dir()
        .join(format!("{}.easyshotrec", p.name));
    std::fs::create_dir_all(&dir).unwrap();
    let named = RecordingProject {
        display_name: p.name.into(),
        ..RecordingProject::default()
    };
    recording::write(&dir, &named).unwrap();
    let capture = RecordingCapture {
        recorder: p.recorder.into(),
        duration_secs: p.secs,
        created_at: time::OffsetDateTime::now_utc() - Duration::from_secs(p.old),
        ..RecordingCapture::default()
    };
    recording::write(&dir, &capture).unwrap();
    let edits = match p.source {
        Some(source) => {
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/formats/edit/v1.json");
            let text = std::fs::read_to_string(fixture).unwrap();
            text.replacen("\"screen.mkv\"", &format!("{source:?}"), 1)
                .replacen("\"rev\": 13", &format!("\"rev\": {}", p.rev), 1)
        }
        None => format!("{{\"rev\": {}}}", p.rev),
    };
    std::fs::write(dir.join("edit.json"), edits).unwrap();
    dir
}

/// Newest first: a recording, an edited one, a saved video, a project made from `holiday.mp4`.
fn some(paths: &Paths) -> [PathBuf; 4] {
    let recorded = |name, source, old, rev| {
        let dir = project(
            paths,
            &Project {
                name,
                recorder: "gsr",
                secs: 75.,
                old,
                rev,
                source: None,
            },
        );
        video(&dir.join("screen.mkv"), source, 0.4, old);
        dir.join("screen.mkv")
    };
    let new = recorded(
        "Onboarding walkthrough",
        "smptehdbars=s=640x360",
        2 * MINUTE,
        0,
    );
    let edited = recorded("Release demo", "testsrc2=s=640x360", 3 * HOUR, 4);
    let saved = paths.videos_dir().join("easyshot_2026-12-26-06-22-54.mp4");
    video(&saved, "mandelbrot=s=640x360", 3., DAY);
    let holiday = paths.videos_dir().join("holiday.mp4");
    video(&holiday, "gradients=s=360x640:seed=4", 1., MINUTE);
    let imported = project(
        paths,
        &Project {
            name: "holiday",
            recorder: IMPORT,
            secs: 12.,
            old: 3 * DAY,
            rev: 0,
            source: Some(&holiday),
        },
    );
    [new, edited, saved, imported]
}

fn many(paths: &Paths) {
    some(paths);
    let long = "Quarterly planning board with every sticky note from the offsite in Wollongong";
    for (name, source, days) in [
        (long, "gradients=s=640x360:c0=teal:c1=navy:seed=7", 5),
        ("写真の編集を最初から最後まで見る", "testsrc=s=640x480", 9),
        ("terminal", "life=s=320x180:mold=10:life_color=lime", 20),
        (
            "wide",
            "gradients=s=1280x360:c0=orange:c1=purple:seed=2",
            40,
        ),
        ("bars", "pal75bars=s=640x360", 60),
        ("colours", "rgbtestsrc=s=640x360", 90),
        ("noise", "yuvtestsrc=s=640x360", 200),
        ("last", "smptebars=s=640x360", 300),
        ("older", "colorspectrum=s=640x360", 310),
    ] {
        let file = paths.videos_dir().join(format!("{name}.mp4"));
        video(&file, source, 2., days * DAY);
    }
    let broken = paths.videos_dir().join("cut short.mp4");
    std::fs::write(&broken, b"not a video").unwrap();
    aged(&broken, 6 * DAY);
}

#[derive(Debug, PartialEq)]
enum Asked {
    Open(PathBuf),
    Record,
}

struct Rig {
    app: Headless<Root>,
    start: Entity<StudioStart>,
    asked: Rc<RefCell<Vec<Asked>>>,
    dir: tempfile::TempDir,
}

struct Setup {
    mode: ThemeMode,
    size: (f32, f32),
    picker: Option<OpenPicker>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            mode: ThemeMode::Dark,
            size: WINDOW_SIZE,
            picker: Some(Rc::new(|_| Task::ready(None))),
        }
    }
}

fn rig<T>(fill: impl FnOnce(&Paths) -> T, setup: Setup) -> (Rig, T) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::rooted(dir.path());
    paths.ensure_all().unwrap();
    std::fs::create_dir_all(paths.videos_dir()).unwrap();
    let filled = fill(&paths);
    let made = Rc::new(RefCell::new(None));
    let sink = made.clone();
    let mut app = Headless::open(
        es_ui::assets::Assets,
        move |cx| {
            es_ui::init(cx);
            es_ui::theme::set_mode(setup.mode, cx);
        },
        setup.size.0,
        setup.size.1,
        move |window, cx| {
            let nowhere = es_desktop::dbus::Endpoint::session().on_address("unix:path=/none");
            let deps = StudioStartDeps {
                history: cx.new(|_| History::open(&paths, 0).unwrap()),
                paths,
                files: Arc::new(DesktopFiles::new(nowhere)),
                open_picker: setup.picker,
            };
            let (root, start) = studio_start::root(deps, window, cx);
            *sink.borrow_mut() = Some(start);
            root
        },
    );
    let start = made.borrow_mut().take().unwrap();
    let asked: Rc<RefCell<Vec<Asked>>> = Rc::default();
    let log = asked.clone();
    app.cx.update(|cx| {
        cx.subscribe(&start, move |_, event: &StudioStartEvent, _| {
            log.borrow_mut().push(match event {
                StudioStartEvent::Open(file) => Asked::Open(file.clone()),
                StudioStartEvent::Record => Asked::Record,
            })
        })
        .detach();
    });
    let mut rig = Rig {
        app,
        start,
        asked,
        dir,
    };
    rig.until("the list", |s| s.recent().is_some());
    rig.draw();
    (rig, filled)
}

impl Rig {
    fn until(&mut self, what: &str, done: impl Fn(&StudioStart) -> bool) {
        let start = self.start.clone();
        self.app.until(what, |cx| done(start.read(cx)));
    }

    fn read<R>(&mut self, f: impl FnOnce(&StudioStart) -> R) -> R {
        let start = self.start.clone();
        self.app.cx.update(|cx| f(start.read(cx)))
    }

    fn dispatch(&mut self, event: PlatformInput) {
        let handle = self.app.window.into();
        self.app
            .cx
            .update_window(handle, |_, window, cx| {
                window.dispatch_event(event, cx);
            })
            .unwrap();
        self.app.settle();
    }

    fn draw(&mut self) {
        let handle = self.app.window.into();
        self.app
            .cx
            .update_window(handle, |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        self.app.settle();
    }

    fn press(&mut self, keys: &'static str) {
        for key in keys.split(' ') {
            self.dispatch(PlatformInput::KeyDown(KeyDownEvent {
                keystroke: Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            }));
            self.dispatch(PlatformInput::KeyUp(gpui::KeyUpEvent {
                keystroke: Keystroke::parse(key).unwrap(),
            }));
            self.draw();
        }
    }

    fn is_open(&mut self) -> bool {
        let window = self.app.window.into();
        self.app.cx.update(|cx| cx.windows().contains(&window))
    }

    fn picture(&mut self, name: &str) {
        let handle = self.app.window.into();
        self.app
            .cx
            .update_window(handle, |_, window, _| window.refresh())
            .unwrap();
        let image = self.app.screenshot(&format!("studio-start-{name}"));
        if let Some(dir) = std::env::var_os("EASYSHOT_PICTURES") {
            std::fs::create_dir_all(&dir).unwrap();
            image
                .save(Path::new(&dir).join(format!("{name}.png")))
                .unwrap();
        }
    }
}

#[test]
fn the_latest_videos_are_listed_once_with_their_length_and_a_mark_on_the_edited() {
    let with_a_gif = |paths: &Paths| {
        let files = some(paths);
        std::fs::copy(&files[2], files[2].with_extension("GIF")).unwrap();
        files
    };
    let (mut rig, files) = rig(with_a_gif, Setup::default());
    let listed = rig.read(|s| {
        let recent = s.recent().unwrap();
        let of = |i: &es_shell::gallery::Item| (i.file.clone(), s.is_edited(i));
        recent.iter().map(of).collect::<Vec<_>>()
    });
    let [new, edited, saved, imported] = files;
    assert_eq!(
        listed,
        [
            (new, false),
            (edited, true),
            (saved.clone(), false),
            (imported, false),
        ],
        "newest first, holiday.mp4 only as its project, and no GIF, which cannot be edited"
    );
    rig.until("the length of a saved video", |s| {
        let saved = s.recent().unwrap().iter().find(|i| i.file == saved);
        s.length(saved.unwrap()) == Some(3.)
    });
    rig.until("every picture", |s| s.thumbnails_ready() == 4);
}

#[test]
fn a_recording_made_while_the_window_is_open_comes_first() {
    let (mut rig, files) = rig(some, Setup::default());
    rig.press("right");
    let paths = Paths::rooted(rig.dir.path());
    let made = paths.videos_dir().join("made just now.mp4");
    video(&made, "testsrc=s=320x180", 0.4, 0);
    let window = rig.app.window.into();
    rig.app
        .cx
        .update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    rig.until("the new video", |s| s.recent().unwrap()[0].file == made);
    assert_eq!(rig.read(StudioStart::cursor), 2, "the same card is chosen");
    rig.press("enter");
    assert_eq!(*rig.asked.borrow(), [Asked::Open(files[1].clone())]);
}

#[test]
fn arrows_and_enter_open_a_video_and_one_at_a_time() {
    let (mut rig, files) = rig(some, Setup::default());
    rig.press("right right left enter enter");
    assert_eq!(*rig.asked.borrow(), [Asked::Open(files[1].clone())]);
    assert!(rig.is_open(), "it closes only once the Studio is open");

    let start = rig.start.clone();
    rig.app
        .cx
        .update(|cx| start.update(cx, |s, cx| s.not_opened(cx)));
    rig.press("end enter");
    let last = Asked::Open(files[3].clone());
    assert_eq!(rig.asked.borrow().last(), Some(&last), "after a failure");
}

#[test]
fn ctrl_o_picks_one_file_at_a_time_and_cancelling_opens_nothing() {
    let asked = Rc::new(Cell::new(0));
    let (count, picked) = (asked.clone(), PathBuf::from("/x/clip.mp4"));
    let picker: OpenPicker = Rc::new(move |cx| {
        count.set(count.get() + 1);
        let file = (count.get() == 2).then(|| picked.clone());
        let timer = cx.background_executor().timer(Duration::from_secs(1));
        cx.background_executor().spawn(async move {
            timer.await;
            file
        })
    });
    let setup = Setup {
        picker: Some(picker),
        ..Setup::default()
    };
    let (mut rig, ()) = rig(|_| (), setup);
    rig.press("ctrl-o ctrl-o");
    assert_eq!(asked.get(), 1, "one chooser at a time");
    rig.app.cx.advance_clock(Duration::from_secs(1));
    rig.app.settle();
    assert!(rig.asked.borrow().is_empty());
    rig.press("ctrl-o");
    rig.app.cx.advance_clock(Duration::from_secs(1));
    rig.app.settle();
    assert_eq!(*rig.asked.borrow(), [Asked::Open("/x/clip.mp4".into())]);
}

#[test]
fn with_no_videos_the_keyboard_still_reaches_recording() {
    let (mut rig, ()) = rig(|_| (), Setup::default());
    assert_eq!(rig.read(|s| s.recent().map(<[_]>::len)), Some(0));
    rig.press("down enter");
    assert!(rig.asked.borrow().is_empty());
    rig.press("tab enter");
    assert_eq!(*rig.asked.borrow(), [Asked::Record]);
}

#[test]
fn ctrl_w_and_escape_close_it() {
    for key in ["ctrl-w", "escape"] {
        let (mut rig, ()) = rig(|_| (), Setup::default());
        let handle = rig.app.window.into();
        let event = PlatformInput::KeyDown(KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        let _ = rig.app.cx.update_window(handle, |_, window, cx| {
            window.dispatch_event(event, cx);
        });
        assert!(!rig.is_open(), "{key}");
    }
}

fn drag(rig: &mut Rig, file: &str, let_go: bool) {
    let position = point(px(400.), px(300.));
    let mut paths = ExternalPaths::default();
    paths.0.push(PathBuf::from(file));
    rig.dispatch(PlatformInput::FileDrop(FileDropEvent::Entered {
        position,
        paths,
    }));
    rig.dispatch(PlatformInput::FileDrop(FileDropEvent::Pending { position }));
    if let_go {
        rig.dispatch(PlatformInput::FileDrop(FileDropEvent::Submit { position }));
    }
}

#[test]
fn a_dropped_video_opens() {
    let (mut rig, ()) = rig(|_| (), Setup::default());
    drag(&mut rig, "/x/clip.mp4", true);
    assert_eq!(*rig.asked.borrow(), [Asked::Open("/x/clip.mp4".into())]);
}

fn pictures(mode: ThemeMode, tag: &str) {
    let setup = |size| Setup {
        mode,
        size,
        ..Setup::default()
    };
    let shown = |s: &StudioStart| s.thumbnails_ready() == 13;
    let (mut full, ()) = rig(many, setup(WINDOW_SIZE));
    full.until("the pictures", shown);
    full.picture(&format!("1-recent-{tag}"));
    full.press("right right down");
    full.picture(&format!("2-keyboard-{tag}"));
    let (w, h) = (WINDOW_SIZE.0 * 0.4, WINDOW_SIZE.1 * 0.25);
    full.dispatch(PlatformInput::MouseMove(gpui::MouseMoveEvent {
        position: point(px(w), px(h)),
        ..Default::default()
    }));
    full.picture(&format!("9-hover-{tag}"));
    full.press("end");
    full.picture(&format!("3-scrolled-{tag}"));
    let (mut empty, ()) = rig(|_| (), setup(WINDOW_SIZE));
    empty.picture(&format!("4-empty-{tag}"));
    empty.press("tab");
    empty.picture(&format!("5-empty-focus-{tag}"));
    let (mut over, _) = rig(some, setup(WINDOW_SIZE));
    over.until("the pictures", |s| s.thumbnails_ready() == 4);
    drag(&mut over, "/x/clip.mp4", false);
    over.picture(&format!("6-drop-{tag}"));
    let (mut small, ()) = rig(many, setup(studio_start::MIN_SIZE));
    small.until("the pictures", shown);
    small.picture(&format!("7-smallest-{tag}"));
    let (mut wide, _) = rig(some, setup((1600., 900.)));
    wide.until("the pictures", |s| s.thumbnails_ready() == 4);
    wide.picture(&format!("8-wide-few-{tag}"));
}

#[test]
fn start_window_pictures_dark() {
    pictures(ThemeMode::Dark, "dark");
}

#[test]
fn start_window_pictures_light() {
    pictures(ThemeMode::Light, "light");
}
