use crate::time_map::{MappedClip, TimeMap};
use es_model::studio::*;
use std::collections::HashSet;
use std::ops::Range;

const PAD: Ticks = Ticks::from_millis(80);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spoken {
    pub id: WordId,
    pub source: SourceId,
    pub start: Ticks,
    pub end: Ticks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub word: usize,
    pub clip: ClipId,
    pub start: Ticks,
    pub end: Ticks,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CutPlan {
    pub cuts: Vec<Range<i64>>,
    pub cut: Vec<WordId>,
    pub already: Vec<WordId>,
    pub lost: Vec<WordId>,
}

pub fn spoken(doc: &EditDocument, transcript: &Transcript) -> Vec<Spoken> {
    let mut all = Vec::new();
    for said in &transcript.sources {
        let Some(source) = doc.source(said.source) else {
            continue;
        };
        let place = |t: Ticks| (t + source.offsets.mic).clamp(Ticks::ZERO, source.duration);
        let words = said.segments.iter().flat_map(|s| &s.words);
        all.extend(words.map(|w| Spoken {
            id: w.id,
            source: source.id,
            start: place(w.start),
            end: place(w.end),
        }));
    }
    all
}

fn holds(clip: &MappedClip, word: &Spoken) -> bool {
    let middle = Ticks((word.start.0 + word.end.0) / 2);
    clip.span.contains(SourceTime {
        source: word.source,
        at: middle,
    })
}

pub fn shown(map: &TimeMap, words: &[Spoken]) -> Vec<Shown> {
    let mut all = Vec::new();
    for clip in map.clips() {
        let first = map.fps().frame_start(clip.first_frame);
        let last = map.fps().frame_start(clip.output().end);
        let percent = i64::from(clip.speed.percent());
        let out = |t: Ticks| {
            let into = (t - clip.span.start).0.max(0);
            (first + Ticks(into * 100 / percent)).min(last)
        };
        let inside = words.iter().enumerate().filter(|(_, w)| holds(clip, w));
        all.extend(inside.map(|(word, w)| Shown {
            word,
            clip: clip.id,
            start: out(w.start),
            end: out(w.end),
        }));
    }
    all
}

pub fn plan_cut(doc: &EditDocument, words: &[Spoken], chosen: &HashSet<WordId>) -> CutPlan {
    let map = TimeMap::new(doc);
    let visible: Vec<bool> = words
        .iter()
        .map(|w| map.clips().iter().any(|c| holds(c, w)))
        .collect();
    let kept = |i: usize| visible[i] && !chosen.contains(&words[i].id);

    let mut plan = CutPlan::default();
    for (i, w) in words.iter().enumerate() {
        if chosen.contains(&w.id) {
            let list = if visible[i] {
                &mut plan.cut
            } else {
                &mut plan.already
            };
            list.push(w.id);
        }
    }

    // Each run of words that are not kept, with a chosen one in it, becomes one span of its source.
    let mut spans = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let source = words[i].source;
        let mut j = i;
        while j < words.len() && words[j].source == source && !kept(j) {
            j += 1;
        }
        let taken = |k: &usize| visible[*k] && chosen.contains(&words[*k].id);
        let mut taken = (i..j).filter(taken);
        if let Some(from) = taken.next() {
            let to = taken.next_back().unwrap_or(from);
            let before = words[..i].iter().rev().zip((0..i).rev());
            let before = before
                .take_while(|(w, _)| w.source == source)
                .find_map(|(w, k)| kept(k).then_some(w.end));
            let after = words.get(j).filter(|w| w.source == source).map(|w| w.start);
            spans.push(Padded::new(
                source,
                words[from].start..words[to].end,
                before,
                after,
            ));
        }
        i = j.max(i + 1);
    }

    for clip in map.clips() {
        let here = spans.iter().filter(|s| s.source == clip.span.source);
        let frames = here.filter_map(|s| s.frames_in(clip)).collect();
        plan.cuts.extend(joined(clip, map.fps(), frames));
    }
    plan.cuts.reverse();

    plan.lost = words
        .iter()
        .enumerate()
        .filter(|&(i, w)| kept(i) && !survives(&map, w, &plan.cuts))
        .map(|(_, w)| w.id)
        .collect();
    plan
}

struct Padded {
    source: SourceId,
    word: Range<Ticks>,
    wide: Range<Ticks>,
    kept: (Option<Ticks>, Option<Ticks>),
}

impl Padded {
    fn new(
        source: SourceId,
        word: Range<Ticks>,
        before: Option<Ticks>,
        after: Option<Ticks>,
    ) -> Padded {
        let half = |gap: Ticks| Ticks(gap.0.max(0) / 2).min(PAD);
        let start = word.start - before.map_or(PAD, |end| half(word.start - end));
        let end = word.end + after.map_or(PAD, |start| half(start - word.end));
        Padded {
            source,
            wide: start..end,
            word,
            kept: (before, after),
        }
    }

    fn frames_in(&self, clip: &MappedClip) -> Option<Range<i64>> {
        if self.word.end <= clip.span.start || self.word.start >= clip.span.end {
            return None;
        }
        let up = |t: Ticks| clip.first_frame_from(t);
        let down = |t: Ticks| match t >= clip.span.end {
            true => clip.output().end,
            false => clip.first_frame_from(t + Ticks(1)) - 1,
        };
        let mut start = up(self.wide.start).min(down(self.word.start));
        let mut end = down(self.wide.end).max(up(self.word.end));
        if let Some(kept) = self.kept.0 {
            start = start.max(up(kept));
        }
        if let Some(kept) = self.kept.1 {
            end = end.min(down(kept));
        }
        let start = start.max(clip.first_frame);
        let end = end.min(clip.output().end);
        (start < end).then_some(start..end)
    }
}

fn joined(clip: &MappedClip, fps: FrameRate, mut cuts: Vec<Range<i64>>) -> Vec<Range<i64>> {
    let slowest = i64::from(clip.speed.percent().min(100));
    let shortest = i128::from(MIN_CLIP.0) * i128::from(fps.num()) * 100
        / (i128::from(Ticks::PER_SECOND) * i128::from(fps.den()) * i128::from(slowest));
    let shortest = shortest as i64 + 1;
    cuts.sort_by_key(|c| c.start);
    let mut all: Vec<Range<i64>> = Vec::new();
    for mut cut in cuts {
        if cut.start - clip.first_frame < shortest {
            cut.start = clip.first_frame;
        }
        match all.last_mut() {
            Some(last) if cut.start - last.end < shortest => last.end = last.end.max(cut.end),
            _ => all.push(cut),
        }
    }
    if let Some(last) = all.last_mut()
        && clip.output().end - last.end < shortest
    {
        last.end = clip.output().end;
    }
    all
}

fn survives(map: &TimeMap, word: &Spoken, cuts: &[Range<i64>]) -> bool {
    let middle = Ticks((word.start.0 + word.end.0) / 2);
    let mut clips = map.clips().iter().filter(|c| holds(c, word)).peekable();
    // A word already cut away is not lost by this.
    clips.peek().is_none()
        || clips.any(|c| {
            let frame = c.first_frame_from(middle).min(c.output().end - 1);
            !cuts.iter().any(|cut| cut.contains(&frame))
        })
}
