use crate::time_map::{MappedClip, TimeMap};
use es_model::studio::*;
use std::collections::HashSet;
use std::ops::Range;

const PAD: Ticks = Ticks::from_millis(80);
const JOINED: Ticks = Ticks::from_millis(1000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spoken {
    pub id: WordId,
    pub source: SourceId,
    pub start: Ticks,
    pub end: Ticks,
    /// It has no text of its own, so it is cut and captioned with the word before it.
    pub joined: bool,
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
        let mut until = None;
        all.extend(words.map(|w| {
            let near = until.is_some_and(|end| w.start - end <= JOINED);
            until = Some(w.end);
            Spoken {
                id: w.id,
                source: source.id,
                start: place(w.start),
                end: place(w.end),
                joined: near && w.text.trim().is_empty(),
            }
        }));
    }
    all
}

pub struct Fillers {
    pub words: HashSet<WordId>,
    pub other_language: Vec<SourceId>,
}

pub fn fillers(transcript: &Transcript, list: Option<&[String]>) -> Fillers {
    let phrases: Option<Vec<Vec<String>>> = list.map(|list| {
        let tokens = |entry: &String| entry.split_whitespace().map(bare).collect();
        let phrases = list.iter().map(tokens);
        phrases.filter(|p: &Vec<String>| !p.is_empty()).collect()
    });
    let mut found = Fillers {
        words: HashSet::new(),
        other_language: Vec::new(),
    };
    for source in &transcript.sources {
        let said: Vec<(WordId, String)> = source
            .segments
            .iter()
            .flat_map(|s| &s.words)
            .map(|w| (w.id, bare(&w.text)))
            .collect();
        match &phrases {
            Some(phrases) => {
                for phrase in phrases {
                    let here = said.windows(phrase.len());
                    let here = here.filter(|w| w.iter().map(|(_, t)| t).eq(phrase));
                    found.words.extend(here.flatten().map(|&(id, _)| id));
                }
            }
            None if source.language.to_lowercase().starts_with("en") => {
                let here = said.iter().filter(|(_, t)| is_filler(t));
                found.words.extend(here.map(|&(id, _)| id));
            }
            None => found.other_language.push(source.source),
        }
    }
    found
}

fn bare(word: &str) -> String {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    word.to_lowercase()
}

fn drawn_out(word: &str, letters: &str) -> bool {
    let mut rest = word;
    letters.chars().all(|letter| {
        let shorter = rest.trim_start_matches(letter);
        let found = shorter.len() < rest.len();
        rest = shorter;
        found
    }) && rest.is_empty()
}

fn is_filler(word: &str) -> bool {
    ["um", "uh", "uhm", "erm", "ehm"]
        .iter()
        .any(|letters| drawn_out(word, letters))
        || (drawn_out(word, "er") && word != "err")
        || (drawn_out(word, "hm") && word.matches('m').count() > 1)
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
    let mut chosen = chosen.clone();
    for pair in words.windows(2) {
        if pair[1].joined && chosen.contains(&pair[0].id) {
            chosen.insert(pair[1].id);
        }
    }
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
        plan.cuts
            .extend(joined(clip, map.fps(), frames, &|_| false));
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

pub(crate) fn joined(
    clip: &MappedClip,
    fps: FrameRate,
    mut cuts: Vec<Range<i64>>,
    stays: &dyn Fn(Range<i64>) -> bool,
) -> Vec<Range<i64>> {
    let slowest = i64::from(clip.speed.percent().min(100));
    let shortest = i128::from(MIN_CLIP.0) * i128::from(fps.num()) * 100
        / (i128::from(Ticks::PER_SECOND) * i128::from(fps.den()) * i128::from(slowest));
    let shortest = shortest as i64 + 1;
    cuts.sort_by_key(|c| c.start);
    let mut all: Vec<Range<i64>> = Vec::new();
    for mut cut in cuts {
        let from = all.last().map_or(clip.first_frame, |last| last.end);
        if cut.start - from < shortest {
            if stays(from..cut.start) {
                cut.start = from + shortest;
                if cut.start >= cut.end {
                    continue;
                }
            } else if let Some(last) = all.last_mut() {
                last.end = last.end.max(cut.end);
                continue;
            } else {
                cut.start = clip.first_frame;
            }
        }
        all.push(cut);
    }
    let end = clip.output().end;
    if let Some(last) = all.last_mut()
        && end - last.end < shortest
    {
        if stays(last.end..end) {
            last.end = end - shortest;
            if last.is_empty() {
                all.pop();
            }
        } else {
            last.end = end;
        }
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
