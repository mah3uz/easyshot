use crate::frame_plan::EDGE_MARGIN;
use crate::time_map::TimeMap;
use crate::words::{Shown, Spoken, shown, spoken};
use es_geom::Point;
use es_model::background::Alignment;
use es_model::studio::*;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fmt::Write;
use unicode_segmentation::UnicodeSegmentation;

const PAUSE: Ticks = Ticks::from_millis(700);
const SHORTEST: Ticks = Ticks::from_millis(1000);
const MOST_SPEECH_CUT: Ticks = Ticks::from_millis(1000);
/// Of one character, at 20 characters a second.
const READING_TIME: Ticks = Ticks::from_millis(50);
const LONGEST_LINE: u32 = 100;
const MOST_LINES: u32 = 5;
const MILLISECOND: Ticks = Ticks::from_millis(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start: Ticks,
    pub end: Ticks,
    pub lines: Vec<Vec<CueWord>>,
}

/// A word of the transcript, or a part of one that has a space in it or is longer than a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueWord {
    pub id: WordId,
    pub text: String,
    pub start: Ticks,
    pub end: Ticks,
}

impl Cue {
    pub fn text(&self) -> String {
        let mut text = String::new();
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                text.push('\n');
            }
            for (j, word) in line.iter().enumerate() {
                if j > 0 && space_between(&text, &word.text) {
                    text.push(' ');
                }
                text.push_str(&word.text);
            }
        }
        text
    }

    pub fn is_seen(&self) -> bool {
        self.end - self.start >= MILLISECOND
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stop {
    None,
    Comma,
    Sentence,
}

struct Piece {
    word: CueWord,
    width: usize,
    space: usize,
    stop: Stop,
    /// Nothing said before it can be in its cue.
    apart: bool,
}

/// Captions in output time, whether or not the document shows them.
pub fn cues(doc: &EditDocument, map: &TimeMap, transcript: &Transcript) -> Vec<Cue> {
    let style = &doc.captions.style;
    let longest = style.max_chars.clamp(1, LONGEST_LINE) as usize;
    let most = style.max_lines.clamp(1, MOST_LINES) as usize;
    let pieces = pieces(doc, map, transcript, longest);

    let mut cues: Vec<Cue> = Vec::new();
    for run in pieces.chunk_by(|_, next| !next.apart) {
        let mut rest = run;
        while !rest.is_empty() {
            let (cue, after) = rest.split_at(cue_length(rest, longest, most));
            cues.extend(laid_out(cue, longest));
            rest = after;
        }
    }
    let mut next = map.length();
    for cue in cues.iter_mut().rev() {
        let read = cue.text().graphemes(true).filter(|c| *c != "\n").count() as i64;
        let read = Ticks(read * READING_TIME.0);
        cue.end = cue.end.max(cue.start + read.max(SHORTEST)).min(next);
        next = cue.start;
    }
    cues.retain(Cue::is_seen);
    cues
}

fn pieces(
    doc: &EditDocument,
    map: &TimeMap,
    transcript: &Transcript,
    longest: usize,
) -> Vec<Piece> {
    let said = transcript.sources.iter().flat_map(|s| &s.segments);
    let texts: HashMap<WordId, &str> = said
        .flat_map(|s| &s.words)
        .map(|w| (w.id, w.text.as_str()))
        .collect();
    let words = spoken(doc, transcript);
    let played = shown(map, &words);

    let mut pieces: Vec<Piece> = Vec::new();
    let mut before: Option<&Shown> = None;
    let mut apart = true;
    for now in &played {
        let word = &words[now.word];
        apart |= before.is_none_or(|before| goes_on_elsewhere(&words, before, now));
        before = Some(now);
        if word.joined
            && !apart
            && let Some(last) = pieces.last_mut()
        {
            last.word.end = last.word.end.max(now.end);
        }
        let parts = parts(texts.get(&word.id).copied().unwrap_or_default(), longest);
        // Its microphone offset can move a word out of its source.
        if parts.is_empty() || word.start == word.end {
            continue;
        }
        let whole: usize = parts.iter().map(|(_, width)| width).sum();
        let length = (now.end - now.start).0;
        let at = |width: usize| now.start + Ticks(length * width as i64 / whole as i64);
        let mut passed = 0;
        for (text, width) in parts {
            let (start, end) = (at(passed), at(passed + width));
            passed += width;
            let last = pieces.last_mut();
            let mut space = 0;
            if let Some(last) = last {
                space = usize::from(space_between(&last.word.text, &text));
                apart |= start - last.word.end >= PAUSE;
                if last.stop == Stop::Sentence && text.starts_with(char::is_lowercase) {
                    last.stop = Stop::None;
                }
            }
            pieces.push(Piece {
                width,
                space,
                stop: stop(&text),
                apart: std::mem::take(&mut apart),
                word: CueWord {
                    id: word.id,
                    text,
                    start,
                    end,
                },
            });
        }
    }
    pieces
}

fn goes_on_elsewhere(words: &[Spoken], before: &Shown, now: &Shown) -> bool {
    if words[before.word].source != words[now.word].source || now.word <= before.word {
        return true;
    }
    let cut = &words[before.word + 1..now.word];
    cut.iter().map(|w| (w.end - w.start).0).sum::<i64>() > MOST_SPEECH_CUT.0
}

fn parts(text: &str, longest: usize) -> Vec<(String, usize)> {
    let mut parts = Vec::new();
    for text in text.split(|c: char| c.is_whitespace() || c.is_control()) {
        let characters: Vec<&str> = text.graphemes(true).collect();
        let lines = characters.chunks(longest);
        parts.extend(lines.map(|line| (line.concat(), line.len())));
    }
    parts
}

fn stop(text: &str) -> Stop {
    let text = text.trim_end_matches(['"', '\'', '”', '’', '»', ')', ']', '」', '』', '）']);
    match text.chars().next_back() {
        Some('.' | '!' | '?' | '…' | '。' | '．' | '！' | '？' | '؟' | '۔' | '।' | '။' | '។') => {
            Stop::Sentence
        }
        Some(',' | ';' | ':' | '、' | '，' | '；' | '：' | '،' | '؛') => Stop::Comma,
        _ => Stop::None,
    }
}

pub fn ends_sentence(text: &str) -> bool {
    stop(text) == Stop::Sentence
}

fn fitting(pieces: &[Piece], longest: usize, most: usize) -> usize {
    let (mut line, mut used) = (1, 0);
    for (i, piece) in pieces.iter().enumerate() {
        let more = piece.space + piece.width;
        if used > 0 && used + more <= longest {
            used += more;
            continue;
        }
        if used > 0 {
            line += 1;
        }
        if line > most {
            return i;
        }
        used = piece.width;
    }
    pieces.len()
}

fn cue_length(run: &[Piece], longest: usize, most: usize) -> usize {
    let fits = fitting(run, longest, most);
    let start = run[0].word.start;
    let stops = |stop| {
        (1..=fits).filter(move |&n| {
            let next = run.get(n);
            run[n - 1].stop == stop && next.is_none_or(|p| p.word.start - start >= SHORTEST)
        })
    };
    stops(Stop::Sentence)
        .next()
        .or_else(|| (fits == run.len()).then_some(fits))
        .or_else(|| stops(Stop::Comma).next_back())
        .unwrap_or(fits)
}

fn laid_out(pieces: &[Piece], longest: usize) -> Option<Cue> {
    let (first, last) = (pieces.first()?, pieces.last()?);
    let mut lines = Vec::new();
    let mut rest = pieces;
    let mut left = (1..).find(|&n| fitting(pieces, longest, n) == pieces.len())?;
    while left > 1 {
        let whole: usize = rest.iter().map(|p| p.width).sum();
        let mut width = 0;
        let mut best = None;
        for n in 1..rest.len() {
            width += rest[n - 1].width;
            if fitting(&rest[..n], longest, 1) < n {
                break;
            }
            if fitting(&rest[n..], longest, left - 1) == rest.len() - n {
                let uneven = (width * left).abs_diff(whole);
                best = best.max(Some((rest[n - 1].stop, Reverse(uneven), Reverse(n))));
            }
        }
        let (_, _, Reverse(n)) = best?;
        let (line, after) = rest.split_at(n);
        lines.push(line);
        rest = after;
        left -= 1;
    }
    lines.push(rest);
    let words = |line: &[Piece]| line.iter().map(|p| p.word.clone()).collect();
    Some(Cue {
        start: first.word.start,
        end: last.word.end,
        lines: lines.into_iter().map(words).collect(),
    })
}

pub(crate) struct Captions {
    cues: Vec<Cue>,
    style: CaptionStyle,
}

impl Captions {
    pub fn new(doc: &EditDocument, map: &TimeMap, transcript: &Transcript) -> Captions {
        Captions {
            cues: cues(doc, map, transcript),
            style: doc.captions.style.clone(),
        }
    }

    pub fn layer(&self, now: Ticks, size: (u32, u32), unit: f64) -> Option<CaptionLayer> {
        let after = self.cues.partition_point(|c| c.start <= now);
        let cue = &self.cues[after.checked_sub(1)?];
        if now >= cue.end {
            return None;
        }
        let style = &self.style;
        let spoken = style.spoken_word_color.and_then(|_| cue.said_at(now));
        let mut words = 0..;
        let lines = cue.lines.iter().map(|line| {
            let line = line.iter().zip(&mut words);
            line.map(|(word, n)| CaptionWord {
                text: word.text.clone(),
                spoken: spoken == Some(n),
            })
            .collect()
        });
        let (width, height) = (f64::from(size.0), f64::from(size.1));
        let margin = EDGE_MARGIN * unit;
        let (at, y) = match style.position {
            CaptionPosition::Top => (Alignment::Top, margin),
            CaptionPosition::Middle => (Alignment::Center, height / 2.0),
            CaptionPosition::Bottom => (Alignment::Bottom, height - margin),
        };
        Some(CaptionLayer {
            lines: lines.collect(),
            anchor: Anchor {
                point: Point::new(width / 2.0, y),
                at,
            },
            font_family: style.font_family.clone(),
            font_size: style.size * width.min(height),
            color: style.color,
            spoken_color: style.spoken_word_color.unwrap_or(style.color),
            background: style.background,
            opacity: 1.0,
        })
    }
}

impl Cue {
    /// A word is lit until the next one starts, so that short gaps do not flicker.
    fn said_at(&self, now: Ticks) -> Option<usize> {
        let words = || self.lines.iter().flatten();
        let n = words()
            .take_while(|w| w.start <= now)
            .count()
            .checked_sub(1)?;
        let is_over = words().next_back().is_none_or(|last| now >= last.end);
        (!is_over).then_some(n)
    }
}

pub fn srt(cues: &[Cue]) -> String {
    let mut text = String::new();
    for (i, cue) in cues.iter().enumerate() {
        let (start, end) = (clock(cue.start, ','), clock(cue.end, ','));
        let _ = write!(text, "{}\n{start} --> {end}\n{}\n\n", i + 1, cue.text());
    }
    text
}

pub fn vtt(cues: &[Cue]) -> String {
    let mut text = "WEBVTT\n\n".to_owned();
    for cue in cues {
        let (start, end) = (clock(cue.start, '.'), clock(cue.end, '.'));
        let said = cue.text().replace('&', "&amp;");
        let said = said.replace('<', "&lt;").replace('>', "&gt;");
        let _ = write!(text, "{start} --> {end}\n{said}\n\n");
    }
    text
}

fn clock(at: Ticks, point: char) -> String {
    let ms = (at.0 + MILLISECOND.0 / 2) / MILLISECOND.0;
    let (h, m, s) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60);
    format!("{h:02}:{m:02}:{s:02}{point}{:03}", ms % 1000)
}
