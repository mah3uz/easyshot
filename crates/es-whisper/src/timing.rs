use crate::{Segment, Word};
use es_model::studio::Ticks;

/// Whisper counts time in frames of 10 ms.
pub(crate) const FRAME_SAMPLES: usize = 160;
const FRAME: i64 = Ticks::PER_SECOND / 100;
const QUIET_FRAMES: usize = 10;
const FIRST_WORD_LEAD: usize = 30;
const END_REACH: usize = 50;
const MIN_WORD: i64 = 2 * FRAME;

pub(crate) struct Token {
    pub text: Vec<u8>,
    /// The alignment places a token at its end, so a word starts where the token before it is.
    pub aligned: Option<usize>,
    pub guessed: usize,
    pub probability: f32,
}

pub(crate) struct Sound {
    levels: Vec<f32>,
    quiet_below: f32,
    length: i64,
}

impl Sound {
    pub fn new(samples: &[f32]) -> Sound {
        let levels: Vec<f32> = samples
            .as_chunks::<FRAME_SAMPLES>()
            .0
            .iter()
            .map(|frame| (frame.iter().map(|s| s * s).sum::<f32>() / FRAME_SAMPLES as f32).sqrt())
            .collect();
        let mut sorted = levels.clone();
        sorted.sort_by(f32::total_cmp);
        let level_at = |share: f64| {
            sorted
                .get((sorted.len() as f64 * share) as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let below_speech = 10_f32.powf(-35.0 / 20.0);
        Sound {
            quiet_below: (level_at(0.95) * below_speech).max(level_at(0.10) * 3.0),
            length: samples.len() as i64 * FRAME / FRAME_SAMPLES as i64,
            levels,
        }
    }

    fn is_quiet(&self, frame: usize) -> bool {
        self.levels.get(frame).is_none_or(|l| *l < self.quiet_below)
    }

    fn pause_at(&self, frame: usize) -> bool {
        (frame..frame + QUIET_FRAMES).all(|f| self.is_quiet(f))
    }

    fn word_start(&self, earliest: usize, aligned: usize) -> usize {
        let last = (aligned + 1).min(self.levels.len());
        let (mut start, mut frame) = (earliest, earliest);
        while frame < last {
            if self.pause_at(frame) {
                while frame < self.levels.len() && self.is_quiet(frame) {
                    frame += 1;
                }
                if frame <= last {
                    start = frame;
                }
            }
            frame += 1;
        }
        start
    }

    fn word_end(&self, start: usize, aligned: usize) -> usize {
        let aligned = aligned.max(start);
        let mut spoken = aligned;
        while spoken > start && self.is_quiet(spoken) {
            spoken -= 1;
        }
        if spoken > start && spoken < aligned && self.pause_at(spoken + 1) {
            return spoken + 1;
        }
        (aligned..=aligned + END_REACH)
            .find(|f| self.pause_at(*f))
            .unwrap_or(aligned)
    }
}

struct Draft {
    segment: usize,
    text: Vec<u8>,
    probabilities: Vec<f32>,
    earliest: usize,
    first: usize,
    last: usize,
}

pub(crate) fn segments(tokens: &[Vec<Token>], sound: &Sound, spaced: bool) -> Vec<Segment> {
    let mut drafts: Vec<Draft> = Vec::new();
    let mut before = None;
    for (segment, tokens) in tokens.iter().enumerate() {
        let mut apart = true;
        for (token, speech) in tokens.iter().zip(speech(tokens)) {
            let at = token.aligned.unwrap_or(token.guessed);
            match drafts.last_mut() {
                _ if !speech => apart = true,
                Some(word) if !apart && !starts_word(&word.text, &token.text, spaced) => {
                    word.text.extend_from_slice(&token.text);
                    word.probabilities.push(token.probability);
                    // Punctuation is aligned to the pause after the word, or beyond it.
                    if !token.text.iter().all(u8::is_ascii_punctuation) {
                        word.last = at;
                    }
                }
                _ => {
                    apart = false;
                    drafts.push(Draft {
                        segment,
                        text: token.text.clone(),
                        probabilities: vec![token.probability],
                        earliest: before.unwrap_or(at.saturating_sub(FIRST_WORD_LEAD)),
                        first: at,
                        last: at,
                    });
                }
            }
            before = token.aligned;
        }
    }
    drafts.retain(|word| !word.text.trim_ascii().is_empty());

    let mut spans: Vec<(i64, i64)> = drafts
        .iter()
        .map(|word| {
            let start = sound.word_start(word.earliest, word.first);
            let end = sound.word_end(start, word.last);
            (start as i64 * FRAME, end as i64 * FRAME)
        })
        .collect();
    lay_out(&mut spans, sound.length);

    let mut segments: Vec<Segment> = Vec::new();
    let mut current = None;
    for (word, (start, end)) in drafts.iter().zip(spans) {
        if current != Some(word.segment) {
            current = Some(word.segment);
            segments.push(Segment {
                text: String::new(),
                words: Vec::new(),
            });
        }
        if let Some(segment) = segments.last_mut() {
            let text = String::from_utf8_lossy(&word.text);
            segment.text.push_str(&text);
            segment.words.push(Word {
                text: text.trim().to_owned(),
                start: Ticks(start),
                end: Ticks(end),
                confidence: word.probabilities.iter().sum::<f32>()
                    / word.probabilities.len() as f32,
            });
        }
    }
    for segment in &mut segments {
        segment.text = segment.text.trim().to_owned();
    }
    segments
}

fn starts_word(word: &[u8], token: &[u8], spaced: bool) -> bool {
    if spaced || token.starts_with(b" ") {
        return token.starts_with(b" ");
    }
    // A character can be split over tokens, and punctuation belongs to the word before it.
    std::str::from_utf8(word).is_ok()
        && !std::str::from_utf8(token).is_ok_and(|t| !t.contains(char::is_alphanumeric))
}

fn speech(tokens: &[Token]) -> Vec<bool> {
    let mut speech = vec![true; tokens.len()];
    let text = tokens.iter().flat_map(|t| &t.text).copied();
    let text = text.collect::<Vec<u8>>();
    if let Some(inner) = text
        .trim_ascii()
        .strip_prefix(b"(")
        .and_then(|t| t.strip_suffix(b")"))
        && !inner.contains(&b'(')
    {
        speech.fill(false);
        return speech;
    }
    let mut from = 0;
    while from < tokens.len() {
        let opens = (from == 0 || tokens[from].text.starts_with(b" "))
            && tokens[from].text.trim_ascii_start().starts_with(b"[");
        let close = tokens[from..].iter().position(|t| t.text.contains(&b']'));
        match close {
            Some(length) if opens => {
                speech[from..=from + length].fill(false);
                from += length + 1;
            }
            _ => from += 1,
        }
    }
    speech
}

fn lay_out(spans: &mut [(i64, i64)], length: i64) {
    let count = spans.len() as i64;
    let shortest = MIN_WORD.min(length / count.max(1));
    let mut earliest = 0;
    for (left, (start, _)) in (1..=count).rev().zip(spans.iter_mut()) {
        *start = (*start).clamp(earliest, length - shortest * left);
        earliest = *start + shortest;
    }
    let mut next = length;
    for (start, end) in spans.iter_mut().rev() {
        *end = (*end).clamp(*start + shortest, next);
        next = *start;
    }
}

#[cfg(test)]
#[path = "timing_tests.rs"]
mod tests;
