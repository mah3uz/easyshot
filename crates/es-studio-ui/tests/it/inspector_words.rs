use crate::inspector::{last_step, undo_steps};
use crate::inspector_captions::transcript;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::studio::{
    IdCounter, SourceTranscript, Ticks, Transcript, TranscriptSegment, TranscriptWord,
};
use es_store::edit::{EditLock, HeldBy, LockAttempt};
use es_studio::ops::ClipAdd;
use es_studio_ui::inspector::{Script, Tab};
use es_ui::tokens::ThemeMode;
use gpui::{
    Context, Entity, Focusable, Modifiers, MouseButton, MouseDownEvent, Pixels, PlatformInput,
    Point,
};
use gpui::{Window, point, px};
use gpui_component::input::InputState;
use std::ops::Range;
use std::time::{Duration, Instant};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn say(recording: &Recording, said: &[(&str, i64, i64)]) {
    let mut next_word = IdCounter::default();
    let words = said.iter().map(|(text, start, end)| TranscriptWord {
        id: next_word.mint(),
        text: (*text).to_owned(),
        heard: None,
        start: Ticks::from_millis(*start),
        end: Ticks::from_millis(*end),
        confidence: 0.9,
    });
    let words = words.collect();
    let project = es_project::open(&recording.dir).unwrap();
    let source = SourceTranscript {
        source: "src_1".parse().unwrap(),
        duration: project.editor.document().sources[0].duration,
        language: "en".into(),
        model: "test".into(),
        segments: vec![TranscriptSegment { words }],
    };
    let LockAttempt::Taken(lock) = EditLock::take(&recording.dir, HeldBy::Window).unwrap() else {
        panic!("the project is held");
    };
    let sources = vec![source];
    lock.write_transcript(&Transcript { next_word, sources })
        .unwrap();
}

pub fn chosen_places(studio: &mut Studio, words: &[usize]) -> Vec<Point<Pixels>> {
    studio.script(|s, _, _| {
        let place = |word: &usize| s.place_of(*word).expect("the word is drawn").center();
        words.iter().map(place).collect()
    })
}

const SAID: &str = "one two three four five six seven eight nine ten";

fn ten_words() -> Recording {
    let video = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=3"];
    let sound = ["-f", "lavfi", "-i", "sine=d=3"];
    let recording = Recording::made_of("demo.easyshot", &[video, sound].concat());
    let words = SAID.split(' ').zip(0..);
    let words = words.map(|(word, i)| (word, 100 + i * 250, 300 + i * 250));
    say(&recording, &words.collect::<Vec<_>>());
    recording
}

fn on_disk(recording: &Recording) -> String {
    let transcript = transcript(recording).unwrap();
    let segments = transcript.sources.iter().flat_map(|s| &s.segments);
    let words = segments.flat_map(|s| &s.words).map(|w| w.text.as_str());
    words.collect::<Vec<_>>().join(" ")
}

impl Studio {
    fn with_words(recording: &Recording) -> Studio {
        let mut studio = Studio::start(recording, ThemeMode::Dark, 1100., 900.);
        studio.wait_for_picture();
        studio.inspector(|i, _, cx| {
            i.show(Tab::Captions, cx);
            i.show_words(true, cx);
        });
        studio.pass(Duration::from_secs(1));
        studio
    }

    fn script<R>(
        &mut self,
        f: impl FnOnce(&mut Script, &mut Window, &mut Context<Script>) -> R,
    ) -> R {
        self.inspector(|i, window, cx| {
            let script = i.script().clone();
            script.update(cx, |script, cx| f(script, window, cx))
        })
    }

    fn read_words(&mut self) -> String {
        self.script(|s, _, _| {
            let words = s.text().words.iter().map(|w| w.text.as_ref());
            words.collect::<Vec<_>>().join(" ")
        })
    }

    fn chosen(&mut self) -> Option<Range<usize>> {
        self.script(|s, _, _| s.chosen())
    }

    fn click_word(&mut self, word: usize, modifiers: Modifiers) {
        let at = chosen_places(self, &[word])[0];
        self.click(at, modifiers);
    }

