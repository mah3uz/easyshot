use crate::recording::Recording;
use crate::studio::{Studio, gpu, marker_at};
use es_app::share::flow::BuildPopover;
use es_app::share::{PopoverHost, WindowPopover};
use es_engine::export::{LeftOut, Step};
use es_media::Encoder;
use es_model::studio::{ExportFormat, ExportSettings, ExportSize, FrameRate};
use es_studio_ui::window::{Answer, Place};
use es_studio_ui::{AUTOSAVE_DELAY, Export, ShareRequested, State};
use es_ui::components::SharePopover;
use gpui::{
    AppContext, Context, Empty, IntoElement, Modifiers, Pixels, Point, Render, Window, point, px,
};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn long() -> Recording {
    let video = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=60"];
    Recording::made_of("demo.easyshot", &video)
}

fn open(recording: &Recording) -> Studio {
    let mut studio = Studio::open(recording);
    studio.export(|e, _, cx| e.set_encoders(vec![Encoder::X264, Encoder::SvtAv1], cx));
    studio.key("ctrl-e");
    assert!(studio.export(|e, _, _| e.is_open()));
    studio
}

fn choose(studio: &mut Studio, change: impl FnOnce(&mut ExportSettings)) {
    studio.export(|e, _, cx| {
        let mut settings = e.settings(cx).unwrap();
        change(&mut settings);
        e.set(settings, cx);
    });
}

fn small(settings: &mut ExportSettings) {
    settings.size = ExportSize::P720;
}

