use crate::time_map::{MappedClip, TimeMap};
use crate::words::{Spoken, joined};
use es_model::studio::*;
use std::ops::{Range, RangeInclusive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Silence {
    pub threshold_db: i32,
    pub min: Ticks,
    pub keep: Ticks,
}

impl Silence {
    pub const THRESHOLDS_DB: RangeInclusive<i32> = -80..=-10;
    pub const LENGTHS: RangeInclusive<Ticks> = Ticks::from_millis(100)..=Ticks::from_millis(60_000);
    pub const KEPT: RangeInclusive<Ticks> = Ticks::ZERO..=Ticks::from_millis(5000);
}

impl Default for Silence {
    fn default() -> Self {
        Silence {
            threshold_db: -35,
            min: Ticks::from_millis(600),
            keep: Ticks::from_millis(120),
        }
    }
}

/// One sound track of a source: the loudest sample of each `bucket`, of 32768.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundLevels {
    pub source: SourceId,
    /// How much later than in its file the track is heard.
    pub later: Ticks,
    pub bucket: Ticks,
    pub peaks: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub frames: Range<i64>,
    pub source: SourceId,
    pub span: Range<Ticks>,
    pub words: Vec<WordId>,
}

/// The cuts run from the last to the first, so that none moves another.
pub fn plan_silence(
    doc: &EditDocument,
    tracks: &[SoundLevels],
    words: &[Spoken],
    ask: &Silence,
) -> Vec<Range<i64>> {
    let map = TimeMap::new(doc);
    let mut cuts = Vec::new();
    for source in &doc.sources {
        let tracks: Vec<&SoundLevels> = tracks.iter().filter(|t| t.source == source.id).collect();
        if tracks.is_empty() {
            continue;
        }
        let words: Vec<&Spoken> = words.iter().filter(|w| w.source == source.id).collect();
        let spans = quiet(source.duration, &tracks, &words, ask);
        for clip in map.clips().iter().filter(|c| c.span.source == source.id) {
            let frames = spans.iter().filter_map(|s| frames_in(clip, s)).collect();
            let spoken_in = |gap: Range<i64>| {
                let (from, to) = (clip.moment(gap.start), clip.moment(gap.end));
                !gap.is_empty() && words.iter().any(|w| w.start < to && w.end > from)
            };
            cuts.extend(joined(clip, map.fps(), frames, &spoken_in));
        }
    }
    cuts.sort_by_key(|c| std::cmp::Reverse(c.start));
    cuts
}

fn quiet(
    length: Ticks,
    tracks: &[&SoundLevels],
    words: &[&Spoken],
    ask: &Silence,
) -> Vec<Range<Ticks>> {
    let step = tracks.iter().map(|t| t.bucket.0).min().unwrap_or(1).max(1);
    let limit = 32768.0 * 10f64.powf(f64::from(ask.threshold_db) / 20.0);
    let cells = (length.0 + step - 1).div_euclid(step).max(0) as usize;
    let mut loud = vec![false; cells];
    let mut mark = |from: i64, to: i64| {
        let first = from.div_euclid(step).clamp(0, cells as i64) as usize;
        let end = (to + step - 1).div_euclid(step).clamp(0, cells as i64) as usize;
        loud[first..end.max(first)].fill(true);
    };
    for track in tracks {
        for (i, &peak) in track.peaks.iter().enumerate() {
            if f64::from(peak) >= limit {
                let from = i as i64 * track.bucket.0 + track.later.0;
                mark(from, from + track.bucket.0);
            }
        }
    }
    for word in words {
        mark(word.start.0, word.end.0);
    }
    let mut spans = Vec::new();
    let mut at = 0;
    for run in loud.chunk_by(|a, b| a == b) {
        let start = Ticks(at as i64 * step);
        at += run.len();
        let end = Ticks(at as i64 * step).min(length);
        if !run[0] && end - start >= ask.min && end - start > ask.keep + ask.keep {
            spans.push(start + ask.keep..end - ask.keep);
        }
    }
    spans
}

// Rounded inwards, so that nothing outside the span goes.
fn frames_in(clip: &MappedClip, span: &Range<Ticks>) -> Option<Range<i64>> {
    if span.end <= clip.span.start || span.start >= clip.span.end {
        return None;
    }
    let start = clip.first_frame_from(span.start);
    let end = match span.end >= clip.span.end {
        true => clip.output().end,
        false => clip.first_frame_from(span.end + Ticks(1)) - 1,
    };
    (start < end).then_some(start..end)
}

pub fn review(doc: &EditDocument, words: &[Spoken], cuts: &[Range<i64>]) -> Vec<Part> {
    let map = TimeMap::new(doc);
    let mut parts: Vec<Part> = cuts
        .iter()
        .filter_map(|frames| {
            let (_, clip) = map.clip_at(frames.start)?;
            let source = clip.span.source;
            let span = clip.moment(frames.start)..clip.moment(frames.end).min(clip.span.end);
            let inside = words
                .iter()
                .filter(|w| w.source == source && span.contains(&Ticks((w.start.0 + w.end.0) / 2)));
            Some(Part {
                frames: frames.clone(),
                source,
                words: inside.map(|w| w.id).collect(),
                span,
            })
        })
        .collect();
    parts.sort_by_key(|p| p.frames.start);
    parts
}
