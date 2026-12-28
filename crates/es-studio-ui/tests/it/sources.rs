use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::BackgroundStyle;
use es_model::studio::EditDocument;
use es_studio::ops::{MusicSet, Op, StyleSet, WatermarkSet};
use es_studio_ui::inspector::Wanted as Choice;
use es_studio_ui::sources::{Sources, Wanted, What};
use es_studio_ui::timeline::Spot;
use es_studio_ui::window::Fix;
use es_studio_ui::{AUTOSAVE_DELAY, ReadOnly, State};
use es_ui::tokens::ThemeMode;
use gpui::{
    App, Context, Entity, ExternalPaths, FileDropEvent, Pixels, PlatformInput, Point, Task, point,
    px,
};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn beside(recording: &Recording, name: &str) -> PathBuf {
    recording.dir.parent().unwrap().join(name)
}

pub fn ffmpeg(args: &[&str], out: &Path) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .arg(out)
        .status()
        .expect("ffmpeg is needed for these tests");
    assert!(status.success());
}

pub fn video(recording: &Recording, name: &str, size: &str, seconds: u32) -> PathBuf {
    let path = beside(recording, name);
    let picture = format!("testsrc=s={size}:r=30:d={seconds}");
    let args = ["-f", "lavfi", "-i", &picture, "-pix_fmt", "yuv420p"];
    ffmpeg(&args, &path);
    path
}

pub fn picture(recording: &Recording, name: &str) -> PathBuf {
    let path = beside(recording, name);
    ffmpeg(
        &["-f", "lavfi", "-i", "color=red:s=64x64", "-frames:v", "1"],
        &path,
    );
    path
}

impl Studio {
    pub fn sources<R>(&mut self, f: impl FnOnce(&mut Sources, &mut Context<Sources>) -> R) -> R {
        self.update(|this, _, cx| this.sources().clone().update(cx, f))
    }

    pub fn until_sources(&mut self, what: &str, done: impl Fn(&Sources, &App) -> bool) {
        let window = self.window.clone();
        self.app
            .until(what, |cx| done(window.read(cx).sources().read(cx), cx));
    }

    pub fn answer_with(&mut self, files: &[PathBuf]) {
        let files = files.to_vec();
        self.sources(|s, _| s.set_chooser(Rc::new(move |_: Wanted, _| Task::ready(files.clone()))));
    }

    pub fn until_added(&mut self) {
        self.until_sources("the videos", |s, _| s.adding().is_none());
    }

    pub fn files(&mut self, event: FileDropEvent) {
        self.send(PlatformInput::FileDrop(event));
    }

    pub fn hold_files(&mut self, position: Point<Pixels>, files: &[PathBuf]) {
        let mut paths = ExternalPaths::default();
        paths.0.extend(files.iter().cloned());
        self.files(FileDropEvent::Entered { position, paths });
        self.files(FileDropEvent::Pending { position });
    }

    pub fn over_the_picture(&mut self) -> Point<Pixels> {
        self.timeline(|t, _| t.place(0)) - point(px(-400.), px(250.))
    }
}

fn document(studio: &mut Studio) -> EditDocument {
    studio.session(|s, _| (**s.document().unwrap()).clone())
}

pub fn clips(studio: &mut Studio) -> Vec<(String, i64)> {
    let doc = document(studio);
    let clips = doc.clips.iter().map(|c| {
        let source = doc.source(c.span.source).unwrap();
        let name = source.path.file_stem().unwrap().to_string_lossy();
        let long = (c.span.end - c.span.start).to_seconds();
        (name.into_owned(), (long * 10.).round() as i64)
    });
    clips.collect()
}

pub fn named(clips: &[(&str, i64)]) -> Vec<(String, i64)> {
    clips.iter().map(|(n, t)| ((*n).to_owned(), *t)).collect()
}

