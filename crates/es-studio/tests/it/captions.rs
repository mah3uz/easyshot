use crate::motion_zoom::{document, ms, source, span};
use es_geom::Point;
use es_model::background::Alignment;
use es_model::studio::*;
use es_studio::{Cue, Planner, TimeMap, cues, srt, vtt};
use std::path::Path;

const HD: (u32, u32) = (1920, 1080);

fn add(transcript: &mut Transcript, source: SourceId, said: &[(&str, i64, i64)]) {
    let words = said.iter().map(|&(text, start, end)| TranscriptWord {
        id: transcript.next_word.mint(),
        text: text.into(),
        heard: None,
        start: ms(start),
        end: ms(end),
        confidence: 1.0,
    });
    let segments = vec![TranscriptSegment {
        words: words.collect(),
    }];
    transcript.sources.push(SourceTranscript {
        source,
        duration: ms(60_000),
        language: "en".into(),
        model: "test".into(),
        segments,
    });
}

fn said(words: &[(&str, i64, i64)]) -> Transcript {
    let mut transcript = Transcript::default();
    add(&mut transcript, source(), words);
    assert_eq!(transcript.check(), Ok(()));
    transcript
}

/// Each word takes 300 ms, and `|` is a second without one.
fn spoken_evenly(text: &str) -> Transcript {
    let mut at = 0;
    let mut words = Vec::new();
    for word in text.split(' ') {
        match word {
            "|" => at += 1000,
            word => {
                words.push((word, at, at + 300));
                at += 300;
            }
        }
    }
    said(&words)
}

fn made(doc: &EditDocument, transcript: &Transcript) -> Vec<Cue> {
    cues(doc, &TimeMap::new(doc), transcript)
}

fn millis(t: Ticks) -> i64 {
    (t.to_seconds() * 1000.0).round() as i64
}

fn told(doc: &EditDocument, transcript: &Transcript) -> Vec<(i64, i64, String)> {
    let all = made(doc, transcript);
    let told = all
        .iter()
        .map(|c| (millis(c.start), millis(c.end), c.text()));
    told.collect()
}

fn cue(start: i64, end: i64, text: &str) -> (i64, i64, String) {
    (start, end, text.to_owned())
}

fn clip(doc: &mut EditDocument, start: i64, end: i64, speed: u32) {
    let id = doc.next_id.mint();
    let mut clip = Clip::new(id, span(start, end));
    clip.speed_percent = Speed::from_percent(speed).expect("a speed");
    doc.clips.push(clip);
}

