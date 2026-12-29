use crate::motion_zoom::{document, ms, source};
use es_model::studio::*;
use es_studio::*;
use std::collections::HashSet;

fn said(words: &[(&str, i64, i64)]) -> Transcript {
    let mut transcript = Transcript::default();
    let words = words.iter().map(|&(text, start, end)| TranscriptWord {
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
        source: source(),
        duration: ms(60_000),
        language: "en".into(),
        model: "test".into(),
        segments,
    });
    transcript
}

fn evenly(text: &[&str]) -> Transcript {
    let words: Vec<_> = text
        .iter()
        .zip(0..)
        .map(|(&t, i)| (t, 1000 + i * 500, 1400 + i * 500))
        .collect();
    said(&words)
}

fn texts(transcript: &Transcript) -> Vec<&str> {
    let words = transcript.sources[0].segments.iter().flat_map(|s| &s.words);
    words.map(|w| w.text.as_str()).collect()
}

fn id(n: u64) -> WordId {
    WordId::from_number(n)
}

fn found(transcript: &Transcript, text: &str, match_case: bool) -> Vec<Vec<WordId>> {
    let matches = find(transcript, text, FindOptions { match_case });
    matches.into_iter().map(|m| m.words).collect()
}

fn swap(transcript: &mut Transcript, text: &str, with: &str) -> Undo {
    let matches = find(transcript, text, FindOptions::default());
    let undo = replace(transcript, &matches, with);
    assert_eq!(transcript.check(), Ok(()));
    undo
}

#[test]
fn whole_words_are_found_across_words_without_case_or_punctuation() {
    let t = evenly(&["Easy", "shot,", "is", "easy", "shots", "\"easy", "SHOT!\""]);
    assert_eq!(
        found(&t, "easy shot", false),
        [[id(1), id(2)], [id(6), id(7)]]
    );
    assert_eq!(found(&t, "Easy shot", true), [[id(1), id(2)]]);
    assert!(found(&t, "eas", false).is_empty());
    assert!(found(&t, "...", false).is_empty());
    assert_eq!(found(&evenly(&["a", "a", "a"]), "a a", false).len(), 1);
}

#[test]
fn what_stands_around_a_match_stays_and_symbols_are_no_punctuation() {
    let mut t = evenly(&["(helo,", "world)."]);
    swap(&mut t, "helo world", "hello there");
    assert_eq!(texts(&t), ["(hello", "there)."]);
    swap(&mut t, "there", "you.");
    assert_eq!(texts(&t), ["(hello", "you."]);
    assert!(found(&evenly(&["C++"]), "C", false).is_empty());
}

#[test]
fn fewer_words_leave_the_last_ones_without_text() {
    let mut t = evenly(&["easy", "shot,", "here"]);
    let before = t.clone();
    swap(&mut t, "easy shot", "easyshot");
    assert_eq!(texts(&t), ["easyshot,", "", "here"]);
    let words = &t.sources[0].segments[0].words;
    let old = &before.sources[0].segments[0].words;
    for (new, old) in words.iter().zip(old) {
        assert_eq!((new.id, new.start, new.end), (old.id, old.start, old.end));
    }
    assert_eq!(words[0].heard.as_deref(), Some("easy"));
    assert_eq!(words[1].heard.as_deref(), Some("shot,"));
}

#[test]
fn more_words_go_to_the_last_and_can_be_found_and_changed_again() {
    let mut t = evenly(&["im", "gona", "go"]);
    swap(&mut t, "im gona", "I am going to");
    assert_eq!(texts(&t), ["I", "am going to", "go"]);
    assert_eq!(found(&t, "going", false), [[id(2)]]);
    swap(&mut t, "going", "about");
    assert_eq!(texts(&t), ["I", "am about to", "go"]);
    swap(&mut t, "I am", "we are");
    assert_eq!(texts(&t), ["we", "are about to", "go"]);

    let mut t = evenly(&["to two too"]);
    swap(&mut t, "two", "2");
    swap(&mut t, "too", "also");
    assert_eq!(texts(&t), ["to 2 also"]);
}