fn in_folder(recording: &Recording) -> BTreeSet<PathBuf> {
    let files = fs::read_dir(&recording.dir).unwrap();
    files.map(|f| f.unwrap().path()).collect()
}

pub fn missing(studio: &mut Studio) -> Vec<What> {
    studio.sources(|s, _| s.missing().iter().map(|m| m.what).collect())
}

pub fn until_missing(studio: &mut Studio, count: usize) {
    studio.until_sources(&format!("{count} missing"), |s, _| {
        s.missing().len() == count
    });
}

fn choose_at_the_end(studio: &mut Studio, files: &[PathBuf]) {
    studio.answer_with(files);
    studio.sources(|s, cx| s.choose_videos(Spot::End, cx));
    studio.until_added();
}

#[test]
fn two_files_come_in_at_the_end_as_one_step_that_is_saved() {
    needs_gpu!("two_files_come_in_at_the_end_as_one_step_that_is_saved");
    let recording = Recording::new();
    let files = [
        video(&recording, "a.mp4", "320x180", 1),
        video(&recording, "b.webm", "160x90", 3),
    ];
    let mut studio = Studio::open(&recording);
    studio.mark("before");
    choose_at_the_end(&mut studio, &files);
    let with_both = named(&[("screen", 20), ("a", 10), ("b", 30)]);
    assert_eq!(clips(&mut studio), with_both);
    let step = studio.session(|s, _| s.undo_step().unwrap().label.clone());
    assert_eq!(step.as_deref(), Some("Add 2 Videos"));
    studio.pass(AUTOSAVE_DELAY);
    studio.app.until("a save", |_| {
        recording
            .on_disk()
            .is_some_and(|doc| doc.sources.len() == 3)
    });

    studio.key("ctrl-z");
    assert_eq!(clips(&mut studio), named(&[("screen", 20)]));
    assert_eq!(document(&mut studio).sources.len(), 1);
    assert_eq!(document(&mut studio).markers.len(), 1);
    studio.key("ctrl-shift-z");
    assert_eq!(clips(&mut studio), with_both);
    studio.pass(AUTOSAVE_DELAY);
    studio.app.until("a save", |_| {
        recording.on_disk().is_some_and(|doc| doc.clips.len() == 3)
    });
    studio.end();
}

#[test]
fn a_file_added_twice_is_one_source() {
    needs_gpu!("a_file_added_twice_is_one_source");
    let recording = Recording::new();
    let file = video(&recording, "a.mp4", "320x180", 1);
    let mut studio = Studio::open(&recording);
    choose_at_the_end(&mut studio, &[file.clone(), file.clone()]);
    choose_at_the_end(&mut studio, &[file]);
    assert_eq!(clips(&mut studio).len(), 4);
    assert_eq!(document(&mut studio).sources.len(), 2);
    studio.end();
}

#[test]
fn the_menu_adds_at_the_playhead_in_the_order_chosen() {
    needs_gpu!("the_menu_adds_at_the_playhead_in_the_order_chosen");
    let recording = Recording::new();
    let files = [
        video(&recording, "a.mp4", "320x180", 1),
        video(&recording, "b.mp4", "320x180", 3),
    ];
    let mut studio = Studio::open(&recording);
    let at = studio.on_the_bar(0.5);
    studio.click(at, Default::default());
    let frame = studio.playback(|p, _| p.frame());
    studio.answer_with(&files);
    studio.update(|this, window, cx| {
        let timeline = this.timeline().clone();
        timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
    });
    for key in ["down", "right", "down", "enter"] {
        studio.key(key);
    }
    studio.until_sources("the videos", |s, _| s.adding().is_none());
    let half = |frames: i64| frames * 10 / 30;
    assert_eq!(
        clips(&mut studio),
        named(&[
            ("screen", half(frame)),
            ("a", 10),
            ("b", 30),
            ("screen", half(60 - frame)),
        ])
    );
    assert_eq!(
        studio.playback(|p, _| p.frame()),
        frame,
        "at the first new clip"
    );
    studio.key("ctrl-z");
    assert_eq!(clips(&mut studio), named(&[("screen", 20)]));
    studio.end();
}

