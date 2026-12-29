use es_model::studio::{
    ClipId, EditDocument, FrameRate, SourceId, Ticks, Transcript, WordId, space_between,
};
use es_studio::{Shown, Spoken, TimeMap, ends_sentence, shown, spoken};
use gpui::SharedString;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

const PAUSE: Ticks = Ticks::from_millis(1500);
/// A word stays marked over a gap as short as this, so that the mark does not flicker.
const SHORT_GAP: Ticks = Ticks::from_millis(700);
const ENOUGH: usize = 160;
const MOST: usize = 360;
const MOST_TOLD: usize = 12;

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub id: WordId,
    pub clip: ClipId,
    pub text: SharedString,
    pub start: Ticks,
    pub end: Ticks,
    pub has_space_after: bool,
}

/// The first and the last of the words of a caption, each with a moment at which it is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WordRun {
    pub first: (WordId, Ticks),
    pub last: (WordId, Ticks),
}

pub(crate) fn frame_from(fps: FrameRate, t: Ticks) -> i64 {
    let frame = fps.frame_at(t);
    frame + i64::from(fps.frame_start(frame) < t)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    pub words: Range<usize>,
    pub is_right_to_left: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub words: usize,
    pub said: String,
}

#[derive(Debug, Default)]
pub struct Text {
    pub words: Vec<Word>,
    pub paragraphs: Vec<Paragraph>,
    /// By the word they are in front of; one past the last word is the end.
    pub cuts: BTreeMap<usize, Cut>,
    first_place: HashMap<WordId, usize>,
}

struct Said<'a> {
    words: &'a [Spoken],
    texts: Vec<&'a str>,
}

impl Said<'_> {
    fn is_blank(&self, i: usize) -> bool {
        self.texts[i].trim().is_empty()
    }

    fn source(&self, i: usize) -> Option<SourceId> {
        self.words.get(i).map(|w| w.source)
    }

    fn cut(&self, gone: &[usize]) -> Option<Cut> {
        let gone: Vec<&str> = gone
            .iter()
            .filter(|i| !self.is_blank(**i))
            .map(|i| self.texts[*i])
            .collect();
        let mut said = gone[..gone.len().min(MOST_TOLD)].join(" ");
        if gone.len() > MOST_TOLD {
            said.push('…');
        }
        (!gone.is_empty()).then_some(Cut {
            words: gone.len(),
            said,
        })
    }

    fn gone_between(
        &self,
        before: Option<usize>,
        after: Option<usize>,
        is_shown: &HashSet<usize>,
    ) -> Vec<usize> {
        if let (Some(a), Some(b)) = (before, after)
            && self.source(a) == self.source(b)
            && a < b
        {
            return (a + 1..b).collect();
        }
        let is_gone =
            |i: &usize, of: usize| self.source(*i) == self.source(of) && !is_shown.contains(i);
        let next = before.into_iter().flat_map(|a| {
            let next = a + 1..self.words.len();
            next.take_while(move |i| is_gone(i, a))
        });
        let last = after.into_iter().flat_map(|b| {
            let last = (0..b).rev();
            last.take_while(move |i| is_gone(i, b))
        });
        let mut last: Vec<usize> = last.collect();
        last.reverse();
        let mut gone: Vec<usize> = next.collect();
        gone.extend(last);
        gone.dedup();
        gone
    }
}

fn is_right_to_left(text: &str) -> bool {
    let first = text.chars().find(|c| c.is_alphabetic());
    first.is_some_and(|c| {
        matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
    })
}

impl Text {
    pub fn new(document: &EditDocument, transcript: &Transcript) -> Text {
        let words = spoken(document, transcript);
        let said = transcript.sources.iter().flat_map(|s| &s.segments);
        let texts: HashMap<WordId, &str> = said
            .flat_map(|s| &s.words)
            .map(|w| (w.id, w.text.as_str()))
            .collect();
        let texts = words
            .iter()
            .map(|w| texts.get(&w.id).copied().unwrap_or(""));
        let said = Said {
            texts: texts.collect(),
            words: &words,
        };
        let mut played = shown(&TimeMap::new(document), &words);
        let is_shown: HashSet<usize> = played.iter().map(|s| s.word).collect();
        played.retain(|s| !said.is_blank(s.word));

        let mut text = Text::default();
        text.lay_out(&said, &played, &is_shown);
        text
    }

