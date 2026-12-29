use crate::inspector::{last_step, tall, undo_steps};
use crate::inspector_words::say;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, CTRL, NONE, beside, frame, long, on_clip, selected, split};
use crate::timeline_marks::{at_speed, refused};
use crate::timeline_masks::open_add;
use crate::timeline_menus::{on_track, opened, pick};
use crate::timeline_sounds::document;
use crate::timeline_zooms::zoom_over;
use es_studio::TimeMap;
use es_studio::ops::CaptionsEnable;
use es_studio_ui::Item;
use es_studio_ui::inspector::Tab;
use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, Point};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const SENTENCES: [(&str, i64); 3] = [
    ("Hello there everybody.", 500),
    ("This is the second one.", 3000),
    ("And a last one.", 6000),
];

fn talk() -> Recording {
    let recording = long(8);
    let mut said = Vec::new();
    for (sentence, start) in SENTENCES {
        let words = sentence.split(' ').zip(0..);
        said.extend(words.map(|(word, i)| (word, start + i * 300, start + i * 300 + 250)));
    }
    say(&recording, &said);
    recording
}

pub fn show(studio: &mut Studio) {
    let op = CaptionsEnable {
        enabled: true,
        language: None,
    };
    studio.apply([op.into()]);
    settle(studio);
}

pub fn settle(studio: &mut Studio) {
    studio.pass(Duration::from_secs(1));
}

fn shown() -> (Recording, Studio) {
    let recording = talk();
    let mut studio = tall(&recording);
    show(&mut studio);
    (recording, studio)
}

fn said(studio: &mut Studio) -> Vec<String> {
    studio.timeline(|t, _| t.captions().iter().map(|c| c.said.to_string()).collect())
}

fn places(studio: &mut Studio) -> Vec<Range<i64>> {
    studio.timeline(|t, _| t.captions().iter().map(|c| c.frames.clone()).collect())
}

pub fn item(studio: &mut Studio, index: usize) -> Item {
    studio.timeline(|t, _| t.captions()[index].item)
}

pub fn on_caption(studio: &mut Studio, index: usize) -> Point<Pixels> {
    let place = studio.timeline(|t, cx| {
        let caption = &t.captions()[index];
        let middle = (caption.frames.start + caption.frames.end) / 2;
        t.piece_place(caption.item, middle, cx)
    });
    place.unwrap()
}

pub fn double_click(studio: &mut Studio, position: Point<Pixels>) {
    studio.click(position, NONE);
    studio.send(PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    }));
    studio.send(PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 2,
    }));
}

fn typed(studio: &mut Studio) -> Option<String> {
    studio.timeline(|t, cx| Some(t.caption_field()?.read(cx).value().to_string()))
}

fn type_words(studio: &mut Studio, keys: &[&'static str]) {
    for key in keys {
        studio.type_key(key);
    }
}

fn chosen(studio: &mut Studio) -> Option<String> {
    studio.inspector(|i, _, cx| {
        let script = i.script().read(cx);
        let words = script.text().words[script.chosen()?].iter();
        let words: Vec<_> = words.map(|w| w.text.to_string()).collect();
        Some(words.join(" "))
    })
}

fn tracks(studio: &mut Studio) -> Vec<String> {
    let places = studio.timeline(|t, cx| t.track_places(cx));
    places.into_iter().map(|(name, _)| name).collect()
}

fn length(studio: &mut Studio) -> i64 {
    TimeMap::new(&document(studio)).frames()
}

fn has_captions_to_add(studio: &mut Studio) -> bool {
    open_add(studio);
    let has = studio.choices().iter().any(|row| row == "Captions");
    studio.key("escape");
    has
}

#[test]
fn a_track_of_captions_is_there_only_while_they_are_shown() {
    needs_gpu!("a_track_of_captions_is_there_only_while_they_are_shown");
    let recording = talk();
    let mut studio = tall(&recording);
    assert_eq!(tracks(&mut studio), ["Video", "System audio"]);
    assert!(has_captions_to_add(&mut studio));
    open_add(&mut studio);
    studio.pick("Captions");
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Captions);

    show(&mut studio);
    assert_eq!(tracks(&mut studio), ["Captions", "Video", "System audio"]);
    assert_eq!(said(&mut studio), SENTENCES.map(|(said, _)| said));
    assert_eq!(places(&mut studio)[1].start, 90);
    assert!(!has_captions_to_add(&mut studio), "they are there already");

    let track = on_track(&mut studio, "Captions");
    let rows = [
        "Hide Captions",
        "Select All on This Track",
        "Save as Subtitles",
        "Settings",
    ];
    assert_eq!(opened(&mut studio, track), rows);
    pick(&mut studio, track, "Hide Captions");
    assert_eq!(tracks(&mut studio), ["Video", "System audio"]);
    assert_eq!(said(&mut studio).len(), 0);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Hide Captions"));
    studio.key("ctrl-z");
    settle(&mut studio);
    assert_eq!(said(&mut studio).len(), 3);
    studio.end();
}