#[test]
fn files_that_are_no_videos_are_refused_by_name_and_the_others_come_in() {
    needs_gpu!("files_that_are_no_videos_are_refused_by_name_and_the_others_come_in");
    let recording = Recording::new();
    let notes = beside(&recording, "notes.txt");
    fs::write(&notes, "not a video at all").unwrap();
    let files = [
        picture(&recording, "red.png"),
        video(&recording, "a.mp4", "320x180", 1),
        notes,
        beside(&recording, "nowhere.mp4"),
        recording.dir.parent().unwrap().to_path_buf(),
        video(&recording, "b.mp4", "320x180", 3),
    ];
    let mut studio = Studio::open(&recording);
    choose_at_the_end(&mut studio, &files);
    assert_eq!(
        clips(&mut studio),
        named(&[("screen", 20), ("a", 10), ("b", 30)])
    );
    let refused = studio.sources(|s, _| s.refused().to_vec());
    assert_eq!(refused.len(), 4, "{refused:?}");
    for (name, words) in ["red.png", "notes.txt", "nowhere.mp4"].iter().zip(&refused) {
        assert!(words.starts_with(name), "{words}");
    }
    studio.sources(|s, cx| s.forget_refused(cx));
    assert!(studio.sources(|s, _| s.refused().is_empty()));
    studio.end();
}

#[test]
fn cancelling_leaves_the_document_and_the_folder_as_they_were() {
    needs_gpu!("cancelling_leaves_the_document_and_the_folder_as_they_were");
    let recording = Recording::new();
    let files = [
        video(&recording, "a.mp4", "320x180", 1),
        video(&recording, "b.mp4", "320x180", 3),
    ];
    let mut studio = Studio::open(&recording);
    studio.mark("before");
    studio.pass(AUTOSAVE_DELAY);
    let (before, folder) = (document(&mut studio), in_folder(&recording));
    studio.update(|this, _, cx| {
        let sources = this.sources().clone();
        let once_one_is_read = |_: &mut _, sources: Entity<Sources>, cx: &mut Context<_>| {
            if sources.read(cx).adding().is_some_and(|a| a.number == 2) {
                sources.update(cx, |s, cx| s.cancel_adding(cx));
            }
        };
        cx.observe(&sources, once_one_is_read).detach();
        sources.update(cx, |s, cx| {
            s.add(files.to_vec(), Spot::End, cx);
            assert_eq!(s.adding().unwrap().name, "a.mp4");
            assert!(s.why_no_more(cx).is_some());
        });
    });
    studio.until_added();
    assert!(studio.sources(|s, cx| s.why_no_more(cx).is_none()));

    // The project file comes back only when the cancelled work has ended.
    studio.mark("after");
    studio.pass(AUTOSAVE_DELAY);
    studio.app.until("a save", |_| {
        recording
            .on_disk()
            .is_some_and(|doc| doc.markers.len() == 2)
    });
    let after = document(&mut studio);
    assert_eq!((after.clips, after.sources), (before.clips, before.sources));
    assert_eq!(in_folder(&recording), folder);
    studio.end();
}

#[test]
fn an_edit_made_while_files_are_read_stays() {
    needs_gpu!("an_edit_made_while_files_are_read_stays");
    let recording = Recording::new();
    let file = video(&recording, "a.mp4", "320x180", 1);
    let mut studio = Studio::open(&recording);
    studio.update(|this, _, cx| {
        this.sources()
            .update(cx, |s, cx| s.add(vec![file], Spot::End, cx));
        let mark = crate::session::mark("meanwhile");
        this.session()
            .update(cx, |s, cx| s.apply(&mark, cx))
            .unwrap();
    });
    studio.until_added();
    assert_eq!(clips(&mut studio).len(), 2);
    assert_eq!(document(&mut studio).markers.len(), 1);
    studio.end();
}

