#![allow(clippy::unwrap_used)]

use crate::motion_zoom::{document, ms, source, span};
use es_model::studio::*;
use es_studio::ops::{Batch, Cut, Editor, Op, OutputSpan};
use es_studio::*;
use std::collections::HashSet;

fn word(n: u64, start: i64, end: i64) -> Spoken {
    Spoken {
        id: WordId::from_number(n),
        source: source(),
        start: ms(start),
        end: ms(end),
    }
}

fn chosen(ids: &[u64]) -> HashSet<WordId> {
    ids.iter().map(|&n| WordId::from_number(n)).collect()
}

fn ids(list: &[u64]) -> Vec<WordId> {
    list.iter().map(|&n| WordId::from_number(n)).collect()
}

fn left(doc: &EditDocument, words: &[Spoken], pick: &[u64]) -> Vec<(i64, i64)> {
    let plan = plan_cut(doc, words, &chosen(pick));
    let ops = plan.cuts.iter().map(|c| {
        Op::from(Cut {
            range: None,
            output_range: Some(OutputSpan {
                start: doc.fps.frame_start(c.start),
                end: doc.fps.frame_start(c.end),
            }),
        })
    });
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.apply(&Batch::new(ops)).unwrap();
    let clips = &editor.document().clips;
    let in_ms = |t: Ticks| (t.to_seconds() * 1000.0).round() as i64;
    clips
        .iter()
        .map(|c| (in_ms(c.span.start), in_ms(c.span.end)))
        .collect()
}

#[test]
fn a_cut_takes_at_most_the_padding_of_a_wide_gap() {
    let doc = document(10_000);
    let words = [
        word(1, 1000, 1500),
        word(2, 3000, 3500),
        word(3, 5000, 5500),
    ];
    assert_eq!(left(&doc, &words, &[2]), [(0, 2933), (3567, 10_000)]);
}

#[test]
fn a_cut_takes_half_of_a_narrow_gap_and_never_a_kept_word() {
    let doc = document(10_000);
    let words = [
        word(1, 1000, 2000),
        word(2, 2100, 2600),
        word(3, 2700, 3000),
    ];
    assert_eq!(left(&doc, &words, &[2]), [(0, 2050), (2650, 10_000)]);
    let touching = [
        word(1, 1000, 2000),
        word(2, 2000, 2600),
        word(3, 2600, 3000),
    ];
    assert_eq!(left(&doc, &touching, &[2]), [(0, 2000), (2600, 10_000)]);
}

#[test]
fn neighbours_that_are_both_cut_are_one_cut() {
    let doc = document(10_000);
    let words = [
        word(1, 1000, 1500),
        word(2, 3000, 3500),
        word(3, 6000, 6500),
    ];
    let plan = plan_cut(&doc, &words, &chosen(&[1, 2]));
    assert_eq!(plan.cuts.len(), 1);
    assert_eq!(left(&doc, &words, &[1, 2]), [(0, 933), (3567, 10_000)]);
}

#[test]
fn a_piece_too_short_to_stay_goes_with_the_cuts() {
    let doc = document(10_000);
    let words = [
        word(1, 100, 900),
        word(2, 910, 970),
        word(3, 980, 1500),
        word(4, 5000, 5500),
    ];
    let plan = plan_cut(&doc, &words, &chosen(&[1, 3]));
    assert_eq!((plan.cuts.len(), plan.lost), (1, ids(&[2])));
    assert_eq!(left(&doc, &words, &[1, 3]), [(1567, 10_000)]);
}

#[test]
fn a_word_in_two_clips_is_cut_in_both_at_their_own_speed() {
    let mut doc = document(10_000);
    let again = doc.next_id.mint();
    let mut clip = Clip::new(again, span(0, 10_000));
    clip.speed_percent = Speed::from_percent(200).unwrap();
    doc.clips.push(clip);
    let words = [
        word(1, 1000, 1500),
        word(2, 3000, 3500),
        word(3, 5000, 5500),
    ];
    let after = left(&doc, &words, &[2]);
    assert_eq!(
        after,
        [(0, 2933), (3567, 10_000), (0, 2933), (3567, 10_000)]
    );
}

#[test]
fn a_word_cut_before_is_named_and_left_alone() {
    let mut doc = document(10_000);
    doc.clips[0].span = span(2000, 10_000);
    let words = [word(1, 500, 1000), word(2, 3000, 3500)];
    let plan = plan_cut(&doc, &words, &chosen(&[1]));
    assert_eq!((plan.cuts.len(), plan.already), (0, ids(&[1])));
}

#[test]
fn words_are_placed_with_the_microphones_offset_and_the_clips_speed() {
    let mut doc = document(10_000);
    doc.sources[0].offsets.mic = ms(500);
    doc.clips[0].speed_percent = Speed::from_percent(200).unwrap();
    let transcript = Transcript {
        next_word: Default::default(),
        sources: vec![SourceTranscript {
            source: source(),
            duration: ms(10_000),
            language: "en".into(),
            model: "m".into(),
            segments: vec![TranscriptSegment {
                words: vec![TranscriptWord {
                    id: WordId::from_number(1),
                    text: "a".into(),
                    heard: None,
                    start: ms(1500),
                    end: ms(2000),
                    confidence: 1.0,
                }],
            }],
        }],
    };
    let words = spoken(&doc, &transcript);
    assert_eq!((words[0].start, words[0].end), (ms(2000), ms(2500)));
    let shown = shown(&TimeMap::new(&doc), &words);
    assert_eq!((shown[0].start, shown[0].end), (ms(1000), ms(1250)));
}