    fn fill(&mut self, field: impl FnOnce(&Script) -> Entity<InputState>, text: &str) {
        self.script(|s, window, cx| {
            field(s).update(cx, |field, cx| {
                field.focus(window, cx);
                field.select_all(window, cx);
            });
        });
        for letter in text.chars() {
            let key = match letter {
                ' ' => "space".to_owned(),
                letter => letter.to_string(),
            };
            self.type_key(key.leak());
        }
    }

    fn matches_found(&mut self) -> (Option<usize>, usize) {
        self.script(|s, _, _| s.places_found())
    }

    fn time(&mut self) -> Ticks {
        self.playback(|p, cx| p.time(cx))
    }
}

#[test]
fn a_click_on_a_word_moves_the_playhead_to_it_and_marks_it() {
    needs_gpu!("a_click_on_a_word_moves_the_playhead_to_it_and_marks_it");
    let recording = ten_words();
    let mut studio = Studio::with_words(&recording);
    assert_eq!(studio.read_words(), SAID);
    assert_eq!(
        studio.script(|s, _, _| s.spoken()),
        None,
        "before the first"
    );
    studio.click_word(4, Modifiers::default());
    let word = studio.script(|s, _, _| s.text().words[4].clone());
    let time = studio.time();
    assert!(word.start <= time && time < word.end, "{time}");
    assert_eq!(studio.script(|s, _, _| s.spoken()), Some(4));
    assert_eq!(studio.chosen(), None, "a click chooses nothing");
    studio.end();
}

#[test]
fn words_are_chosen_with_the_pointer_and_with_the_keys() {
    needs_gpu!("words_are_chosen_with_the_pointer_and_with_the_keys");
    let recording = ten_words();
    let mut studio = Studio::with_words(&recording);
    let at = chosen_places(&mut studio, &[1, 3, 5, 7]);
    studio.press(at[1]);
    studio.move_to(at[3], true);
    assert_eq!(studio.chosen(), Some(3..8));
    studio.move_to(at[0], true);
    studio.release(at[0]);
    assert_eq!(studio.chosen(), Some(1..4), "back past where it began");
    assert_eq!(studio.time(), Ticks::ZERO, "a drag leaves the playhead");

    studio.click(at[2], Modifiers::default());
    studio.click(at[0], Modifiers::shift());
    assert_eq!(studio.chosen(), Some(1..6));

    studio.send(PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: at[3],
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    }));
    studio.release(at[3]);
    assert_eq!(studio.chosen(), Some(7..8), "a double click");
    studio.key("shift-left");
    studio.key("shift-left");
    assert_eq!(studio.chosen(), Some(5..8));
    studio.key("shift-right");
    assert_eq!(studio.chosen(), Some(6..8));
    studio.key("escape");
    assert_eq!(studio.chosen(), None);
    studio.key("ctrl-a");
    assert_eq!(studio.chosen(), Some(0..10));
    studio.key("left");
    assert_eq!(studio.chosen(), None);
    assert_eq!(studio.script(|s, _, _| s.spoken()), Some(0));
    studio.key("shift-down");
    assert!(studio.chosen().unwrap().len() > 1, "a line, not a word");
    studio.end();
}

#[test]
fn delete_cuts_the_chosen_words_out_in_one_step_and_undo_brings_them_back() {
    needs_gpu!("delete_cuts_the_chosen_words_out_in_one_step_and_undo_brings_them_back");
    let recording = ten_words();
    let mut studio = Studio::with_words(&recording);
    let length = studio.playback(|p, _| p.frames());
    studio.click_word(2, Modifiers::default());
    studio.key("delete");
    assert_eq!(undo_steps(&mut studio), 0, "nothing is chosen");

    studio.click_word(4, Modifiers::shift());
    studio.key("delete");
    assert_eq!(studio.read_words(), "one two six seven eight nine ten");
    assert_eq!(undo_steps(&mut studio), 1);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Delete 3 Words"));
    assert_eq!(studio.chosen(), None);
    let shorter = studio.playback(|p, _| p.frames());
    assert!(shorter < length - 15, "{length} to {shorter}");
    let cuts = studio.script(|s, _, _| s.text().cuts.clone());
    let cuts: Vec<_> = cuts
        .iter()
        .map(|(at, cut)| (*at, cut.said.as_str()))
        .collect();
    assert_eq!(
        cuts,
        [(2, "three four five")],
        "the mark is where they were"
    );
    assert_eq!(on_disk(&recording), SAID, "what was heard stays");

    let at = chosen_places(&mut studio, &[6])[0];
    studio.right_click(at);
    let choices = studio.script(|s, _, _| s.menu_choices().to_vec());
    assert_eq!(choices.len(), 2);
    assert_eq!(studio.chosen(), Some(6..7), "the menu is about its word");
    studio.key("down");
    studio.key("down");
    studio.key("enter");
    assert_eq!(studio.read_words(), "one two six seven eight nine");
    let last = studio.script(|s, _, _| s.text().cuts.keys().copied().last());
    assert_eq!(last, Some(6), "a mark at the end of the video");

    studio.key("ctrl-z");
    studio.key("ctrl-z");
    assert_eq!(studio.read_words(), SAID);
    assert!(studio.script(|s, _, _| s.text().cuts.is_empty()));
    studio.key("ctrl-shift-z");
    assert_eq!(studio.read_words(), "one two six seven eight nine ten");
    studio.end();
}