#[test]
fn a_window_that_closes_while_files_are_read_saves_and_goes() {
    needs_gpu!("a_window_that_closes_while_files_are_read_saves_and_goes");
    let recording = Recording::new();
    let file = video(&recording, "a.mp4", "320x180", 1);
    let mut studio = Studio::open(&recording);
    studio.mark("mine");
    studio.update(|this, window, cx| {
        this.sources()
            .update(cx, |s, cx| s.add(vec![file], Spot::End, cx));
        this.close(window, cx);
    });
    for _ in 0..1000 {
        if !studio.is_open() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        studio.app.settle();
    }
    assert!(!studio.is_open());
    let saved = recording.on_disk().unwrap();
    assert_eq!((saved.markers.len(), saved.clips.len()), (1, 1));
    studio.end();
}

#[test]
fn files_land_where_the_line_shows_and_at_the_end_over_the_picture() {
    needs_gpu!("files_land_where_the_line_shows_and_at_the_end_over_the_picture");
    let recording = Recording::new();
    let file = |name| video(&recording, name, "320x180", 1);
    let (a, b, c, d) = (file("a.mp4"), file("b.webm"), file("c.mkv"), file("d.mov"));
    let mut studio = Studio::open(&recording);
    let arriving = |studio: &mut Studio| studio.timeline(|t, cx| t.arriving(cx));
    let drop = |studio: &mut Studio, position, file: PathBuf| {
        studio.hold_files(position, &[file]);
        let line = arriving(studio);
        studio.files(FileDropEvent::Submit { position });
        studio.until_added();
        line
    };
    let late = studio.timeline(|t, _| t.clip_place(50));
    assert_eq!(drop(&mut studio, late, a), Some(60));
    let early = studio.timeline(|t, _| t.clip_place(10));
    assert_eq!(drop(&mut studio, early, b), Some(0));
    let between = studio.timeline(|t, _| t.clip_place(80));
    assert_eq!(drop(&mut studio, between, c), Some(90));
    let picture = studio.over_the_picture();
    assert_eq!(drop(&mut studio, picture, d), None);
    let order: Vec<_> = clips(&mut studio).into_iter().map(|(n, _)| n).collect();
    assert_eq!(order, ["b", "screen", "c", "a", "d"]);

    let over = studio.timeline(|t, _| t.clip_place(50));
    studio.hold_files(over, &[beside(&recording, "a.mp4")]);
    assert!(arriving(&mut studio).is_some());
    studio.files(FileDropEvent::Exited);
    assert_eq!(arriving(&mut studio), None);
    studio.end();
}

#[test]
fn a_held_drag_ends_before_files_come_in() {
    needs_gpu!("a_held_drag_ends_before_files_come_in");
    let recording = Recording::new();
    let file = video(&recording, "a.mp4", "320x180", 1);
    let mut studio = Studio::open(&recording);
    let end = studio.timeline(|t, _| t.clip_place(60)) - point(px(4.), px(0.));
    studio.press(end);
    let to = studio.timeline(|t, _| t.clip_place(30));
    studio.move_to(to, true);
    choose_at_the_end(&mut studio, &[file]);
    studio.move_to(end, true);
    studio.release(end);
    let trimmed = clips(&mut studio);
    assert!(trimmed[0].1 < 15 && trimmed.len() == 2, "{trimmed:?}");
    studio.key("ctrl-z");
    assert_eq!(clips(&mut studio), trimmed[..1]);
    studio.key("ctrl-z");
    assert_eq!(clips(&mut studio), named(&[("screen", 20)]));
    studio.end();
}

