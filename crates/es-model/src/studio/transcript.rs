use super::ids::{IdCounter, ItemId, SourceId, WordId};
use super::time::Ticks;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Transcript {
    pub next_word: IdCounter,
    pub sources: Vec<SourceTranscript>,
}

/// Times are the source's own, before its microphone offset is applied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SourceTranscript {
    pub source: SourceId,
    pub duration: Ticks,
    pub language: String,
    pub model: String,
    pub segments: Vec<TranscriptSegment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptSegment {
    pub words: Vec<TranscriptWord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptWord {
    pub id: WordId,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heard: Option<String>,
    pub start: Ticks,
    pub end: Ticks,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BadTranscript {
    #[error("next_word is {0}; use a number from 1 to {max}", max = IdCounter::MAX)]
    Counter(u64),
    #[error("{0} has two transcripts")]
    SourceTwice(SourceId),
    #[error("{source_id} is {duration} long, which is no length for a source")]
    Duration {
        source_id: SourceId,
        duration: Ticks,
    },
    #[error("{0} is used twice")]
    IdTwice(WordId),
    #[error("{id} was never given out; next_word is {next_word}")]
    IdNotGiven { id: WordId, next_word: u64 },
    #[error("{id} runs from {start} to {end}, outside its source or backwards")]
    Time {
        id: WordId,
        start: Ticks,
        end: Ticks,
    },
    #[error("{0} starts before the word in front of it ends")]
    Overlap(WordId),
    #[error("{id} has the confidence {confidence}; use a number from 0 to 1")]
    Confidence { id: WordId, confidence: f32 },
    #[error("{0} repeats its text as what was heard")]
    HeardIsText(WordId),
}

impl Transcript {
    pub fn source(&self, id: SourceId) -> Option<&SourceTranscript> {
        self.sources.iter().find(|s| s.source == id)
    }

    pub fn check(&self) -> Result<(), BadTranscript> {
        let next_word = self.next_word.next_number();
        if !(1..=IdCounter::MAX).contains(&next_word) {
            return Err(BadTranscript::Counter(next_word));
        }
        let (mut sources, mut ids) = (HashSet::new(), HashSet::new());
        for s in &self.sources {
            let (source_id, duration) = (s.source, s.duration);
            if !sources.insert(source_id) {
                return Err(BadTranscript::SourceTwice(source_id));
            }
            if !(Ticks(1)..=Ticks::MAX).contains(&duration) {
                return Err(BadTranscript::Duration {
                    source_id,
                    duration,
                });
            }
            let mut spoken_until = Ticks::ZERO;
            for word in s.segments.iter().flat_map(|segment| &segment.words) {
                let &TranscriptWord { id, start, end, .. } = word;
                if id.number() >= next_word {
                    return Err(BadTranscript::IdNotGiven { id, next_word });
                }
                if !ids.insert(id) {
                    return Err(BadTranscript::IdTwice(id));
                }
                if start < Ticks::ZERO || end <= start || end > duration {
                    return Err(BadTranscript::Time { id, start, end });
                }
                if start < spoken_until {
                    return Err(BadTranscript::Overlap(id));
                }
                spoken_until = end;
                let confidence = word.confidence;
                if !(0.0..=1.0).contains(&confidence) {
                    return Err(BadTranscript::Confidence { id, confidence });
                }
                if word.heard.as_ref() == Some(&word.text) {
                    return Err(BadTranscript::HeardIsText(id));
                }
            }
        }
        Ok(())
    }
}

impl TranscriptWord {
    pub fn correct(&mut self, text: String) {
        let old = std::mem::replace(&mut self.text, text);
        let heard = self.heard.take().unwrap_or(old);
        self.heard = Some(heard).filter(|heard| *heard != self.text);
    }
}
