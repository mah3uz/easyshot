use crate::inspector::{last_step, undo_steps};
use crate::recording::Recording;
use crate::studio::{Studio, gpu, marker_at};
use crate::timeline::{NONE, on_clip, selected};
use es_model::studio::{
    SourceId, SourceTranscript, Ticks, Transcript, TranscriptSegment, TranscriptWord,
};
use es_project::HeldBy;
use es_studio::SoundLevels;
use es_studio::ops::{Batch, Trim};
use es_studio_ui::inspector::{FoundPlace, LevelReader, SilenceKnob, Sought, Tab};
use es_studio_ui::playback::Playback;
use es_studio_ui::window::Part;
use es_ui::tokens::ThemeMode;
use gpui::point;
use std::ops::{ControlFlow, Range};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub type Said<'a> = &'a [(&'a str, i64, i64)];

/// `loud` is an expression of `t` that is 1 where there is sound.
fn speaking(seconds: u32, loud: &str) -> Recording {
    let video = format!("testsrc2=s=320x180:r=30:d={seconds}");
    let sound = format!("aevalsrc='0.5*sin(880*PI*t)*({loud})':d={seconds}");
    let inputs = [&video, &sound].map(|input| ["-f", "lavfi", "-i", input.as_str()]);
    let recording = Recording::made_of("demo.easyshot", &inputs.concat());
    recording.set_tracks(&["mic"]);
    recording
}

pub fn say(recording: &Recording, language: &str, said: Said) {
    let mut project = es_project::open(&recording.dir).unwrap();
    let mut transcript = Transcript::default();
    let words = said.iter().map(|&(text, start, end)| TranscriptWord {
        id: transcript.next_word.mint(),
        text: text.into(),
        heard: None,
        start: Ticks::from_millis(start),
        end: Ticks::from_millis(end),
        confidence: 0.9,
    });
    let words = words.collect();
    transcript.sources.push(SourceTranscript {
        source: "src_1".parse().unwrap(),
        duration: project.editor.document().sources[0].duration,
        language: language.into(),
        model: "test".into(),
        segments: vec![TranscriptSegment { words }],
    });
    project.file.lock(HeldBy::Window).unwrap();
    project.file.write_transcript(&transcript).unwrap();
}

/// Loud everywhere but in these parts, in ms.
fn knows(quiet: &'static [Range<usize>]) -> LevelReader {
    Arc::new(move |_, tracks, _| {
        let levels = tracks.iter().map(|track| {
            let mut peaks = vec![9000; track.length.to_seconds() as usize * 100];
            for part in quiet {
                peaks[part.start / 10..part.end / 10].fill(0);
            }
            SoundLevels {
                source: track.source,
                later: track.later,
                bucket: Ticks::from_millis(10),
                peaks,
            }
        });
        Ok(levels.collect())
    })
}

fn open(recording: &Recording, reader: Option<LevelReader>) -> Studio {
    let mut studio = Studio::start(recording, ThemeMode::Dark, 1100., 1000.);
    studio.wait_for_picture();
    studio.inspector(|i, _, cx| {
        i.show(Tab::Audio, cx);
        if let Some(reader) = reader {
            i.set_level_reader(reader);
        }
    });
    studio
}

impl Studio {
    pub fn find(&mut self, sought: Sought) {
        self.inspector(|i, _, cx| i.find_places(sought, cx));
        self.until_heard();
    }

    fn until_heard(&mut self) {
        let window = self.window.clone();
        self.app.until("the sound to be read", |cx| {
            let inspector = window.read(cx).inspector().read(cx);
            inspector.sound_read().is_none()
        });
        self.pass(Duration::from_millis(100));
    }

    fn found(&mut self) -> Vec<FoundPlace> {
        self.inspector(|i, _, _| i.found_places().to_vec())
    }

    fn at(&mut self) -> Vec<(i64, i64)> {
        let frames = self.found().into_iter().map(|p| p.part.frames);
        frames.map(|frames| (frames.start, frames.end)).collect()
    }

    fn ticks(&mut self) -> Vec<bool> {
        self.found().iter().map(|place| place.is_ticked).collect()
    }

    fn remove(&mut self) {
        self.inspector(|i, _, cx| i.remove_places(cx));
    }

    /// The parts of the source that still play, in ms.
    fn plays(&mut self) -> Vec<(i64, i64)> {
        let ms = |t: Ticks| (t.to_seconds() * 1000.).round() as i64;
        self.session(|s, _| {
            let clips = s.document().unwrap().clips.iter();
            clips.map(|c| (ms(c.span.start), ms(c.span.end))).collect()
        })
    }

    fn slide_silence(&mut self, knob: SilenceKnob, along: f32) {
        let track = self.inspector(|i, _, cx| i.silence_slider(knob).read(cx).track());
        let at = point(track.left() + track.size.width * along, track.center().y);
        self.press(at);
        self.move_to(at, true);
        self.release(at);
    }
}

const ALL: &[Range<usize>] = &[0..4000, 4000..8000];
const TWO: &[Range<usize>] = &[1000..3000, 5000..6000];
const FOUND: [(i64, i64); 2] = [(34, 86), (154, 176)];

#[test]
fn silences_read_from_the_file_are_removed_in_one_step_and_the_picture_stays() {
    needs_gpu!("silences_read_from_the_file_are_removed_in_one_step_and_the_picture_stays");
    let recording = speaking(8, "lt(t,1)+between(t,3,5)+gt(t,6)");
    let mut studio = open(&recording, None);
    let whole = studio.plays();
    studio.find(Sought::Silences);
    assert_eq!(studio.at(), FOUND);
    assert_eq!(studio.ticks(), [true, true]);
    let marked = studio.timeline(|t, _| t.marked_places().to_vec());
    assert_eq!(marked, [(34..86, true), (154..176, true)]);

    studio.update(|this, _, cx| {
        let playback = this.playback().clone();
        playback.update(cx, |p, cx| p.seek(120, es_engine::player::Seek::Exact, cx));
    });
    studio.until_shown(120);
    studio.remove();
    assert_eq!(studio.plays().len(), 3);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Remove Silences"));
    assert_eq!(undo_steps(&mut studio), 1);
    assert_eq!(studio.inspector(|i, _, _| i.sought()), None, "it closes");
    assert!(studio.timeline(|t, _| t.marked_places().is_empty()));
    studio.until_shown(120 - 52);

    studio.key("ctrl-z");
    assert_eq!(studio.plays(), whole);
    studio.end();
}

#[test]
fn the_review_says_what_was_removed_until_the_next_change() {
    needs_gpu!("the_review_says_what_was_removed_until_the_next_change");
    let recording = speaking(8, "1");
    let mut studio = open(&recording, Some(knows(TWO)));
    studio.find(Sought::Silences);
    studio.remove();
    let said = |studio: &mut Studio| studio.inspector(|i, _, cx| i.said_of_removal(cx));
    let words = "2 silences removed. The video is 2.5s shorter.";
    assert_eq!(said(&mut studio).as_deref(), Some(words));
    studio.key("ctrl-z");
    assert_eq!(said(&mut studio), None);
    studio.end();
}

#[test]
fn a_changed_value_looks_for_silences_again_and_what_was_unticked_stays_so() {
    needs_gpu!("a_changed_value_looks_for_silences_again_and_what_was_unticked_stays_so");
    let recording = speaking(8, "1");
    let mut studio = open(
        &recording,
        Some(knows(&[1000..3000, 4000..4400, 5000..6000])),
    );
    studio.find(Sought::Silences);
    assert_eq!(studio.at(), FOUND);
    studio.inspector(|i, _, cx| i.tick(0, cx));
    studio.slide_silence(SilenceKnob::Kept, 0.);
    studio.slide_silence(SilenceKnob::Length, 0.05);
    assert_eq!(studio.at(), [(30, 90), (120, 132), (150, 180)]);
    assert_eq!(studio.ticks(), [false, true, true]);
    assert_eq!(undo_steps(&mut studio), 0);

    studio.slide_silence(SilenceKnob::Length, 0.5);
    assert_eq!(studio.at(), [(30, 90)]);
    studio.slide_silence(SilenceKnob::Length, 0.8);
    assert_eq!(studio.at(), [], "nothing is that long");
    studio.remove();
    assert_eq!(undo_steps(&mut studio), 0);
    assert_eq!(
        studio.inspector(|i, _, _| i.sought()),
        Some(Sought::Silences)
    );

    studio.slide_silence(SilenceKnob::Length, 0.05);
    assert_eq!(studio.ticks(), [false, true, true]);
    studio.inspector(|i, _, cx| i.tick_all(cx));
    assert_eq!(studio.ticks(), [true; 3]);
    studio.inspector(|i, _, cx| i.tick_all(cx));
    assert_eq!(studio.ticks(), [false; 3]);
    studio.end();
}

fn trim(studio: &mut Studio, start: i64) -> Batch {
    let clip = studio.session(|s, _| s.document().unwrap().clips[0].id);
    Batch::new([Trim {
        id: clip.into(),
        start: Some(Ticks::from_millis(start)),
        end: None,
    }
    .into()])
}

#[test]
fn a_review_gone_old_never_cuts_in_the_wrong_place() {
    needs_gpu!("a_review_gone_old_never_cuts_in_the_wrong_place");
    let recording = speaking(8, "1");
    let mut studio = open(&recording, Some(knows(TWO)));
    studio.find(Sought::Silences);
    let batch = trim(&mut studio, 500);
    studio.session(|s, cx| s.apply(&batch, cx)).unwrap();
    let moved = FOUND.map(|(start, end)| (start - 15, end - 15));
    assert_eq!(studio.at(), moved, "it looked again");
    studio.key("ctrl-z");
    assert_eq!(studio.at(), FOUND, "also after undo");
    studio.apply([marker_at(0.2, "")]);
    assert_eq!(studio.at(), FOUND);

    // Pressed before the window has heard of the edit.
    studio.update(|this, _, cx| {
        let (session, inspector) = (this.session().clone(), this.inspector().clone());
        session.update(cx, |s, cx| s.apply(&batch, cx)).unwrap();
        inspector.update(cx, |i, cx| i.remove_places(cx));
    });
    assert_eq!(studio.plays(), [(500, 8000)], "nothing was cut");
    assert_eq!(studio.at(), moved);
    studio.remove();
    assert_eq!(
        studio.plays(),
        [(500, 1133), (2867, 5133), (5867, 8000)],
        "only what was silent went"
    );
    studio.end();
}

#[test]
fn a_silence_of_the_whole_video_is_not_removed() {
    needs_gpu!("a_silence_of_the_whole_video_is_not_removed");
    let recording = speaking(8, "1");
    let mut studio = open(&recording, Some(knows(ALL)));
    studio.find(Sought::Silences);
    studio.slide_silence(SilenceKnob::Kept, 0.);
    assert_eq!(studio.at(), [(0, 240)]);
    studio.remove();
    assert_eq!(studio.plays(), [(0, 8000)]);
    studio.end();
}

#[test]
fn closing_ends_the_reading_for_silences() {
    needs_gpu!("closing_ends_the_reading_for_silences");
    let recording = speaking(8, "1");
    let is_running = Arc::new(AtomicBool::new(false));
    let is_held = Arc::new(AtomicBool::new(false));
    let (running, held) = (is_running.clone(), is_held.clone());
    let slow: LevelReader = Arc::new(move |_, _, progress| {
        running.store(true, Ordering::SeqCst);
        while progress(0.4) == ControlFlow::Continue(()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        while held.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        running.store(false, Ordering::SeqCst);
        Err(es_project::Error::Cancelled)
    });
    let mut studio = open(&recording, Some(slow));
    let until_reading = |studio: &mut Studio| {
        studio.inspector(|i, _, cx| i.find_places(Sought::Silences, cx));
        let window = studio.window.clone();
        studio.app.until("some of the sound", |cx| {
            window.read(cx).inspector().read(cx).sound_read() == Some(0.4)
        });
        assert!(is_running.load(Ordering::SeqCst));
    };
    until_reading(&mut studio);
    let before = studio.plays();
    studio.inspector(|i, _, cx| i.close_review(cx));
    studio
        .app
        .until("the end", |_| !is_running.load(Ordering::SeqCst));
    assert_eq!(studio.plays(), before);

    until_reading(&mut studio);
    is_held.store(true, Ordering::SeqCst);
    let closing = studio.update(|this, _, cx| this.request_close(cx));
    let is_closed = Arc::new(AtomicBool::new(false));
    let closed = is_closed.clone();
    let waiting = studio.app.cx.update(|cx| {
        cx.spawn(async move |_| {
            assert!(closing.await);
            closed.store(true, Ordering::SeqCst);
        })
    });
    studio.pass(Duration::from_secs(2));
    assert!(!is_closed.load(Ordering::SeqCst), "it waits for the end");
    is_held.store(false, Ordering::SeqCst);
    studio
        .app
        .until("the window to close", |_| is_closed.load(Ordering::SeqCst));
    assert!(!is_running.load(Ordering::SeqCst));
    drop(waiting);
    studio.end();
}

const SPOKEN: Said<'static> = &[
    ("So", 500, 900),
    ("um,", 1500, 1900),
    ("this", 2500, 2900),
    ("is", 3000, 3300),
    ("Uh", 4000, 4300),
    ("um", 4400, 4700),
    ("it.", 5500, 5900),
];

#[test]
fn filler_words_need_captions_and_are_then_found_and_removed() {
    needs_gpu!("filler_words_need_captions_and_are_then_found_and_removed");
    let recording = speaking(8, "1");
    let mut studio = open(&recording, None);
    studio.find(Sought::Fillers);
    assert_eq!(studio.at(), []);
    studio.inspector(|i, window, cx| window.focus(i.tab_focus(Tab::Audio), cx));
    while studio.inspector(|i, _, _| i.tab()) == Tab::Audio {
        studio.key("tab");
        studio.key("enter");
        assert!(
            studio.inspector(|i, _, _| i.sought()).is_some(),
            "it leads there"
        );
    }
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Captions);
    studio.end();

    say(&recording, "en", SPOKEN);
    let mut studio = open(&recording, None);
    studio.find(Sought::Fillers);
    let words: Vec<String> = studio.found().iter().map(|p| p.words.to_string()).collect();
    assert_eq!(words, ["um,", "Uh um"]);
    studio.inspector(|i, _, cx| i.tick(1, cx));
    let marked = studio.timeline(|t, _| t.marked_places().to_vec());
    assert_eq!(
        marked.iter().map(|m| m.1).collect::<Vec<_>>(),
        [true, false]
    );
    studio.remove();
    let plays = studio.plays();
    assert_eq!(plays.len(), 2, "{plays:?}");
    assert!(plays[0].1 <= 1500 && plays[1].0 >= 1900, "{plays:?}");
    let step = last_step(&mut studio);
    assert_eq!(step.as_deref(), Some("Remove Filler Words"));
    assert_eq!(undo_steps(&mut studio), 1);
    studio.end();

    say(&recording, "de", SPOKEN);
    let mut studio = open(&recording, None);
    studio.find(Sought::Fillers);
    assert_eq!(
        studio.at(),
        [],
        "the words of another language are not known"
    );
    studio.end();
}

#[test]
fn escape_closes_the_list_and_gives_the_keyboard_to_its_tab() {
    needs_gpu!("escape_closes_the_list_and_gives_the_keyboard_to_its_tab");
    let recording = speaking(8, "1");
    let mut studio = open(&recording, Some(knows(TWO)));
    let is_open = |s: &mut Studio| s.inspector(|i, _, _| i.sought().is_some());
    studio.find(Sought::Silences);
    let clip = on_clip(&mut studio, 60);
    studio.click(clip, NONE);
    assert!(is_open(&mut studio));
    studio.key("escape");
    assert!(!is_open(&mut studio), "from anywhere in the window");
    assert_eq!(selected(&mut studio).len(), 1, "one step back at a time");

    studio.find(Sought::Silences);
    studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
    studio.key("escape");
    assert_eq!(selected(&mut studio), [], "the list is not seen");
    assert!(is_open(&mut studio));

    studio.inspector(|i, window, cx| {
        i.show(Tab::Audio, cx);
        window.focus(i.tab_focus(Tab::Audio), cx);
    });
    for _ in 0..2 {
        studio.key("tab");
        let part = studio.update(|this, window, cx| this.part_with_focus(window, cx));
        assert_eq!(part, Part::Panel, "Tab goes on to the list");
    }
    studio.key("escape");
    assert!(!is_open(&mut studio));
    assert!(studio.inspector(|i, window, _| i.tab_focus(Tab::Audio).is_focused(window)));
    studio.end();
}

#[test]
fn a_press_on_a_row_of_the_review_plays_from_a_second_before_it() {
    needs_gpu!("a_press_on_a_row_of_the_review_plays_from_a_second_before_it");
    let recording = speaking(8, "1");
    let mut studio = open(&recording, Some(knows(TWO)));
    studio.find(Sought::Silences);
    let row = studio.inspector(|i, _, _| i.place_bounds(1)).unwrap();
    studio.click(row.center(), Default::default());
    studio.until("playing", |p: &Playback| p.is_playing() && p.frame() >= 124);
    assert_eq!(studio.ticks(), [true, true]);
    studio.key("space");
    assert!(
        !studio.playback(|p, _| p.is_playing()),
        "space is still for playing"
    );

    let tick = point(row.left() + gpui::px(20.), row.center().y);
    studio.click(tick, Default::default());
    assert_eq!(studio.ticks(), [true, false]);
    assert!(!studio.playback(|p, _| p.is_playing()));

    studio.inspector(|i, window, cx| i.focus_places(window, cx));
    studio.key("up");
    assert_eq!(studio.playback(|p, _| p.frame()), 4);
    studio.key("enter");
    assert_eq!(studio.ticks(), [false, false]);
    studio.key("down");
    studio.key("down");
    assert_eq!(studio.playback(|p, _| p.frame()), 124, "the last one");
    studio.key("enter");
    assert_eq!(studio.ticks(), [false, true]);
    studio.end();
}

#[test]
fn the_places_of_a_review_are_marked_only_while_it_is_seen() {
    needs_gpu!("the_places_of_a_review_are_marked_only_while_it_is_seen");
    let recording = speaking(8, "1");
    let mut studio = open(&recording, Some(knows(TWO)));
    studio.find(Sought::Silences);
    let marked = |studio: &mut Studio| studio.timeline(|t, _| t.marked_places().len());
    assert_eq!(marked(&mut studio), 2);
    studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
    assert_eq!(marked(&mut studio), 0);
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
    assert_eq!(marked(&mut studio), 2);
    let source: SourceId = "src_1".parse().unwrap();
    studio.apply([es_studio::ops::AudioSet {
        source: source.into(),
        audio_index: 0,
        volume: None,
        mute: Some(true),
    }
    .into()]);
    assert_eq!(
        marked(&mut studio),
        0,
        "a video that is muted has no silences"
    );
    studio.key("ctrl-z");
    studio.until_heard();
    assert_eq!(marked(&mut studio), 2);
    studio.end();
}
