use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_engine::player::Shown;
use es_protocol::CATALOGUE;
use es_studio_ui::keys::{Command, EXTRAS, Run, bind, bindings, command_for};
use es_studio_ui::playback::{Playback, SOUND_DELAY, SoundState};
use es_studio_ui::window::{Answer, Fix, Place};
use es_studio_ui::{AUTOSAVE_DELAY, SaveState, State};
use es_ui::components::tooltip::with_key;
use es_ui::tokens::ThemeMode;
use gpui::{AppContext, Context, Empty, IntoElement, Render, RenderImage, Window, px};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn frame(studio: &mut Studio) -> i64 {
    studio.playback(|p, _| p.frame())
}

#[test]
fn keys_move_and_play_the_video() {
    needs_gpu!("keys_move_and_play_the_video");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    let last = studio.playback(|p, _| p.frames()) - 1;
    let second = studio.playback(|p, cx| {
        let seconds = p.length(cx).to_seconds();
        (p.frames() as f64 / seconds).round() as i64
    });
    for (key, expected) in [
        ("right", 1),
        ("right", 2),
        ("left", 1),
        ("shift-right", 1 + second),
        ("shift-left", 1),
        ("left", 0),
        ("left", 0),
        ("end", last),
        ("right", last),
        ("j", 0),
        ("end", last),
        ("home", 0),
    ] {
        studio.key(key);
        assert_eq!(frame(&mut studio), expected, "after {key}");
    }
    studio.until_shown(0);

    studio.key("space");
    studio.until("playing", |p| p.is_playing() && p.frame() > 2);
    studio.key("l");
    assert_eq!(studio.playback(|p, _| p.speed()), 2);
    studio.key("l");
    studio.key("l");
    assert_eq!(studio.playback(|p, _| p.speed()), 4);
    studio.key("k");
    studio.until("a pause", |p| !p.is_playing());
    studio.end();
}

#[test]
fn keys_undo_redo_and_save() {
    needs_gpu!("keys_undo_redo_and_save");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    let markers = |studio: &mut Studio| studio.session(|s, _| s.document().unwrap().markers.len());
    studio.mark("a");
    studio.key("ctrl-z");
    assert_eq!(markers(&mut studio), 0);
    studio.key("ctrl-shift-z");
    assert_eq!(markers(&mut studio), 1);
    studio.key("ctrl-s");
    assert_eq!(recording.on_disk().unwrap().markers.len(), 1);
    studio.key("ctrl-i");
    assert!(!studio.update(|this, _, _| this.is_open(Place::Inspector)));
    studio.end();
}

#[test]
fn every_command_has_a_key_of_its_own() {
    let known = CATALOGUE
        .iter()
        .filter(|e| command_for(e.id).is_some())
        .count();
    let bound = bindings(&BTreeMap::new());
    let keys: BTreeSet<_> = bound.iter().map(|(key, _)| key).collect();
    assert_eq!(bound.len(), known + EXTRAS.len());
    let on_a_lane = [Command::NextClip, Command::PreviousClip];
    let arrows = bound.iter().filter(|(_, c)| on_a_lane.contains(c)).count();
    assert_eq!(keys.len(), bound.len() - arrows, "{bound:?}");
}

// Only the keys that move about a window are fixed: Settings can change every other one.
#[test]
fn no_key_is_bound_outside_the_catalogue() {
    let fixed: Vec<&str> = EXTRAS.iter().map(|(key, _)| *key).collect();
    let moving = ["escape", "tab", "shift-tab", "right", "left", "down", "up"];
    assert_eq!(fixed[..7], moving);
    assert_eq!(fixed[7..], ["menu", "shift-f10", "enter"]);
    let dead: Vec<&str> = CATALOGUE
        .iter()
        .filter(|e| e.id.starts_with("video-") && command_for(e.id).is_none())
        .map(|e| e.id)
        .collect();
    assert_eq!(dead, ["video-share"], "the trim viewer's");
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if !path.ends_with("src/keys.rs") {
                let code = fs::read_to_string(&path).unwrap();
                let binds = code.contains("KeyBinding::") || code.contains("bind_keys");
                assert!(!binds, "{} binds keys", path.display());
            }
        }
    }
}