#[test]
fn of_a_video_that_is_there_twice_only_the_chosen_words_are_cut() {
    needs_gpu!("of_a_video_that_is_there_twice_only_the_chosen_words_are_cut");
    let recording = ten_words();
    let mut studio = Studio::with_words(&recording);
    let span = studio.session(|s, _| s.document().unwrap().clips[0].span);
    studio.apply([ClipAdd {
        range: span.into(),
        index: None,
        r#as: None,
    }
    .into()]);
    assert_eq!(studio.read_words(), format!("{SAID} {SAID}"));
    let paragraphs = studio.script(|s, _, _| s.text().paragraphs.len());
    assert_eq!(paragraphs, 2, "a new one where the video starts again");

    studio.click_word(8, Modifiers::default());
    studio.click_word(11, Modifiers::shift());
    assert_eq!(studio.chosen(), Some(8..12));
    studio.key("delete");
    let first = "one two three four five six seven eight";
    let second = "three four five six seven eight nine ten";
    assert_eq!(studio.read_words(), format!("{first} {second}"));
    assert_eq!(undo_steps(&mut studio), 2);

    studio.click_word(9, Modifiers::default());
    studio.key("enter");
    studio.fill(|s| s.typing().unwrap().clone(), "FOUR");
    studio.key("enter");
    let shown = studio.read_words();
    assert_eq!(
        shown.matches("FOUR").count(),
        2,
        "it was said once: {shown}"
    );
    studio.end();
}

#[test]
fn a_correction_is_kept_with_enter_left_with_escape_and_undone_in_its_turn() {
    needs_gpu!("a_correction_is_kept_with_enter_left_with_escape_and_undone_in_its_turn");
    let recording = ten_words();
    let mut studio = Studio::with_words(&recording);
    studio.click_word(1, Modifiers::default());
    studio.key("enter");
    studio.fill(|s| s.typing().unwrap().clone(), "zwei");
    studio.key("escape");
    assert_eq!(studio.read_words(), SAID);
    assert_eq!(undo_steps(&mut studio), 0);

    studio.key("enter");
    studio.fill(|s| s.typing().unwrap().clone(), "zwei");
    studio.key("enter");
    let corrected = SAID.replace("two", "zwei");
    assert_eq!(studio.read_words(), corrected);
    assert_eq!(on_disk(&recording), corrected, "at once");
    let records = studio.playback(|p, _| p.records().unwrap().transcript.clone());
    assert_eq!(records, transcript(&recording), "the captions have it");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Correct Word"));

    studio.click_word(4, Modifiers::default());
    studio.click_word(5, Modifiers::shift());
    studio.key("delete");
    studio.click_word(6, Modifiers::default());
    studio.click_word(7, Modifiers::shift());
    studio.key("enter");
    studio.fill(|s| s.typing().unwrap().clone(), "neun und zehn");
    studio.key("enter");
    let end = "one zwei three four seven eight neun und zehn";
    assert_eq!(studio.read_words(), end);

    studio.key("ctrl-z");
    assert_eq!(
        studio.read_words(),
        "one zwei three four seven eight nine ten"
    );
    studio.key("ctrl-z");
    assert_eq!(studio.read_words(), corrected, "the cut");
    studio.key("ctrl-z");
    assert_eq!(studio.read_words(), SAID);
    assert_eq!(on_disk(&recording), SAID);
    for _ in 0..3 {
        studio.key("ctrl-shift-z");
    }
    assert_eq!(studio.read_words(), end);
    studio.end();
}