#[test]
fn taking_back_a_correction_gives_an_equal_transcript() {
    let mut t = evenly(&["a b", "a", "c"]);
    correct(&mut t, id(3), "see").unwrap();
    let before = t.clone();
    let undo = swap(&mut t, "a", "x y");
    assert_ne!(t, before);
    take_back(&mut t, &undo);
    assert_eq!(t, before);

    let undo = correct(&mut t, id(3), "sea").unwrap();
    assert_eq!(
        t.sources[0].segments[0].words[2].heard.as_deref(),
        Some("c")
    );
    take_back(&mut t, &undo);
    assert_eq!(t, before);
    correct(&mut t, id(3), "c").unwrap();
    assert_eq!(t.sources[0].segments[0].words[2].heard, None);
    assert!(correct(&mut t, id(9), "x").is_none());
}

#[test]
fn a_correction_of_nothing_changes_nothing() {
    let mut t = evenly(&["one"]);
    let before = t.clone();
    assert!(swap(&mut t, "two", "three").is_empty());
    assert!(swap(&mut t, "one", "one").is_empty());
    assert_eq!(t, before);
}

#[test]
fn captions_and_cutting_by_word_treat_a_word_without_text_as_part_of_its_neighbour() {
    let mut t = said(&[
        ("easy", 1000, 1500),
        ("shot", 1600, 2600),
        ("here", 5000, 5500),
    ]);
    swap(&mut t, "easy shot", "easyshot");
    let doc = document(10_000);
    let cues = cues(&doc, &TimeMap::new(&doc), &t);
    assert_eq!(cues[0].text(), "easyshot");
    let word = &cues[0].lines[0][0];
    assert_eq!(word.end, ms(2600));

    let words = spoken(&doc, &t);
    let plan = plan_cut(&doc, &words, &HashSet::from([id(1)]));
    assert_eq!(plan.cut, [id(1), id(2)]);
    assert!(plan.lost.is_empty());
    let end = doc.fps.frame_start(plan.cuts[0].end);
    assert!(end >= ms(2600), "{end}");

    correct(&mut t, id(3), "").unwrap();
    let words = spoken(&doc, &t);
    let plan = plan_cut(&doc, &words, &HashSet::from([id(2)]));
    assert_eq!(
        plan.cut,
        [id(2)],
        "a word far from the one before is on its own"
    );
}

#[test]
fn what_is_between_two_matches_in_one_word_stays() {
    for with in ["zag zag", ""] {
        let mut t = evenly(&["zig and zig"]);
        swap(&mut t, "zig", with);
        assert_eq!(texts(&t), [format!("{with} and {with}").trim()]);
    }
}

#[test]
fn a_correction_of_words_in_a_row_leaves_the_words_it_keeps_where_they_are() {
    let heard = ["we", "red", "it", "all", "today"];
    let ids: Vec<WordId> = (2..=4).map(id).collect();
    for (text, expected) in [
        ("read it all", ["we", "read", "it", "all", "today"]),
        ("red all", ["we", "red", "", "all", "today"]),
        (
            "red it nearly all",
            ["we", "red", "it nearly", "all", "today"],
        ),
        ("", ["we", "", "", "", "today"]),
    ] {
        let mut transcript = evenly(&heard);
        let before = transcript.clone();
        let back = correct_run(&mut transcript, &ids, text);
        assert_eq!(texts(&transcript), expected, "{text}");
        let after = transcript.clone();
        let again = take_back(&mut transcript, &back);
        assert_eq!(transcript, before, "{text}");
        take_back(&mut transcript, &again);
        assert_eq!(transcript, after, "{text}: and once more");
    }
    let mut transcript = evenly(&heard);
    assert!(correct_run(&mut transcript, &ids, " red  it all ").is_empty());
}
