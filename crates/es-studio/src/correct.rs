use es_model::studio::{Transcript, TranscriptWord, WordId};
use std::collections::HashMap;

const PUNCTUATION: &str = ".,;:!?…\"'()[]{}<>“”‘’«»-–—¿¡。．！？、，；：「」『』（）،؛؟۔।";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub match_case: bool,
}

/// A run of words, from the part `from` of the first to before the part `to` of the last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub words: Vec<WordId>,
    from: usize,
    to: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Undo(Vec<(WordId, String, Option<String>)>);

impl Undo {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    pub back: Undo,
    pub again: Undo,
}

fn is_punctuation(c: char) -> bool {
    PUNCTUATION.contains(c)
}

pub fn find(transcript: &Transcript, text: &str, options: FindOptions) -> Vec<Match> {
    let bare = |token: &str| {
        let token = token.trim_matches(is_punctuation);
        match options.match_case {
            true => token.to_owned(),
            false => token.to_lowercase(),
        }
    };
    let wanted: Vec<String> = text.split_whitespace().map(bare).collect();
    let wanted: Vec<String> = wanted.into_iter().filter(|t| !t.is_empty()).collect();
    let mut found = Vec::new();
    if wanted.is_empty() {
        return found;
    }
    for source in &transcript.sources {
        let mut said = Vec::new();
        for word in source.segments.iter().flat_map(|s| &s.words) {
            let tokens = word.text.split_whitespace().enumerate();
            said.extend(tokens.map(|(i, t)| (bare(t), word.id, i)));
        }
        let mut at = 0;
        while let Some(here) = said.get(at..at + wanted.len()) {
            if !here.iter().map(|t| &t.0).eq(&wanted) {
                at += 1;
                continue;
            }
            let mut words: Vec<WordId> = here.iter().map(|t| t.1).collect();
            words.dedup();
            let (from, to) = (here[0].2, here[here.len() - 1].2 + 1);
            found.push(Match { words, from, to });
            at += wanted.len();
        }
    }
    found
}

/// Times and ids stay. A word left without text goes with the word before it.
pub fn replace(transcript: &mut Transcript, matches: &[Match], text: &str) -> Undo {
    let mut words = words_of(transcript);
    let mut undo = Undo::default();
    // From the last, so that a word two matches share keeps the places of the earlier one.
    for found in matches.iter().rev() {
        let old: Vec<&str> = found
            .words
            .iter()
            .filter_map(|id| words.get(id).map(|w| w.text.as_str()))
            .collect();
        if old.len() != found.words.len() {
            continue;
        }
        let new = spread(&old, found.from, found.to, text);
        for (id, new) in found.words.iter().zip(new) {
            if let Some(word) = words.get_mut(id) {
                set(word, new, &mut undo);
            }
        }
    }
    undo
}

pub fn correct(transcript: &mut Transcript, id: WordId, text: &str) -> Option<Undo> {
    let mut words = words_of(transcript);
    let mut undo = Undo::default();
    let text: Vec<&str> = text.split_whitespace().collect();
    set(words.get_mut(&id)?, text.join(" "), &mut undo);
    Some(undo)
}

/// Words that follow each other now say `text`, exactly as it is. The words it keeps stay in place.
pub fn correct_run(transcript: &mut Transcript, ids: &[WordId], text: &str) -> Undo {
    let mut words = words_of(transcript);
    let mut undo = Undo::default();
    let old: Vec<String> = ids
        .iter()
        .filter_map(|id| words.get(id).map(|w| w.text.clone()))
        .collect();
    if old.is_empty() || old.len() != ids.len() {
        return undo;
    }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for (id, new) in ids.iter().zip(rewritten(&old, &tokens)) {
        if let Some(word) = words.get_mut(id) {
            set(word, new, &mut undo);
        }
    }
    undo
}

pub fn take_back(transcript: &mut Transcript, undo: &Undo) -> Undo {
    let mut words = words_of(transcript);
    let mut again = Undo::default();
    for (id, text, heard) in undo.0.iter().rev() {
        if let Some(word) = words.get_mut(id) {
            again.0.push((*id, word.text.clone(), word.heard.clone()));
            word.text.clone_from(text);
            word.heard.clone_from(heard);
        }
    }
    again
}

fn rewritten(old: &[String], tokens: &[&str]) -> Vec<String> {
    let said: Vec<Vec<&str>> = old.iter().map(|w| w.split_whitespace().collect()).collect();
    let mut first = 0;
    let mut from = 0;
    while let Some(word) = said.get(first)
        && tokens[from..].starts_with(word)
    {
        first += 1;
        from += word.len();
    }
    let mut last = said.len();
    let mut to = tokens.len();
    while last > first && tokens[from..to].ends_with(&said[last - 1]) {
        last -= 1;
        to -= said[last].len();
    }
    // What is only added has no word of its own, so it goes with a word beside it.
    if first == last && from < to {
        if first > 0 {
            first -= 1;
            from -= said[first].len();
        } else {
            last += 1;
            to += said[first].len();
        }
    }
    let mut new = old.to_vec();
    let middle: Vec<String> = tokens[from..to].iter().map(|t| (*t).to_owned()).collect();
    for (word, text) in new[first..last]
        .iter_mut()
        .zip(shared_out(&middle, last - first))
    {
        *word = text;
    }
    new
}

fn shared_out(tokens: &[String], words: usize) -> Vec<String> {
    (0..words)
        .map(|i| match i + 1 < words {
            true => tokens.get(i).cloned().unwrap_or_default(),
            false => tokens.get(i..).unwrap_or_default().join(" "),
        })
        .collect()
}

fn words_of(transcript: &mut Transcript) -> HashMap<WordId, &mut TranscriptWord> {
    let segments = transcript.sources.iter_mut().flat_map(|s| &mut s.segments);
    let words = segments.flat_map(|s| &mut s.words);
    words.map(|w| (w.id, w)).collect()
}

fn set(word: &mut TranscriptWord, text: String, undo: &mut Undo) {
    if word.text == text {
        return;
    }
    undo.0
        .push((word.id, word.text.clone(), word.heard.clone()));
    word.correct(text);
}

fn spread(old: &[&str], from: usize, to: usize, text: &str) -> Vec<String> {
    let first: Vec<&str> = old[0].split_whitespace().collect();
    let last: Vec<&str> = old[old.len() - 1].split_whitespace().collect();
    let end = to.min(last.len());
    let lead = first.get(from).map_or("", |t| {
        &t[..t.len() - t.trim_start_matches(is_punctuation).len()]
    });
    let trail = end
        .checked_sub(1)
        .and_then(|i| last.get(i))
        .map_or("", |t| &t[t.trim_end_matches(is_punctuation).len()..]);

    let mut tokens: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
    if tokens.is_empty() {
        tokens.push(String::new());
    }
    // Punctuation that was typed wins over what was there.
    if !tokens[0].starts_with(is_punctuation) {
        tokens[0].insert_str(0, lead);
    }
    if let Some(token) = tokens.last_mut()
        && !token.ends_with(is_punctuation)
    {
        token.push_str(trail);
    }

    let mut new = shared_out(&tokens, old.len());
    let join = |parts: &[&str]| parts.join(" ");
    let (prefix, suffix) = (join(&first[..from.min(first.len())]), join(&last[end..]));
    let beside = |a: &str, b: &str| format!("{a} {b}").trim().to_owned();
    new[0] = beside(&prefix, &new[0]);
    let n = new.len() - 1;
    new[n] = beside(&new[n], &suffix);
    new
}