#[test]
fn a_click_on_a_caption_brings_the_playhead_and_chooses_its_words_in_an_open_tab() {
    needs_gpu!("a_click_on_a_caption_brings_the_playhead_and_chooses_its_words_in_an_open_tab");
    let (_recording, mut studio) = shown();
    let second = on_caption(&mut studio, 1);
    studio.click(second, NONE);
    assert_eq!(selected(&mut studio), [item(&mut studio, 1)]);
    assert_eq!(frame(&mut studio), 90);
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Background);
    assert_eq!(chosen(&mut studio), None, "the tab is closed");

    studio.inspector(|i, _, cx| {
        i.show(Tab::Captions, cx);
        i.show_words(true, cx);
    });
    let last = on_caption(&mut studio, 2);
    studio.click(last, NONE);
    assert_eq!(chosen(&mut studio).as_deref(), Some("And a last one."));
    for key in ["shift-tab", "tab", "left", "menu"] {
        studio.key(key);
    }
    studio.pick("Go To");
    assert_eq!(selected(&mut studio), [item(&mut studio, 1)]);
    assert_eq!(chosen(&mut studio).as_deref(), Some(SENTENCES[1].0));
    assert_eq!(undo_steps(&mut studio), 1, "only that they were shown");
    studio.end();
}

#[test]
fn the_words_of_a_caption_are_edited_on_its_bar_as_one_correction() {
    needs_gpu!("the_words_of_a_caption_are_edited_on_its_bar_as_one_correction");
    let (_recording, mut studio) = shown();
    let first = on_caption(&mut studio, 0);
    double_click(&mut studio, first);
    assert_eq!(typed(&mut studio).as_deref(), Some(SENTENCES[0].0));
    type_words(
        &mut studio,
        &["h", "i", "space", "a", "l", "l", ".", "enter"],
    );
    assert_eq!(typed(&mut studio), None);
    settle(&mut studio);
    assert_eq!(said(&mut studio)[0], "hi all.");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Correct 3 Words"));
    assert_eq!(places(&mut studio)[1].start, 90, "no other one moves");
    studio.key("ctrl-z");
    settle(&mut studio);
    assert_eq!(said(&mut studio)[0], SENTENCES[0].0);

    studio.key("enter");
    assert!(typed(&mut studio).is_some(), "it has the keyboard again");
    type_words(&mut studio, &["n", "o"]);
    studio.key("escape");
    assert_eq!(typed(&mut studio), None);
    settle(&mut studio);
    assert_eq!(said(&mut studio)[0], SENTENCES[0].0);
    assert_eq!(selected(&mut studio), [item(&mut studio, 0)]);

    studio.key("enter");
    type_words(&mut studio, &["y", "e", "s"]);
    let second = on_caption(&mut studio, 1);
    double_click(&mut studio, second);
    assert_eq!(typed(&mut studio).as_deref(), Some(SENTENCES[1].0));
    settle(&mut studio);
    assert_eq!(said(&mut studio)[0], "yes", "the next one keeps it");

    type_words(&mut studio, &["w", "h", "y"]);
    let clip = on_clip(&mut studio, 40);
    studio.click(clip, NONE);
    assert_eq!(typed(&mut studio), None, "and so does a click on a clip");
    settle(&mut studio);
    assert_eq!(said(&mut studio)[1], "why");
    studio.end();
}

#[test]
fn the_words_of_a_narrow_caption_are_edited_in_the_list() {
    needs_gpu!("the_words_of_a_narrow_caption_are_edited_in_the_list");
    let recording = talk();
    let mut studio = Studio::start(&recording, es_ui::tokens::ThemeMode::Dark, 760., 900.);
    studio.wait_for_picture();
    show(&mut studio);
    let second = on_caption(&mut studio, 1);
    double_click(&mut studio, second);
    assert_eq!(typed(&mut studio), None);
    let in_the_list = studio.inspector(|i, _, cx| {
        let field = i.script().read(cx).typing().cloned();
        field.map(|field| field.read(cx).value().to_string())
    });
    assert_eq!(in_the_list.as_deref(), Some(SENTENCES[1].0));
    type_words(&mut studio, &["t", "w", "o", ".", "enter"]);
    settle(&mut studio);
    assert_eq!(said(&mut studio)[1], "two.");
    studio.end();
}

#[test]
fn a_caption_is_cut_from_the_video_with_its_words() {
    needs_gpu!("a_caption_is_cut_from_the_video_with_its_words");
    let (_recording, mut studio) = shown();
    let (whole, before) = (length(&mut studio), places(&mut studio));
    let second = on_caption(&mut studio, 1);
    let rows = ["Go To", "Edit Words", "Settings", "Cut from Video"];
    assert_eq!(opened(&mut studio, second), rows);
    pick(&mut studio, second, "Cut from Video");
    settle(&mut studio);
    assert_eq!(said(&mut studio), [SENTENCES[0].0, SENTENCES[2].0]);
    let gone = whole - length(&mut studio);
    assert!((40..=60).contains(&gone), "{gone} frames");
    assert_eq!(places(&mut studio)[1].start, before[2].start - gone);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Cut from Video"));
    assert_eq!(selected(&mut studio), []);
    studio.key("ctrl-z");
    settle(&mut studio);
    assert_eq!(places(&mut studio), before);

    let first = on_caption(&mut studio, 0);
    studio.click(first, NONE);
    let last = on_caption(&mut studio, 2);
    studio.click(last, CTRL);
    studio.key("delete");
    settle(&mut studio);
    assert_eq!(said(&mut studio), [SENTENCES[1].0]);
    studio.key("ctrl-z");
    settle(&mut studio);
    assert_eq!(places(&mut studio), before, "one step");
    studio.end();
}