#[test]
fn a_second_key_splits_and_fits_and_the_first_is_the_one_named() {
    let bound = bindings(&BTreeMap::new());
    let of = |command| {
        let keys = bound.iter().filter(|(_, c)| *c == command);
        keys.map(|(key, _)| key.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(of(Command::Split), ["c", "ctrl-b"]);
    assert_eq!(of(Command::Fit), ["shift-z", "ctrl-0"]);
}

#[test]
fn a_tooltip_names_the_key_the_user_chose() {
    needs_gpu!("a_tooltip_names_the_key_the_user_chose");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    let chosen = BTreeMap::from([
        ("video-save".to_owned(), "Ctrl+U".to_owned()),
        ("video-snapping".to_owned(), String::new()),
    ]);
    let (save, snapping) = studio.update(|_, _, cx| {
        bind(cx, &chosen);
        let said = |command| with_key("Words", &Run(command), cx);
        (said(Command::Save), said(Command::ToggleSnapping))
    });
    assert_eq!(save, "Words (Ctrl+U)");
    assert_eq!(snapping, "Words");
    studio.end();
}

#[test]
fn letting_go_of_the_position_bar_shows_the_exact_frame() {
    needs_gpu!("letting_go_of_the_position_bar_shows_the_exact_frame");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    let last = studio.playback(|p, _| p.frames()) - 1;
    let from = studio.on_the_bar(0.1);
    studio.press(from);
    for along in [0.2, 0.5, 0.9, 0.6] {
        let to = studio.on_the_bar(along);
        studio.move_to(to, true);
        assert!(studio.playback(|p, _| p.is_dragging()));
    }
    let to = studio.on_the_bar(0.75);
    studio.release(to);
    let expected = (0.75 * last as f64).round() as i64;
    assert!(!studio.playback(|p, _| p.is_dragging()));
    assert_eq!(frame(&mut studio), expected);
    studio.until_shown(expected);

    let beyond = studio.on_the_bar(2.);
    studio.move_to(beyond, false);
    assert_eq!(frame(&mut studio), expected);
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
fn a_hundred_pictures_leave_one_in_memory_and_the_panels_alone() {
    needs_gpu!("a_hundred_pictures_leave_one_in_memory_and_the_panels_alone");
    let recording = Recording::made_of(
        "demo.easyshot",
        &["-f", "lavfi", "-i", "testsrc2=s=320x180:r=60:d=4"],
    );
    let mut studio = Studio::open(&recording);
    let drawn = Rc::new(Cell::new(0));
    let count = drawn.clone();
    studio.update(|this, _, cx| {
        let view = cx.new(|_| Counted(count));
        this.fill(Place::Inspector, view, cx);
    });
    studio.pass(Duration::from_secs(1));

    let mut pictures: Vec<Weak<RenderImage>> = Vec::new();
    let mut ids: Vec<Arc<RenderImage>> = Vec::new();
    studio.key("space");
    studio.until("playing", Playback::is_playing);
    let before = drawn.get();
    assert!(before > 0);
    while pictures.len() < 100 {
        let picture = studio.update(|this, _, cx| this.canvas().read(cx).picture().cloned());
        let picture = picture.unwrap();
        if pictures
            .last()
            .is_none_or(|p| p.as_ptr() != Arc::as_ptr(&picture))
        {
            pictures.push(Arc::downgrade(&picture));
            if ids.len() < 3 {
                ids.push(picture);
            }
        }
        if !studio.playback(|p, _| p.is_playing()) {
            studio.key("space");
        }
        studio.pass(Duration::from_millis(5));
    }
    let redrawn = drawn.get() - before;
    assert!(redrawn < 20, "the inspector was drawn {redrawn} times");
    studio.key("k");
    studio.until("a pause", |p| !p.is_playing());
    let kept = studio.update(|_, window, _| {
        let on_gpu = |image: &&Arc<RenderImage>| window.has_image_atlas_entry(image);
        ids.iter().filter(on_gpu).count()
    });
    assert_eq!(kept, 0, "old pictures are still on the GPU");
    ids.clear();
    let alive = pictures.iter().filter(|p| p.strong_count() > 0).count();
    assert!(alive <= 1, "{alive} pictures are in memory");
    studio.end();
}

#[test]
fn a_video_an_agent_edits_can_be_watched() {
    needs_gpu!("a_video_an_agent_edits_can_be_watched");
    let recording = Recording::new();
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    studio.key("right");
    studio.until_shown(1);
    drop(agent);
    studio.update(|this, _, cx| this.fix(Fix::OpenAgain, cx));
    assert_eq!(studio.state(), State::Ready);
    studio.end();
}

#[test]
fn a_missing_movie_opens_once_it_is_back() {
    needs_gpu!("a_missing_movie_opens_once_it_is_back");
    let recording = Recording::new();
    let movie = recording.dir.join("screen.mkv");
    let away = recording.dir.with_extension("away");
    fs::rename(&movie, &away).unwrap();
    let mut studio = Studio::start(&recording, ThemeMode::Dark, 1100., 720.);
    assert!(matches!(studio.state(), State::Failed(_)));
    fs::rename(&away, &movie).unwrap();
    studio.update(|this, _, cx| this.fix(Fix::OpenAgain, cx));
    assert_eq!(studio.state(), State::Ready);
    studio.wait_for_picture();
    studio.end();
}

#[test]
fn deleting_the_last_clip_takes_the_picture_away_and_undo_brings_it_back() {
    needs_gpu!("deleting_the_last_clip_takes_the_picture_away_and_undo_brings_it_back");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    studio.remove_every_clip();
    assert!(!studio.playback(|p, _| p.has_video()));
    let picture = studio.update(|this, _, cx| this.canvas().read(cx).picture().cloned());
    assert!(picture.is_none());
    studio.key("space");
    assert!(!studio.playback(|p, _| p.is_playing()));
    studio.update(|this, _, cx| this.fix(Fix::Undo, cx));
    studio.wait_for_picture();
    studio.end();
}

#[test]
fn saved_edits_close_without_a_question() {
    needs_gpu!("saved_edits_close_without_a_question");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    studio.mark("a");
    studio.update(|this, window, cx| this.close(window, cx));
    assert!(!studio.is_open());
    assert_eq!(recording.on_disk().unwrap().markers.len(), 1);
}

#[test]
fn a_failed_save_is_asked_about_and_cancel_keeps_the_window_working() {
    needs_gpu!("a_failed_save_is_asked_about_and_cancel_keeps_the_window_working");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    recording.allow_writing(false);
    studio.mark("a");
    studio.update(|this, window, cx| this.close(window, cx));
    assert!(studio.update(|this, _, _| this.is_asking()));
    studio.key("right");
    assert_eq!(
        frame(&mut studio),
        0,
        "keys reach the video behind the question"
    );
    studio.key("escape");
    assert!(studio.is_open());
    assert!(!studio.update(|this, _, _| this.is_asking()));
    studio.key("right");
    studio.until_shown(1);

    studio.update(|this, window, cx| this.close(window, cx));
    recording.allow_writing(true);
    studio.update(|this, _, cx| this.answer(Answer::SaveAgain, cx));
    assert!(!studio.is_open());
    assert_eq!(recording.on_disk().unwrap().markers.len(), 1);
}

#[test]
fn closing_in_a_conflict_keeps_the_edits_that_were_chosen() {
    needs_gpu!("closing_in_a_conflict_keeps_the_edits_that_were_chosen");
    for (answer, expected) in [(Answer::CloseAnyway, 3), (Answer::KeepMine, 1)] {
        let recording = Recording::new();
        let mut studio = Studio::open(&recording);
        studio.make_conflict(&recording);
        studio.update(|this, window, cx| this.close(window, cx));
        assert!(studio.is_open());
        studio.update(|this, _, cx| this.answer(answer, cx));
        assert!(!studio.is_open());
        assert_eq!(recording.on_disk().unwrap().markers.len(), expected);
    }
}

#[test]
fn a_conflict_is_settled_from_the_window() {
    needs_gpu!("a_conflict_is_settled_from_the_window");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    studio.make_conflict(&recording);
    studio.update(|this, _, cx| this.fix(Fix::KeepMine, cx));
    studio.pass(AUTOSAVE_DELAY);
    let state = studio.session(|s, _| s.save_state().cloned());
    assert_eq!(state, Some(SaveState::Saved));
    assert_eq!(recording.on_disk().unwrap().markers.len(), 1);
    studio.end();
}

#[test]
fn the_sound_waits_for_the_last_change_and_the_picture_does_not_wait_for_it() {
    needs_gpu!("the_sound_waits_for_the_last_change_and_the_picture_does_not_wait_for_it");
    let recording = Recording::with_sound();
    let mut studio = Studio::open(&recording);
    studio.pass(SOUND_DELAY);
    assert_eq!(studio.playback(|p, _| p.sound().clone()), SoundState::Ready);

    studio.mark("a");
    assert_eq!(studio.playback(|p, _| p.sound().clone()), SoundState::Ready);

    studio.remove_every_clip();
    studio.key("ctrl-z");
    studio.pass(SOUND_DELAY / 2);
    let preparing = |p: &Playback| matches!(p.sound(), SoundState::Preparing(_));
    assert!(studio.playback(|p, _| preparing(p)));
    let is_live = |s: &Arc<Shown>| s.exact;
    studio.key("right");
    studio.until("a picture during the wait", |p| {
        p.shown().is_some_and(is_live)
    });
    studio.pass(SOUND_DELAY);
    assert_eq!(studio.playback(|p, _| p.sound().clone()), SoundState::Ready);
    studio.end();
}

#[test]
fn the_timeline_is_resized_by_its_edge() {
    needs_gpu!("the_timeline_is_resized_by_its_edge");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    let height =
        |studio: &mut Studio| studio.update(|this, window, _| this.timeline_height(window));
    let before = height(&mut studio);
    let bar = studio.on_the_bar(0.5);
    let edge = gpui::point(bar.x, px(720.) - before - px(65.));
    studio.press(edge);
    studio.move_to(edge - gpui::point(px(0.), px(40.)), true);
    studio.release(edge - gpui::point(px(0.), px(40.)));
    let after = height(&mut studio);
    assert!(
        (after - before - px(40.)).abs() <= px(2.),
        "{before:?} {after:?}"
    );
    studio.move_to(edge, false);
    assert_eq!(height(&mut studio), after);
    studio.end();
}

#[test]
fn a_closing_window_takes_no_more_edits() {
    needs_gpu!("a_closing_window_takes_no_more_edits");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    studio.mark("a");
    let handle = studio.update(|this, _, cx| this.request_close(cx));
    studio.update(|this, window, cx| this.run(Command::Undo, window, cx));
    drop(handle);
    assert_eq!(recording.on_disk().unwrap().markers.len(), 1);
}