type Row<'a> = (&'a str, &'a str, (u32, u32), &'a [&'a str]);

#[test]
fn text_is_broken_at_sentences_then_commas_then_pauses_then_where_it_is_full() {
    let table: &[Row] = &[
        (
            "a sentence ends a cue",
            "This is the first one. And here is another",
            (42, 2),
            &["This is the first one.", "And here is another"],
        ),
        (
            "a sentence too short to be read alone stays with the next",
            "Yes. This one is long enough. And another",
            (42, 2),
            &["Yes. This one is long enough.", "And another"],
        ),
        (
            "a point inside a sentence does not end it",
            "We use many tools, etc. and more of them",
            (42, 2),
            &["We use many tools, etc. and more of them"],
        ),
        (
            "a closing quote does not hide the end",
            "He said \"this is the end.\" Then he left us",
            (42, 2),
            &["He said \"this is the end.\"", "Then he left us"],
        ),
        (
            "a pause ends a cue",
            "we wait a moment | and go on from there",
            (42, 2),
            &["we wait a moment", "and go on from there"],
        ),
        (
            "a comma ends a cue only when the rest does not fit",
            "one two three four, five six",
            (12, 1),
            &["one two", "three four,", "five six"],
        ),
        (
            "the last comma that fits is taken",
            "one two six ten, one two, six ten one two six",
            (16, 2),
            &["one two six ten,\none two,", "six ten\none two six"],
        ),
        (
            "with no stop a cue is as full as it can be",
            "aaaa bbbb cccc dddd eeee ffff gggg",
            (9, 2),
            &["aaaa bbbb\ncccc dddd", "eeee\nffff gggg"],
        ),
        (
            "two lines are even, or the lower one is longer",
            "aaaa bbbb cccc dddd eeee ffff",
            (24, 2),
            &["aaaa bbbb cccc\ndddd eeee ffff"],
        ),
        (
            "a line ends at a comma before it is even",
            "aaaa, bbbb cccc dddd eeee",
            (20, 2),
            &["aaaa,\nbbbb cccc dddd eeee"],
        ),
        (
            "a word longer than a line is cut",
            "see abcdefghijklmnop now",
            (10, 3),
            &["see\nabcdefghij\nklmnop now"],
        ),
        (
            "no spaces between Japanese words",
            "画面 を 録画 します。 次 は 編集 です。",
            (42, 2),
            &["画面を録画します。", "次は編集です。"],
        ),
        (
            "a language without spaces is broken by character",
            "日本語の文章には空白がありません",
            (6, 3),
            &["日本語の文章\nには空白があ\nりません"],
        ),
        ("a mark stays on its letter", "ที่นี่ที่นี่", (3, 2), &["ที่นี่ที่\nนี่"]),
        (
            "a space or a line break written into a word",
            "New\n\nYork is big",
            (42, 2),
            &["New York is big"],
        ),
    ];
    for (rule, text, (chars, lines), expected) in table {
        let mut doc = document(60_000);
        doc.captions.style.max_chars = *chars;
        doc.captions.style.max_lines = *lines;
        let all = made(&doc, &spoken_evenly(text));
        let texts: Vec<String> = all.iter().map(Cue::text).collect();
        assert_eq!(texts, *expected, "{rule}");
    }
}

#[test]
fn no_limit_of_the_document_makes_an_endless_line() {
    let transcript = spoken_evenly(&vec!["word"; 190].join(" "));
    for (chars, lines) in [(0, 0), (42, 2), (u32::MAX, u32::MAX)] {
        let mut doc = document(60_000);
        doc.captions.style.max_chars = chars;
        doc.captions.style.max_lines = lines;
        let all = made(&doc, &transcript);
        let letters = |text: String| text.replace(['\n', ' '], "");
        let text: String = all.iter().map(|c| letters(c.text())).collect();
        assert_eq!(text, "word".repeat(190));
        for text in all.iter().map(Cue::text) {
            assert!(text.lines().count() <= 5, "{text}");
            let longest = (chars as usize).clamp(1, 100);
            assert!(text.lines().all(|l| l.chars().count() <= longest), "{text}");
        }
    }
}

#[test]
fn a_cue_stays_long_enough_to_be_read_and_never_over_the_next() {
    let doc = document(10_000);
    let long = "extraordinarily-long-words-take-their-time";
    for (rule, words, expected) in [
        (
            "a second when there is room",
            &[("Hi", 0, 200), ("again", 5000, 5200)][..],
            vec![cue(0, 1000, "Hi"), cue(5000, 6000, "again")],
        ),
        (
            "up to the next",
            &[("Hi", 0, 200), ("again", 950, 1150)],
            vec![cue(0, 950, "Hi"), cue(950, 1950, "again")],
        ),
        (
            "twenty characters a second",
            &[(long, 0, 500)],
            vec![cue(0, 2100, long)],
        ),
        (
            "slow speech is not cut short",
            &[("slow", 0, 3000)],
            vec![cue(0, 3000, "slow")],
        ),
        (
            "not past the end of the video",
            &[("end", 9700, 9900)],
            vec![cue(9700, 10_000, "end")],
        ),
    ] {
        assert_eq!(told(&doc, &said(words)), expected, "{rule}");
    }
}

#[test]
fn a_word_cut_away_is_gone_and_a_large_cut_ends_the_cue() {
    let words = [
        ("one", 0, 400),
        ("two", 400, 800),
        ("three", 800, 1400),
        ("four", 1400, 1900),
        ("five", 1900, 2300),
    ];
    let mut doc = document(10_000);
    doc.clips.clear();
    clip(&mut doc, 0, 800, 100);
    clip(&mut doc, 1400, 10_000, 100);
    assert_eq!(
        told(&doc, &said(&words)),
        [cue(0, 1700, "one two four five")],
        "600 ms of speech"
    );
    doc.clips.clear();
    clip(&mut doc, 0, 800, 100);
    clip(&mut doc, 1900, 10_000, 100);
    assert_eq!(
        told(&doc, &said(&words)),
        [cue(0, 800, "one two"), cue(800, 1800, "five")],
        "1100 ms of speech"
    );
    let silence = [("one", 0, 500), ("two", 4500, 5000)];
    doc.clips.clear();
    clip(&mut doc, 0, 600, 100);
    clip(&mut doc, 4400, 10_000, 100);
    assert_eq!(told(&doc, &said(&silence)), [cue(0, 1200, "one two")]);
}

#[test]
fn a_clip_played_again_starts_a_new_cue() {
    let mut doc = document(1000);
    clip(&mut doc, 0, 1000, 100);
    let transcript = said(&[("again", 500, 1000)]);
    assert_eq!(
        told(&doc, &transcript),
        [cue(500, 1500, "again"), cue(1500, 2000, "again")]
    );
}

#[test]
fn a_faster_clip_has_faster_captions() {
    let mut doc = document(10_000);
    doc.clips.clear();
    clip(&mut doc, 2000, 10_000, 200);
    let words = [
        ("one", 3000, 5000),
        ("two", 6000, 8000),
        ("six", 9600, 9800),
    ];
    assert_eq!(
        told(&doc, &said(&words)),
        [cue(500, 3000, "one two"), cue(3800, 4000, "six")]
    );
}

#[test]
fn the_microphone_offset_moves_the_captions() {
    let mut doc = document(10_000);
    let transcript = said(&[("start", 0, 300), ("late", 2000, 4000)]);
    doc.sources[0].offsets.mic = ms(250);
    assert_eq!(
        told(&doc, &transcript),
        [cue(250, 1250, "start"), cue(2250, 4250, "late")]
    );
    doc.sources[0].offsets.mic = ms(-300);
    assert_eq!(told(&doc, &transcript), [cue(1700, 3700, "late")]);
}

#[test]
fn two_sources_follow_the_timeline_and_never_share_a_cue() {
    let mut doc = document(2000);
    let second = doc.next_id.mint();
    let mut other = doc.sources[0].clone();
    other.id = second;
    other.offsets.mic = ms(100);
    doc.sources.push(other);
    let mut part = span(0, 2000);
    part.source = second;
    for at in [0, 2] {
        let id = doc.next_id.mint();
        doc.clips.insert(at, Clip::new(id, part));
    }
    let mut transcript = said(&[("first", 0, 1800)]);
    add(&mut transcript, second, &[("second", 100, 1900)]);
    add(
        &mut transcript,
        SourceId::from_number(99),
        &[("removed", 0, 900)],
    );
    assert_eq!(
        told(&doc, &transcript),
        [
            cue(200, 2000, "second"),
            cue(2000, 3800, "first"),
            cue(4200, 6000, "second")
        ]
    );
}

fn planner(doc: &EditDocument, transcript: &Transcript) -> Planner {
    Planner::new(doc, &[], HD, Path::new("/project")).with_captions(doc, transcript)
}

fn lit(planner: &Planner, frame: i64) -> Option<Vec<String>> {
    let layer = planner.plan(frame).captions?;
    let words = layer.lines.into_iter().flatten();
    Some(words.filter(|w| w.spoken).map(|w| w.text).collect())
}

#[test]
fn the_plan_shows_a_caption_from_its_first_frame_to_its_last() {
    let mut doc = document(10_000);
    let transcript = said(&[("Hello", 1000, 1500), ("there", 1700, 2500)]);
    let shown = |doc: &EditDocument, frame| planner(doc, &transcript).plan(frame).captions;
    assert_eq!(shown(&doc, 90), None, "captions are off");
    doc.captions.enabled = true;
    let frames: Vec<i64> = (0..600).filter(|&f| shown(&doc, f).is_some()).collect();
    assert_eq!(frames, (60..150).collect::<Vec<_>>());

    let layer = shown(&doc, 90).expect("a caption");
    assert_eq!(layer.font_size, 0.045 * 1080.0);
    assert_eq!(
        (layer.anchor.point, layer.anchor.at),
        (Point::new(960.0, 1040.0), Alignment::Bottom)
    );
    let is_lit = layer.lines.iter().flatten().any(|w| w.spoken);
    assert!(!is_lit, "a subtitle lights no word");
    doc.captions.style.position = CaptionPosition::Top;
    let top = shown(&doc, 90).expect("a caption").anchor;
    assert_eq!((top.point.y, top.at), (40.0, Alignment::Top));
}

#[test]
fn the_word_being_said_is_lit_in_a_highlight_caption() {
    let mut doc = document(10_000);
    doc.captions.enabled = true;
    doc.captions.style = CaptionStyle::highlight();
    let p = planner(&doc, &said(&[("Hi", 1000, 1200), ("you", 1400, 1600)]));
    for (frame, expected) in [
        (59, None),
        (60, Some("Hi")),
        (83, Some("Hi")),
        (84, Some("you")),
        (95, Some("you")),
        (96, Some("")),
        (119, Some("")),
        (120, None),
    ] {
        assert_eq!(
            lit(&p, frame).map(|w| w.concat()).as_deref(),
            expected,
            "{frame}"
        );
    }
}

#[test]
fn a_caption_file_has_its_own_clock_and_escapes() {
    let mut doc = document(4_000_000);
    doc.sources[0].duration = ms(4_000_000);
    let mut transcript = said(&[("a<b", 0, 1500), ("&", 1500, 1600)]);
    let words = &mut transcript.sources[0].segments[0].words;
    words[1].start = ms(3_723_004);
    words[1].end = ms(3_725_006);
    let all = made(&doc, &transcript);
    assert_eq!(
        srt(&all),
        "1\n00:00:00,000 --> 00:00:01,500\na<b\n\n2\n01:02:03,004 --> 01:02:05,006\n&\n\n"
    );
    assert_eq!(
        vtt(&all),
        "WEBVTT\n\n00:00:00.000 --> 00:00:01.500\na&lt;b\n\n01:02:03.004 --> 01:02:05.006\n&amp;\n\n"
    );
}
