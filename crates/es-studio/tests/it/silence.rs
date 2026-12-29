#![allow(clippy::unwrap_used)]

use crate::motion_zoom::{document, ms, source, span};
use es_model::studio::*;
use es_studio::*;

const ASK: Silence = Silence {
    threshold_db: -35,
    min: Ticks::from_millis(600),
    keep: Ticks::from_millis(120),
};

fn levels(loud: &[(i64, i64)]) -> SoundLevels {
    let mut peaks = vec![0; 1000];
    for &(from, to) in loud {
        peaks[from as usize / 10..to as usize / 10].fill(3000);
    }
    SoundLevels {
        source: source(),
        later: Ticks::ZERO,
        bucket: ms(10),
        peaks,
    }
}

fn word(n: u64, start: i64, end: i64) -> Spoken {
    Spoken {
        id: WordId::from_number(n),
        source: source(),
        start: ms(start),
        end: ms(end),
        joined: false,
    }
}

fn cut(
    doc: &EditDocument,
    tracks: &[SoundLevels],
    words: &[Spoken],
    ask: &Silence,
) -> Vec<(i64, i64)> {
    let cuts = plan_silence(doc, tracks, words, ask);
    let in_ms = |t: Ticks| (t.to_seconds() * 1000.0).round() as i64;
    review(doc, words, &cuts)
        .iter()
        .map(|p| (in_ms(p.span.start), in_ms(p.span.end)))
        .collect()
}

#[test]
fn a_long_silence_is_cut_and_some_of_it_stays_at_each_side() {
    let doc = document(10_000);
    let sound = [levels(&[(0, 2000), (4000, 10_000)])];
    assert_eq!(cut(&doc, &sound, &[], &ASK), [(2133, 3867)]);
}

#[test]
fn a_silence_shorter_than_the_least_stays() {
    let doc = document(10_000);
    let short = [levels(&[(0, 2000), (2590, 10_000)])];
    assert_eq!(cut(&doc, &short, &[], &ASK), []);
    let enough = [levels(&[(0, 2000), (2600, 10_000)])];
    assert_eq!(cut(&doc, &enough, &[], &ASK).len(), 1);
}

#[test]
fn sound_under_the_threshold_is_silence() {
    let doc = document(10_000);
    let mut sound = levels(&[(0, 2000), (4000, 10_000)]);
    // -35 dB is 582.7 of 32768.
    sound.peaks[200..400].fill(583);
    assert_eq!(cut(&doc, &[sound.clone()], &[], &ASK), []);
    sound.peaks[200..400].fill(582);
    assert_eq!(cut(&doc, &[sound], &[], &ASK).len(), 1);
}

#[test]
fn a_part_is_silent_only_when_no_track_has_sound() {
    let doc = document(10_000);
    let mic = levels(&[(0, 2000), (6000, 10_000)]);
    let system = levels(&[(4000, 10_000)]);
    assert_eq!(cut(&doc, &[mic, system], &[], &ASK), [(2133, 3867)]);
}

#[test]
fn a_track_is_heard_as_late_as_it_is_set() {
    let doc = document(10_000);
    let mut sound = levels(&[(0, 2000), (4000, 10_000)]);
    sound.later = ms(500);
    assert_eq!(cut(&doc, &[sound], &[], &ASK), [(2633, 4367)]);
}

#[test]
fn a_kept_word_is_never_cut() {
    let doc = document(10_000);
    let sound = [levels(&[(0, 2000), (6000, 10_000)])];
    let words = [word(1, 3700, 4200)];
    assert_eq!(
        cut(&doc, &sound, &words, &ASK),
        [(2133, 3567), (4333, 5867)]
    );
}

#[test]
fn a_scrap_between_two_cuts_goes_but_not_when_a_word_is_in_it() {
    let doc = document(10_000);
    let none = Silence {
        keep: Ticks::ZERO,
        ..ASK
    };
    let click = [levels(&[(0, 2000), (3000, 3050), (4000, 10_000)])];
    assert_eq!(cut(&doc, &click, &[], &none), [(2000, 4000)]);
    let sound = [levels(&[(0, 2000), (4000, 10_000)])];
    let words = [word(1, 3000, 3050)];
    let cuts = plan_silence(&doc, &sound, &words, &none);
    let left = cuts[0].start - cuts[1].end;
    assert!(doc.fps.frame_start(left) >= MIN_CLIP, "{cuts:?}");
    assert!(
        review(&doc, &words, &cuts)
            .iter()
            .all(|p| p.words.is_empty())
    );
}

#[test]
fn silence_is_measured_in_the_sources_time_at_any_speed() {
    let mut doc = document(10_000);
    doc.clips[0].speed_percent = Speed::from_percent(400).unwrap();
    // 0.8 s of source is 0.2 s of video.
    let sound = [levels(&[(0, 2000), (2800, 10_000)])];
    assert_eq!(cut(&doc, &sound, &[], &ASK).len(), 1);
}

#[test]
fn only_what_a_clip_shows_is_cut() {
    let mut doc = document(10_000);
    doc.clips[0].span = span(3000, 10_000);
    let sound = [levels(&[(0, 2000), (4000, 10_000)])];
    assert_eq!(cut(&doc, &sound, &[], &ASK), [(3000, 3867)]);
    assert!(plan_silence(&doc, &[], &[], &ASK).is_empty());
}