fn with_a_second_file(recording: &Recording) -> PathBuf {
    let file = video(recording, "talk.mp4", "320x180", 2);
    let mut studio = Studio::open(recording);
    choose_at_the_end(&mut studio, std::slice::from_ref(&file));
    studio.session(|s, cx| s.save_now(cx));
    studio.app.until("a save", |_| {
        recording
            .on_disk()
            .is_some_and(|doc| doc.sources.len() == 2)
    });
    studio.end();
    file
}

#[test]
fn a_lost_file_is_found_again_and_every_step_gets_it() {
    needs_gpu!("a_lost_file_is_found_again_and_every_step_gets_it");
    let recording = Recording::new();
    let file = with_a_second_file(&recording);
    let moved = beside(&recording, "moved.mp4");
    fs::rename(&file, &moved).unwrap();
    let mut studio = Studio::open(&recording);
    until_missing(&mut studio, 1);
    let id = document(&mut studio).sources[1].id;
    assert_eq!(missing(&mut studio), [What::Source(id)]);
    assert!(studio.timeline(|t, _| t.is_missing(id)));

    studio.mark("a step to undo");
    let short = video(&recording, "short.mp4", "320x180", 1);
    let square = video(&recording, "square.mp4", "180x180", 2);
    for (wrong, why) in [(short, "seconds"), (square, "shape")] {
        studio.answer_with(&[wrong]);
        studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
        studio.until_sources("a refusal", |s, _| {
            s.misfit().is_some_and(|words| words.contains(why))
        });
        assert_eq!(document(&mut studio).sources[1].path, file);
        assert_eq!(studio.state(), State::Ready);
    }

    studio.answer_with(std::slice::from_ref(&moved));
    studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
    until_missing(&mut studio, 0);
    assert_eq!(document(&mut studio).sources[1].path, moved);
    assert!(!studio.timeline(|t, _| t.is_missing(id)));
    studio.key("ctrl-z");
    let undone = document(&mut studio);
    assert_eq!((undone.markers.len(), &undone.sources[1].path), (0, &moved));
    studio.pass(AUTOSAVE_DELAY);
    studio.app.until("a save", |_| {
        recording.on_disk().is_some_and(|doc| doc.rev == undone.rev)
    });
    studio.end();
}

#[test]
fn a_file_that_comes_back_takes_the_bar_away() {
    needs_gpu!("a_file_that_comes_back_takes_the_bar_away");
    let recording = Recording::new();
    let file = with_a_second_file(&recording);
    let away = beside(&recording, "away.mp4");
    fs::rename(&file, &away).unwrap();
    let mut studio = Studio::open(&recording);
    until_missing(&mut studio, 1);
    fs::rename(&away, &file).unwrap();
    studio.sources(|s, cx| s.look(cx));
    until_missing(&mut studio, 0);
    studio.until("the picture", |p| p.shown().is_some_and(|s| s.exact));
    studio.end();
}

#[test]
fn a_project_whose_own_movie_is_lost_opens_once_it_is_found() {
    needs_gpu!("a_project_whose_own_movie_is_lost_opens_once_it_is_found");
    let recording = Recording::new();
    with_a_second_file(&recording);
    let moved = beside(&recording, "moved.mkv");
    fs::rename(recording.dir.join("screen.mkv"), &moved).unwrap();
    let mut studio = Studio::start(&recording, ThemeMode::Dark, 1100., 720.);
    studio.until_sources("the lost movie", |s, _| s.missing().len() == 1);
    assert!(matches!(studio.state(), State::Failed(_)));
    studio.answer_with(&[moved]);
    studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
    until_missing(&mut studio, 0);
    let window = studio.window.clone();
    studio.app.until("an open project", |cx| {
        *window.read(cx).session().read(cx).state() == State::Ready
    });
    assert_eq!(clips(&mut studio), named(&[("moved", 20), ("talk", 20)]));
    studio.wait_for_picture();
    studio.end();
}