    fn lay_out(&mut self, said: &Said, played: &[Shown], is_shown: &HashSet<usize>) {
        let mut before: Option<&Shown> = None;
        let mut first = 0;
        let mut length = 0;
        for (i, now) in played.iter().enumerate() {
            let text = said.texts[now.word].trim();
            if let Some(before) = before {
                let last = said.texts[before.word];
                let is_elsewhere =
                    said.source(before.word) != said.source(now.word) || now.word <= before.word;
                let is_long = length >= MOST || (length >= ENOUGH && ends_sentence(last));
                if is_elsewhere || is_long || now.start - before.end >= PAUSE {
                    self.end_paragraph(first..i);
                    (first, length) = (i, 0);
                }
                self.words[i - 1].has_space_after = space_between(last, text);
            }
            let gone = said.gone_between(before.map(|b| b.word), Some(now.word), is_shown);
            self.cuts.extend(said.cut(&gone).map(|cut| (i, cut)));
            length += text.chars().count() + 1;
            let id = said.words[now.word].id;
            self.first_place.entry(id).or_insert(i);
            self.words.push(Word {
                id,
                clip: now.clip,
                text: text.to_owned().into(),
                start: now.start,
                end: now.end,
                has_space_after: true,
            });
            before = Some(now);
        }
        if let Some(last) = before {
            let gone = said.gone_between(Some(last.word), None, is_shown);
            let end = self.words.len();
            self.cuts.extend(said.cut(&gone).map(|cut| (end, cut)));
            self.end_paragraph(first..end);
        }
    }

    fn end_paragraph(&mut self, words: Range<usize>) {
        self.paragraphs.push(Paragraph {
            is_right_to_left: is_right_to_left(&self.words[words.start].text),
            words,
        });
    }

    pub fn paragraph_of(&self, word: usize) -> usize {
        let after = self.paragraphs.partition_point(|p| p.words.start <= word);
        after.saturating_sub(1)
    }

    pub fn is_one_paragraph(&self, words: &Range<usize>) -> bool {
        self.paragraph_of(words.start) == self.paragraph_of(words.end.saturating_sub(1))
    }

    pub fn spoken_at(&self, now: Ticks) -> Option<usize> {
        let after = self.words.partition_point(|w| w.start <= now);
        let word = after.checked_sub(1)?;
        let end = self.words[word].end;
        let next = self.words.get(after).map_or(end, |next| next.start);
        (now < end.max(next.min(end + SHORT_GAP))).then_some(word)
    }

    pub fn place(&self, id: WordId) -> Option<usize> {
        self.first_place.get(&id).copied()
    }

    pub(crate) fn words_of(&self, run: &WordRun) -> Option<Range<usize>> {
        let place = |(id, at): (WordId, Ticks)| {
            let after = self.words.partition_point(|w| w.start <= at);
            self.words[..after].iter().rposition(|w| w.id == id)
        };
        let (first, last) = (place(run.first)?, place(run.last)?);
        (first <= last).then_some(first..last + 1)
    }

    pub(crate) fn said(&self, words: Range<usize>) -> String {
        let mut said = String::new();
        for (i, word) in self.words[words.clone()].iter().enumerate() {
            said.push_str(&word.text);
            if word.has_space_after && i + 1 < words.len() {
                said.push(' ');
            }
        }
        said
    }

    /// A video can be on the timeline twice, and then so are its words.
    pub(crate) fn places(&self, words: Range<usize>) -> impl Iterator<Item = (WordId, ClipId)> {
        self.words[words].iter().map(|w| (w.id, w.clip))
    }

    pub fn ids(&self, words: Range<usize>) -> Vec<WordId> {
        self.words[words].iter().map(|w| w.id).collect()
    }

    pub fn is_same_words(&self, other: &Text) -> bool {
        let words = |text: &Text| -> Vec<_> { text.words.iter().map(|w| (w.id, w.clip)).collect() };
        words(self) == words(other)
    }

    fn looks_like(&self, own: &Paragraph, other: &Text, theirs: &Paragraph) -> bool {
        let words = self.words[own.words.clone()].iter();
        let theirs_words = other.words[theirs.words.clone()].iter();
        let is_last = |text: &Text, p: &Paragraph| p.words.end == text.words.len();
        let cuts = |text: &Text, p: &Paragraph| -> Vec<usize> {
            let cuts = text.cuts.range(p.words.start..=p.words.end);
            cuts.map(|(at, _)| at - p.words.start).collect()
        };
        words.map(|w| &w.text).eq(theirs_words.map(|w| &w.text))
            && cuts(self, own) == cuts(other, theirs)
            && is_last(self, own) == is_last(other, theirs)
    }

    pub fn changed_from(&self, old: &Text) -> (Range<usize>, usize) {
        let pairs = self.paragraphs.iter().zip(&old.paragraphs);
        let same = pairs.take_while(|(new, was)| self.looks_like(new, old, was));
        let first = same.count();
        let most = self.paragraphs.len().min(old.paragraphs.len()) - first;
        let pairs = self
            .paragraphs
            .iter()
            .rev()
            .zip(old.paragraphs.iter().rev());
        let same = pairs
            .take(most)
            .take_while(|(new, was)| self.looks_like(new, old, was));
        let last = same.count();
        let new = self.paragraphs.len() - last - first;
        (first..old.paragraphs.len() - last, new)
    }
}