#[test]
fn words_over_two_paragraphs_are_one_correction() {
    needs_gpu!("words_over_two_paragraphs_are_one_correction");
    let video = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=6"];
    let sound = ["-f", "lavfi", "-i", "sine=d=6"];
    let recording = Recording::made_of("demo.easyshot", &[video, sound].concat());
    let said = [
        ("one", 100, 300),
        ("two", 350, 550),
        ("three", 2600, 2800),
        ("four", 4900, 5100),
        ("five", 5150, 5350),
    ];
    say(&recording, &said);
    let mut studio = Studio::with_words(&recording);
    let paragraphs = |s: &mut Studio| s.script(|s, _, _| s.text().paragraphs.len());
    assert_eq!(paragraphs(&mut studio), 3);
    studio.click_word(1, Modifiers::default());
    studio.click_word(3, Modifiers::shift());
    studio.key("enter");
    let field = studio.script(|s, _, cx| Some(s.typing()?.read(cx).value().to_string()));
    assert_eq!(field.as_deref(), Some("two three four"));
    assert!(
        studio.script(|s, _, _| s.place_of(4).is_some()),
        "the rest stays"
    );
    studio.fill(|s| s.typing().unwrap().clone(), "zwei drei vier");
    studio.key("enter");
    assert_eq!(studio.read_words(), "one zwei drei vier five");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Correct 3 Words"));
    assert_eq!(undo_steps(&mut studio), 1);
    studio.key("ctrl-z");
    assert_eq!(studio.read_words(), "one two three four five");
    studio.end();
}

#[test]
fn ctrl_f_goes_to_find_while_the_words_are_shown() {
    needs_gpu!("ctrl_f_goes_to_find_while_the_words_are_shown");
    let recording = ten_words();
    let mut studio = Studio::with_words(&recording);
    let is_there = |s: &mut Studio| {
        s.script(|s, window, cx| s.find_field().focus_handle(cx).is_focused(window))
    };
    studio.key("ctrl-f");
    assert!(is_there(&mut studio), "from the picture");
    studio.type_key("ctrl-f");
    assert!(is_there(&mut studio), "from the field itself");
    for key in ["s", "i", "x"] {
        studio.type_key(key);
    }
    assert_eq!(studio.matches_found().1, 1);

    studio.key("f6");
    studio.inspector(|i, _, cx| i.show_words(false, cx));
    studio.key("ctrl-f");
    assert!(!is_there(&mut studio), "the words are not shown");
    studio.end();
}

#[test]
fn what_is_typed_when_the_window_closes_is_kept() {
    needs_gpu!("what_is_typed_when_the_window_closes_is_kept");
    let recording = ten_words();
    let mut studio = Studio::with_words(&recording);
    studio.click_word(0, Modifiers::default());
    studio.key("enter");
    studio.fill(|s| s.typing().unwrap().clone(), "eins");
    studio.update(|this, window, cx| this.close(window, cx));
    let end = Instant::now() + Duration::from_secs(20);
    while studio.is_open() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
        studio.pass(Duration::from_millis(10));
    }
    assert!(!studio.is_open());
    assert_eq!(on_disk(&recording), SAID.replace("one", "eins"));
    studio.end();
}