#[test]
fn missing_pictures_and_music_are_replaced_or_removed_in_one_step() {
    needs_gpu!("missing_pictures_and_music_are_replaced_or_removed_in_one_step");
    let recording = Recording::new();
    let gone = |name| Some(beside(&recording, name));
    let mut studio = Studio::open(&recording);
    studio.apply([
        Op::from(StyleSet {
            background: gone("beach.png").map(|path| BackgroundStyle::Wallpaper { path }),
            ..StyleSet::default()
        }),
        Op::from(WatermarkSet {
            image: Some(gone("logo.png")),
            ..WatermarkSet::default()
        }),
        Op::from(MusicSet {
            path: Some(gone("song.mp3")),
            volume: None,
            ducking: None,
        }),
    ]);
    until_missing(&mut studio, 3);
    assert_eq!(
        missing(&mut studio),
        [What::Wallpaper, What::Watermark, What::Music]
    );

    let red = picture(&recording, "red.png");
    let chosen = red.clone();
    studio.inspector(|i, _, _| {
        i.set_chooser(Rc::new(move |_, _| Task::ready(Some(chosen.clone()))));
    });
    studio.update(|this, _, cx| this.fix(Fix::ChooseAnother, cx));
    until_missing(&mut studio, 2);
    let background = document(&mut studio).style.background;
    let path = red.canonicalize().unwrap();
    assert_eq!(background, BackgroundStyle::Wallpaper { path });

    studio.update(|this, _, cx| this.fix(Fix::Remove, cx));
    until_missing(&mut studio, 1);
    assert_eq!(document(&mut studio).style.watermark, None);

    let silent = video(&recording, "silent.mp4", "320x180", 1);
    studio.inspector(|i, _, _| {
        i.set_chooser(Rc::new(move |_, _| Task::ready(Some(silent.clone()))));
    });
    studio.update(|this, _, cx| this.fix(Fix::ChooseAnother, cx));
    let window = studio.window.clone();
    studio.app.until("a refusal", |cx| {
        let inspector = window.read(cx).inspector().read(cx);
        inspector.refused(Choice::Music).is_some()
    });
    let song = beside(&recording, "tone.wav");
    ffmpeg(&["-f", "lavfi", "-i", "sine=d=1"], &song);
    let chosen = song.clone();
    studio.inspector(|i, _, _| {
        i.set_chooser(Rc::new(move |_, _| Task::ready(Some(chosen.clone()))));
    });
    studio.update(|this, _, cx| this.fix(Fix::ChooseAnother, cx));
    until_missing(&mut studio, 0);
    assert_eq!(document(&mut studio).audio.music.unwrap().path, song);

    for (count, what) in [(1, What::Music), (2, What::Watermark), (3, What::Wallpaper)] {
        studio.key("ctrl-z");
        until_missing(&mut studio, count);
        assert_eq!(missing(&mut studio)[0], what, "one step each");
    }
    studio.end();
}

#[test]
fn a_read_only_project_takes_no_files_and_says_why() {
    needs_gpu!("a_read_only_project_takes_no_files_and_says_why");
    let recording = Recording::new();
    let file = video(&recording, "a.mp4", "320x180", 1);
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    let State::ReadOnly(why @ ReadOnly::Held(_)) = studio.state() else {
        panic!("{:?}", studio.state());
    };
    let position = studio.timeline(|t, _| t.clip_place(50));
    studio.hold_files(position, std::slice::from_ref(&file));
    assert_eq!(studio.timeline(|t, cx| t.arriving(cx)), None);
    studio.files(FileDropEvent::Submit { position });
    assert!(studio.sources(|s, _| s.adding().is_none()));
    assert_eq!(studio.sources(|s, _| s.refused().to_vec()), [why.message()]);
    assert_eq!(clips(&mut studio), named(&[("screen", 20)]));
    studio.update(|this, window, cx| {
        let timeline = this.timeline().clone();
        timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
        assert!(!timeline.read(cx).has_menu());
    });
    studio.end();
    drop(agent);
}