/// Longer than the window test's own patience: an encoder has to start.
fn until(studio: &mut Studio, what: &str, done: impl Fn(&Export) -> bool) {
    let start = Instant::now();
    while !studio.export(|e, _, _| done(e)) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn finish(studio: &mut Studio) -> PathBuf {
    until(studio, "the export", |e| e.now().is_none());
    studio.export(|e, _, _| {
        assert_eq!(e.failure(), None);
        e.done().unwrap().path.clone()
    })
}

fn start_long(studio: &mut Studio) {
    choose(studio, |s| s.fps = FrameRate::FPS_60);
    studio.key("enter");
    until(studio, "the first pictures", |e| {
        e.now()
            .is_some_and(|now| now.step == Step::Picture && now.whole > 0.1)
    });
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn leftovers(recording: &Recording) -> Vec<String> {
    let mut names = files(&recording.paths().videos_dir());
    let work = files(&recording.dir.join("cache"));
    names.extend(work.into_iter().filter(|n| n.contains("export")));
    names
}

fn probe(path: &Path, entries: &str) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-count_packets", "-select_streams", "v:0"])
        .args(["-of", "csv=p=0", "-show_entries", entries])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

type Asked = Rc<RefCell<Vec<PathBuf>>>;

pub fn sharing(studio: &mut Studio) -> (WindowPopover, Asked) {
    let host = WindowPopover::default();
    let export = studio.update(|this, _, _| this.export().clone());
    let asked = Asked::default();
    let (given, shown, into) = (host.clone(), host.clone(), asked.clone());
    studio.app.cx.update(|cx| {
        export.update(cx, |e, cx| e.set_share(given, cx));
        let opened = move |_, asked: &ShareRequested, cx: &mut gpui::App| {
            into.borrow_mut().push(asked.0.clone());
            let build: BuildPopover =
                Box::new(|window, cx| cx.new(|cx| SharePopover::new(window, cx)));
            shown.open(None, build, Rc::new(|_| {}), cx).unwrap();
        };
        cx.subscribe(&export, opened).detach();
    });
    (host, asked)
}

#[test]
fn an_export_makes_the_file_that_was_chosen_and_shows_it() {
    needs_gpu!("an_export_makes_the_file_that_was_chosen_and_shows_it");
    let recording = Recording::with_sound();
    let mut studio = open(&recording);
    choose(&mut studio, small);
    studio.export(|e, window, cx| e.set_name("Talk 14.23", window, cx));
    studio.key("enter");
    assert!(!studio.export(|e, _, _| e.is_open()));
    let path = finish(&mut studio);
    assert_eq!(path, recording.paths().videos_dir().join("Talk 14.23.mp4"));
    let entries = "stream=codec_name,width,height,r_frame_rate,nb_read_packets";
    assert_eq!(probe(&path, entries), "h264,1280,720,30/1,60");
    assert!(studio.export(|e, _, _| e.is_open()));
    assert_eq!(leftovers(&recording), ["Talk 14.23.mp4"]);
    studio.end();
}

#[test]
fn a_taken_name_gets_the_next_one_even_when_it_is_taken_during_the_export() {
    needs_gpu!("a_taken_name_gets_the_next_one_even_when_it_is_taken_during_the_export");
    let recording = Recording::new();
    let videos = recording.paths().videos_dir();
    fs::create_dir_all(&videos).unwrap();
    fs::write(videos.join("demo.mp4"), "first").unwrap();
    let mut studio = open(&recording);
    choose(&mut studio, small);
    studio.key("enter");
    until(&mut studio, "the start", |e| {
        e.now().is_none_or(|now| now.step != Step::Sound)
    });
    assert!(studio.export(|e, _, _| e.now().is_some()), "ended too soon");
    fs::write(videos.join("demo-1.mp4"), "second").unwrap();
    assert_eq!(finish(&mut studio), videos.join("demo-2.mp4"));
    let text = |name: &str| fs::read_to_string(videos.join(name)).unwrap();
    assert_eq!(
        (text("demo.mp4"), text("demo-1.mp4")),
        ("first".into(), "second".into())
    );
    studio.end();
}

#[test]
fn an_edit_during_an_export_is_not_in_the_file() {
    needs_gpu!("an_edit_during_an_export_is_not_in_the_file");
    let recording = Recording::new();
    let mut studio = open(&recording);
    choose(&mut studio, small);
    studio.key("enter");
    studio.remove_every_clip();
    assert!(studio.export(|e, _, _| e.now().is_some()), "ended too soon");
    let path = finish(&mut studio);
    assert_eq!(probe(&path, "stream=nb_read_packets"), "60");
    studio.end();
}

#[test]
fn a_cancelled_export_leaves_nothing() {
    needs_gpu!("a_cancelled_export_leaves_nothing");
    let recording = long();
    let mut studio = open(&recording);
    start_long(&mut studio);
    assert!(!leftovers(&recording).is_empty());
    studio.export(|e, _, cx| e.cancel(cx));
    until(&mut studio, "the end", |e| e.now().is_none());
    assert!(studio.export(|e, _, _| e.done().is_none() && e.failure().is_none() && !e.is_open()));
    assert_eq!(leftovers(&recording), [""; 0]);
    studio.end();
}

#[test]
fn closing_during_an_export_asks_and_stopping_leaves_nothing() {
    needs_gpu!("closing_during_an_export_asks_and_stopping_leaves_nothing");
    let recording = long();
    let mut studio = open(&recording);
    start_long(&mut studio);
    studio.update(|this, window, cx| this.close(window, cx));
    assert!(studio.update(|this, _, _| this.is_asking()));
    studio.key("escape");
    assert!(studio.is_open());
    assert!(!studio.update(|this, _, _| this.is_asking()));
    assert!(
        studio.export(|e, _, _| e.now().is_some()),
        "the export went on"
    );

    studio.update(|this, window, cx| this.close(window, cx));
    studio.update(|this, _, cx| this.answer(Answer::StopExport, cx));
    let handle = studio.app.window.into();
    studio.app.until("the window to close", |cx| {
        cx.update_window(handle, |_, _, _| ()).is_err()
    });
    assert_eq!(leftovers(&recording), [""; 0]);
}

#[test]
fn a_window_closes_by_itself_when_the_export_it_asks_about_ends() {
    needs_gpu!("a_window_closes_by_itself_when_the_export_it_asks_about_ends");
    let recording = Recording::new();
    let mut studio = open(&recording);
    choose(&mut studio, small);
    studio.key("enter");
    studio.update(|this, window, cx| this.close(window, cx));
    assert!(
        studio.update(|this, _, _| this.is_asking()),
        "ended too soon"
    );
    let handle = studio.app.window.into();
    studio.app.until("the window to close", |cx| {
        cx.update_window(handle, |_, _, _| ()).is_err()
    });
    assert_eq!(leftovers(&recording), ["demo.mp4"]);
}

#[test]
fn one_visit_is_one_undo_step_and_is_saved() {
    needs_gpu!("one_visit_is_one_undo_step_and_is_saved");
    let recording = Recording::new();
    let mut studio = open(&recording);
    let before = studio.export(|e, _, cx| e.settings(cx)).unwrap();
    choose(&mut studio, small);
    choose(&mut studio, |s| s.fps = FrameRate::FPS_60);
    choose(&mut studio, |s| s.format = ExportFormat::WebmAv1);
    studio.key("escape");
    assert!(!studio.export(|e, _, _| e.is_open()));
    studio.pass(AUTOSAVE_DELAY);
    let saved = recording.on_disk().unwrap().export;
    assert_eq!(
        (saved.size, saved.fps, saved.format),
        (ExportSize::P720, FrameRate::FPS_60, ExportFormat::WebmAv1)
    );

    studio.key("ctrl-e");
    choose(&mut studio, |s| s.format = ExportFormat::Gif);
    studio.key("ctrl-z");
    assert_eq!(studio.export(|e, _, cx| e.settings(cx)).unwrap(), saved);
    studio.key("ctrl-z");
    assert_eq!(studio.export(|e, _, cx| e.settings(cx)).unwrap(), before);
    assert!(studio.session(|s, _| s.undo_step().is_none()));
    studio.end();
}

#[test]
fn a_change_of_settings_never_takes_the_place_of_another_edit() {
    needs_gpu!("a_change_of_settings_never_takes_the_place_of_another_edit");
    let recording = Recording::new();
    let mut studio = open(&recording);
    choose(&mut studio, small);
    studio.mark("between");
    choose(&mut studio, |s| s.fps = FrameRate::FPS_60);
    studio.key("ctrl-z");
    let doc = studio.session(|s, _| s.document().unwrap().clone());
    assert_eq!(doc.markers.len(), 1);
    assert_eq!(doc.export.size, ExportSize::P720);
    studio.end();
}

#[test]
fn a_project_that_is_read_only_is_exported_and_not_changed() {
    needs_gpu!("a_project_that_is_read_only_is_exported_and_not_changed");
    let recording = Recording::new();
    let agent = recording.agent();
    let mut studio = open(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    let saved = studio.export(|e, _, cx| e.settings(cx)).unwrap();
    choose(&mut studio, |s| s.format = ExportFormat::Gif);
    studio.key("enter");
    assert_eq!(finish(&mut studio).extension().unwrap(), "gif");
    assert_eq!(studio.export(|e, _, cx| e.settings(cx)).unwrap(), saved);
    assert!(recording.on_disk().is_none_or(|doc| doc.export == saved));
    studio.end();
    drop(agent);
}

#[test]
fn a_format_without_an_encoder_cannot_be_exported() {
    needs_gpu!("a_format_without_an_encoder_cannot_be_exported");
    let recording = Recording::new();
    let mut studio = open(&recording);
    choose(&mut studio, |s| s.format = ExportFormat::WebmVp9);
    assert!(!studio.export(|e, _, _| e.can_make(ExportFormat::WebmVp9)));
    studio.key("enter");
    assert!(studio.export(|e, _, _| e.is_open() && e.now().is_none()));
    choose(&mut studio, |s| s.format = ExportFormat::WebmAv1);
    assert!(studio.export(|e, _, cx| e.can_start(cx)));
    studio.end();
}

#[test]
fn letters_go_into_the_name_and_not_to_the_video() {
    needs_gpu!("letters_go_into_the_name_and_not_to_the_video");
    let recording = Recording::new();
    let mut studio = open(&recording);
    studio.export(|e, window, cx| {
        e.set_name("", window, cx);
        e.focus_name(window, cx);
    });
    for key in ["l", "j", "s", "space", "k"] {
        studio.type_key(key);
    }
    assert!(!studio.playback(|p, _| p.is_playing()));
    choose(&mut studio, small);
    studio.key("enter");
    let path = finish(&mut studio);
    assert_eq!(path.file_name().unwrap(), "ljs k.mp4");
    studio.end();
}

#[test]
fn an_export_cannot_be_opened_without_clips() {
    needs_gpu!("an_export_cannot_be_opened_without_clips");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    studio.remove_every_clip();
    studio.key("ctrl-e");
    assert!(!studio.export(|e, _, _| e.is_open()));
    studio.end();
}

#[test]
fn what_a_gif_cannot_hold_is_told_after_the_export() {
    needs_gpu!("what_a_gif_cannot_hold_is_told_after_the_export");
    let recording = Recording::new();
    let mut studio = open(&recording);
    studio.mark("a");
    choose(&mut studio, |s| s.format = ExportFormat::Gif);
    studio.key("enter");
    let path = finish(&mut studio);
    assert_eq!(
        probe(&path, "stream=width,height,r_frame_rate"),
        "1280,720,15/1"
    );
    let left_out = studio.export(|e, _, _| e.done().unwrap().left_out.clone());
    assert_eq!(left_out, [LeftOut::ChaptersNotInFormat]);
    studio.end();
}

#[test]
fn the_button_opens_the_panel_and_a_click_on_it_or_outside_closes_it() {
    needs_gpu!("the_button_opens_the_panel_and_a_click_on_it_or_outside_closes_it");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    let (button, outside) = (point(px(1050.), px(19.)), point(px(500.), px(300.)));
    for (at, is_open) in [
        (button, true),
        (button, false),
        (button, true),
        (outside, false),
    ] {
        studio.click(at, Modifiers::default());
        assert_eq!(studio.export(|e, _, _| e.is_open()), is_open);
    }
    studio.end();
}

#[test]
fn enter_exports_and_space_plays_again_after_a_click_in_the_window() {
    needs_gpu!("enter_exports_and_space_plays_again_after_a_click_in_the_window");
    let places: [fn(&mut Studio) -> Point<Pixels>; 4] = [
        |_| point(px(500.), px(300.)),
        |_| point(px(500.), px(19.)),
        |studio| studio.timeline(|t, _| t.place(20)),
        |studio| studio.timeline(|t, _| t.clip_place(20)),
    ];
    for (n, place) in places.into_iter().enumerate() {
        let recording = Recording::new();
        let mut studio = Studio::open(&recording);
        studio.wait_for_lanes();
        let at = place(&mut studio);
        studio.click(at, Modifiers::default());
        studio.key("ctrl-e");
        assert!(studio.export(|e, _, _| e.is_open()), "place {n}");
        studio.key("enter");
        assert!(studio.export(|e, _, _| e.now().is_some()), "place {n}");
        finish(&mut studio);
        studio.key("escape");
        studio.key("space");
        studio.until("playing", |p| p.is_playing());
        studio.end();
    }
}

#[test]
fn an_export_that_fails_says_why_and_keeps_a_closing_window_open() {
    needs_gpu!("an_export_that_fails_says_why_and_keeps_a_closing_window_open");
    let recording = Recording::new();
    let mut studio = open(&recording);
    fs::remove_file(recording.dir.join("screen.mkv")).unwrap();
    studio.key("enter");
    studio.update(|this, window, cx| this.close(window, cx));
    until(&mut studio, "the failure", |e| e.now().is_none());
    assert!(studio.is_open());
    assert!(!studio.update(|this, _, _| this.is_asking()));
    let why = studio.export(|e, _, _| (e.failure().cloned(), e.is_open()));
    let sentence = "screen.mkv is missing. The video needs it at 00:00.00.";
    assert_eq!(why, (Some(sentence.into()), true));
    assert_eq!(leftovers(&recording), [""; 0]);
    studio.end();
}

#[test]
fn chapters_that_youtube_takes_are_copied() {
    needs_gpu!("chapters_that_youtube_takes_are_copied");
    let video = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=32"];
    let recording = Recording::made_of("demo.easyshot", &video);
    let mut studio = open(&recording);
    choose(&mut studio, small);
    studio.apply([marker_at(10., "Middle"), marker_at(21., "End")]);
    studio.key("enter");
    finish(&mut studio);
    studio.export(|e, _, cx| e.copy_chapters(cx));
    let copied = studio.update(|_, _, cx| cx.read_from_clipboard()?.text());
    assert_eq!(copied.unwrap(), "0:00 Start\n0:10 Middle\n0:21 End");
    studio.end();
}

struct Counted(Rc<Cell<usize>>);

impl Render for Counted {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        Empty
    }
}

#[test]
fn progress_leaves_the_panels_alone() {
    needs_gpu!("progress_leaves_the_panels_alone");
    let recording = long();
    let mut studio = open(&recording);
    let drawn = Rc::new(Cell::new(0));
    let count = drawn.clone();
    studio.update(|this, _, cx| {
        let view = cx.new(|_| Counted(count));
        this.fill(Place::Inspector, view, cx);
    });
    start_long(&mut studio);
    studio.pass(Duration::from_secs(1));
    let before = drawn.get();
    assert!(before > 0);
    let mut told = Vec::new();
    while told.len() < 5 {
        let now = studio.export(|e, _, _| e.now()).expect("ended too soon");
        if told.last() != Some(&now) {
            told.push(now);
        }
        studio.pass(Duration::from_millis(5));
    }
    assert_eq!(drawn.get(), before);
    studio.export(|e, _, cx| e.cancel(cx));
    until(&mut studio, "the end", |e| e.now().is_none());
    studio.end();
}

#[test]
fn an_export_is_noted_in_its_project() {
    needs_gpu!("an_export_is_noted_in_its_project");
    let recording = Recording::new();
    let mut studio = open(&recording);
    studio.key("enter");
    let path = finish(&mut studio);
    assert!(es_store::exports::made(&recording.dir, &path));
    studio.end();
}

#[test]
fn an_export_that_cannot_be_noted_is_still_an_export() {
    needs_gpu!("an_export_that_cannot_be_noted_is_still_an_export");
    let recording = Recording::new();
    fs::create_dir(recording.dir.join("exports.json")).unwrap();
    let mut studio = open(&recording);
    studio.key("enter");
    let path = finish(&mut studio);
    assert!(path.is_file());
    assert!(!es_store::exports::made(&recording.dir, &path));
    studio.end();
}

fn exported(studio: &mut Studio) -> PathBuf {
    choose(studio, small);
    studio.key("enter");
    let path = finish(studio);
    studio.pass(Duration::from_secs(1));
    path
}

const SHARE: (f32, f32) = (922., 150.);
const TITLE: (f32, f32) = (820., 230.);

fn press(studio: &mut Studio, (x, y): (f32, f32)) {
    studio.click(point(px(x), px(y)), Modifiers::default());
    studio.pass(Duration::from_secs(1));
}

#[test]
fn share_is_there_only_after_an_export_and_asks_for_the_exported_file() {
    needs_gpu!("share_is_there_only_after_an_export_and_asks_for_the_exported_file");
    let recording = Recording::new();
    let mut studio = open(&recording);
    let (host, asked) = sharing(&mut studio);
    studio.export(|e, _, cx| e.share(cx));
    assert!(asked.borrow().is_empty(), "nothing is exported yet");
    let path = exported(&mut studio);
    press(&mut studio, SHARE);
    assert_eq!(*asked.borrow(), [path]);
    assert!(host.is_open());
    studio.end();
}

#[test]
fn the_share_popover_takes_presses_and_escape_closes_it_before_the_panel() {
    needs_gpu!("the_share_popover_takes_presses_and_escape_closes_it_before_the_panel");
    let recording = Recording::new();
    let mut studio = open(&recording);
    let (host, _asked) = sharing(&mut studio);
    exported(&mut studio);
    press(&mut studio, SHARE);
    press(&mut studio, TITLE);
    assert!(host.is_open(), "a press in the popover");
    assert!(studio.export(|e, _, _| e.is_open()));
    studio.key("escape");
    studio.pass(Duration::from_secs(1));
    assert!(!host.is_open());
    assert!(studio.export(|e, _, _| e.is_open()), "the panel stays");
    studio.key("escape");
    assert!(!studio.export(|e, _, _| e.is_open()));
    studio.end();
}

#[test]
fn a_press_outside_closes_the_share_popover_and_export_again_leaves_none() {
    needs_gpu!("a_press_outside_closes_the_share_popover_and_export_again_leaves_none");
    let recording = Recording::new();
    let mut studio = open(&recording);
    let (host, _asked) = sharing(&mut studio);
    exported(&mut studio);
    press(&mut studio, SHARE);
    press(&mut studio, (400., 300.));
    assert!(!host.is_open());
    press(&mut studio, SHARE);
    studio.export(|e, window, cx| e.choose_again(window, cx));
    assert!(!host.is_open());
    studio.end();
}