#[test]
fn a_caption_and_a_clip_are_deleted_together() {
    needs_gpu!("a_caption_and_a_clip_are_deleted_together");
    let (_recording, mut studio) = shown();
    studio.apply([split(80, 30)]);
    settle(&mut studio);
    let clip = on_clip(&mut studio, 10);
    studio.click(clip, NONE);
    let second = on_caption(&mut studio, 1);
    studio.click(second, CTRL);
    studio.key("delete");
    settle(&mut studio);
    assert_eq!(said(&mut studio), [SENTENCES[2].0]);
    let left = length(&mut studio);
    assert!((100..=120).contains(&left), "{left} frames");
    studio.end();
}

#[test]
fn captions_follow_a_change_of_speed_and_cannot_be_moved() {
    needs_gpu!("captions_follow_a_change_of_speed_and_cannot_be_moved");
    let (_recording, mut studio) = shown();
    let faster = at_speed(&mut studio, 0, 200);
    studio.apply([faster]);
    settle(&mut studio);
    let before = places(&mut studio);
    assert_eq!(before[1].start, 45);
    let steps = undo_steps(&mut studio);
    settle(&mut studio);

    let second = on_caption(&mut studio, 1);
    studio.press(second);
    studio.hold(beside(second, 60.), ALT);
    assert!(!studio.timeline(|t, _| t.is_dragging()));
    let why = refused(&mut studio).unwrap();
    assert!(why.contains("can't be moved"), "{why}");
    studio.release(beside(second, 60.));
    assert_eq!(places(&mut studio), before);
    assert_eq!(undo_steps(&mut studio), steps);
    studio.end();
}

#[test]
fn subtitles_are_saved_from_the_menu_of_the_captions() {
    needs_gpu!("subtitles_are_saved_from_the_menu_of_the_captions");
    let (recording, mut studio) = shown();
    let chosen = recording.dir.with_file_name("talk.srt");
    let to = chosen.clone();
    studio.inspector(|i, _, _| {
        i.set_saver(Rc::new(move |_, _, _| gpui::Task::ready(Some(to.clone()))));
    });
    let track = on_track(&mut studio, "Captions");
    studio.right_click(track);
    for key in ["down", "down", "down", "right", "enter"] {
        studio.key(key);
    }
    let window = studio.window.clone();
    studio.app.until("the file", |cx| {
        let inspector = window.read(cx).inspector().read(cx);
        inspector.captions_said().is_some()
    });
    let written = std::fs::read_to_string(chosen).unwrap();
    assert!(written.contains(SENTENCES[1].0), "{written}");
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Captions);
    studio.end();
}

fn hour() -> Recording {
    let video = "color=c=gray:s=160x90:r=10:d=3600";
    let recording = Recording::made_of("demo.easyshot", &["-f", "lavfi", "-i", video]);
    let starts = (0..1500).map(|i| i * 2400);
    let said = starts.flat_map(|at| [("Some", at), ("more", at + 400), ("words.", at + 800)]);
    say(
        &recording,
        &said
            .map(|(word, at)| (word, at, at + 350))
            .collect::<Vec<_>>(),
    );
    recording
}

#[test]
fn of_the_captions_of_an_hour_only_those_in_view_are_drawn() {
    needs_gpu!("of_the_captions_of_an_hour_only_those_in_view_are_drawn");
    let recording = hour();
    let mut studio = Studio::open(&recording);
    show(&mut studio);
    let drawn = |s: &mut Studio| s.timeline(|t, cx| t.drawn(cx));
    assert_eq!(said(&mut studio).len(), 1500);
    let all = drawn(&mut studio).captions;
    assert!((50..=170).contains(&all), "{all} at once");

    let at = on_clip(&mut studio, 13_000);
    for _ in 0..4 {
        studio.wheel(at, 30., CTRL);
    }
    let near = drawn(&mut studio).captions;
    assert!((1..=20).contains(&near), "{near} up close");
    let first = Instant::now();
    let times = drawn(&mut studio).times;
    for _ in 0..20 {
        studio.wheel(at, -10., NONE);
    }
    eprintln!("20 scrolls of an hour: {:?}", first.elapsed());
    let now = drawn(&mut studio);
    assert!(now.times > times && (1..=20).contains(&now.captions));

    let times = now.times;
    studio.key("space");
    studio.until("playing", |p| p.is_playing());
    studio.pass(Duration::from_millis(500));
    let now = drawn(&mut studio);
    assert!(now.times - times < 5, "playing draws no caption again");
    studio.key("space");
    studio.apply([zoom_over(200..400)]);
    assert_eq!(said(&mut studio).len(), 1500, "a zoom leaves them alone");
    studio.end();
}