#[test]
fn words_are_found_and_replaced_one_by_one_and_all_at_once() {
    needs_gpu!("words_are_found_and_replaced_one_by_one_and_all_at_once");
    let recording = ten_words();
    let said = [
        "The", "cat", "and", "the", "dog", "and", "the", "bird", "The", "end",
    ];
    let words = said.iter().zip(0..);
    let words = words.map(|(word, i)| (*word, 100 + i * 250, 300 + i * 250));
    say(&recording, &words.collect::<Vec<_>>());
    let mut studio = Studio::with_words(&recording);
    studio.click_word(6, Modifiers::default());
    studio.click_word(6, Modifiers::shift());
    studio.key("delete");
    studio.click_word(0, Modifiers::default());

    studio.fill(|s| s.find_field().clone(), "the");
    assert_eq!(
        studio.matches_found(),
        (Some(1), 3),
        "not the one that is cut out"
    );
    assert_eq!(studio.chosen(), Some(0..1));
    studio.key("enter");
    assert_eq!(studio.chosen(), Some(3..4));
    studio.script(|s, _, cx| s.go_to_place(false, cx));
    studio.script(|s, _, cx| s.go_to_place(false, cx));
    assert_eq!(studio.matches_found(), (Some(3), 3), "around the start");
    studio.script(|s, _, cx| s.match_case(true, cx));
    assert_eq!(studio.matches_found().1, 1);
    studio.script(|s, _, cx| s.match_case(false, cx));

    assert_eq!(
        studio.matches_found(),
        (Some(2), 3),
        "from where the search was"
    );
    studio.script(|s, _, cx| s.go_to_place(false, cx));
    assert_eq!(studio.matches_found(), (Some(1), 3));
    studio.fill(|s| s.replace_field().clone(), "the big");
    studio.key("enter");
    assert_eq!(
        studio.read_words(),
        "the big cat and the dog and bird The end"
    );
    assert_eq!(
        studio.matches_found(),
        (Some(2), 3),
        "on to the next, not to its own"
    );
    studio.script(|s, _, cx| s.replace_all(cx));
    assert_eq!(
        on_disk(&recording),
        "the big big cat and the big dog and the bird the big end",
        "the word that is cut out stays as it was"
    );
    assert_eq!(undo_steps(&mut studio), 3);
    assert_eq!(
        last_step(&mut studio).as_deref(),
        Some("Replace in 3 Places")
    );
    studio.session(|s, cx| s.undo(cx));
    assert_eq!(
        studio.read_words(),
        "the big cat and the dog and bird The end"
    );
    studio.end();
}

#[test]
fn an_hour_of_words_is_drawn_only_where_it_is_seen_and_follows_until_scrolled_away() {
    needs_gpu!("an_hour_of_words_is_drawn_only_where_it_is_seen");
    let video = ["-f", "lavfi", "-i", "color=s=64x64:r=1:d=3600"];
    let recording = Recording::made_of("long.easyshot", &video);
    let words: Vec<String> = (0..9000)
        .map(|i| format!("word{i}{}", if i % 12 == 11 { "." } else { "" }))
        .collect();
    let said = words.iter().zip(0..);
    let said = said.map(|(word, i)| (word.as_str(), i * 400, i * 400 + 350));
    say(&recording, &said.collect::<Vec<_>>());
    let mut studio = Studio::with_words(&recording);
    let drawn = studio.script(|s, _, _| (s.text().words.len(), s.words_drawn()));
    assert_eq!(drawn.0, 9000);
    assert!((20..400).contains(&drawn.1), "{} are drawn", drawn.1);

    let seek = |studio: &mut Studio, second: i64| {
        studio.update(|this, _, cx| {
            let playback = this.playback().clone();
            playback.update(cx, |p, cx| p.skip(second, cx));
        });
        studio.pass(Duration::from_secs(1));
    };
    seek(&mut studio, 1800);
    let is_in_view = |s: &mut Script, _: &mut Window, _: &mut Context<Script>| {
        let place = s.place_of(s.spoken().unwrap());
        let view = s.list().viewport_bounds();
        place.is_some_and(|p| view.contains(&p.origin) && view.contains(&p.bottom_right()))
    };
    assert_eq!(studio.script(|s, _, _| s.spoken()), Some(4500));
    assert!(studio.script(is_in_view), "it followed the playhead");

    let middle = studio.script(|s, _, _| s.list().viewport_bounds().center());
    for _ in 0..20 {
        studio.wheel(middle, 5., Modifiers::default());
    }
    seek(&mut studio, 10);
    assert!(!studio.script(is_in_view), "it stays where it was scrolled");

    let start = Instant::now();
    let shown = studio.script(|s, _, cx| {
        s.choose_all(cx);
        s.chosen().unwrap().len()
    });
    assert_eq!(shown, 9000);
    let at = point(middle.x, middle.y + px(1.));
    studio.move_to(at, false);
    let spent = start.elapsed();
    assert!(spent < Duration::from_secs(2), "{spent:?}");
    studio.end();
}
