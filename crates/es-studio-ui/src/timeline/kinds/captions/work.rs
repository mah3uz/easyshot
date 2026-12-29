use super::Captioned;
use super::typing::Typing;
use crate::inspector::{WordRun, frame_from};
use crate::session::MOVES_WORDS;
use crate::timeline::Timeline;
use crate::timeline::kinds::PieceKind;
use crate::{Changes, Item};
use es_model::studio::{EditDocument, Transcript, WordId};
use es_studio::{Cue, TimeMap, cues};
use gpui::{AppContext, Context, Task};
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::timeline) struct Track {
    pub is_shown: bool,
    pub(super) all: Vec<Captioned>,
    pub(super) typing: Option<Typing>,
    is_old: bool,
    working: Option<Task<()>>,
}

fn captioned(doc: &EditDocument, transcript: &Transcript) -> Vec<Captioned> {
    let mut starts: HashMap<WordId, usize> = HashMap::new();
    let cues = cues(doc, &TimeMap::new(doc), transcript).into_iter();
    let captions = cues.filter_map(|cue| {
        let words: Vec<_> = cue.lines.concat();
        let (first, last) = (words.first()?, words.last()?);
        let run = WordRun {
            first: (first.id, first.start),
            last: (last.id, last.start),
        };
        let before = starts.entry(first.id).or_default();
        let item = Item::Caption(first.id, *before);
        *before += 1;
        let start = frame_from(doc.fps, cue.start);
        let end = frame_from(doc.fps, cue.end).max(start + 1);
        let on_one_line = Cue {
            lines: vec![words],
            ..cue
        };
        Some(Captioned {
            item,
            frames: start..end,
            said: on_one_line.text().into(),
            run,
        })
    });
    captions.collect()
}

impl Timeline {
    pub fn captions(&self) -> &[Captioned] {
        &self.captions.all
    }

    pub(in crate::timeline) fn follow_captions(
        &mut self,
        changes: Changes,
        document: &EditDocument,
        cx: &mut Context<Self>,
    ) {
        if !changes.intersects(MOVES_WORDS | Changes::CAPTIONS) {
            return;
        }
        let records = self.playback.read(cx).records();
        let has_words = records.is_some_and(|r| r.transcript.is_some());
        self.captions.is_shown = document.captions.enabled && has_words;
        if self.captions.is_shown {
            self.captions.is_old = true;
            self.work_captions_out(cx);
        } else {
            self.keep_typed(cx);
            self.captions.all.clear();
        }
    }

    /// One at a time and then the newest, so that a drag which goes on still shows some of them.
    fn work_captions_out(&mut self, cx: &mut Context<Self>) {
        if self.captions.working.is_some() {
            return;
        }
        let document = self.session.read(cx).document().cloned();
        let records = self.playback.read(cx).records().cloned();
        let (Some(document), Some(records)) = (document, records) else {
            return;
        };
        self.captions.is_old = false;
        let working = cx.background_spawn(async move {
            let transcript = records.transcript.as_ref();
            transcript.map_or_else(Vec::new, |t| captioned(&document, t))
        });
        self.captions.working = Some(cx.spawn(async move |this, cx| {
            let captions = working.await;
            let _ = this.update(cx, |this, cx| {
                this.captions.working = None;
                if this.captions.is_shown {
                    this.show_captions(captions, cx);
                    if this.captions.is_old {
                        this.work_captions_out(cx);
                    }
                }
            });
        }));
    }

    fn show_captions(&mut self, captions: Vec<Captioned>, cx: &mut Context<Self>) {
        self.captions.all = captions;
        let kind = PieceKind::Captions;
        self.stops[kind as usize].pieces = kind.parts().pieces(self);
        self.keep_typed_of_a_gone_caption(cx);
        let selection = self.session.read(cx).selection().iter().copied();
        let is_there =
            |item: &Item| PieceKind::of(*item) != Some(kind) || self.piece(*item).is_some();
        let there: Vec<Item> = selection.filter(is_there).collect();
        self.session.update(cx, |s, cx| s.select(there, cx));
        self.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::{IdCounter, SourceTranscript, Ticks, TranscriptSegment, TranscriptWord};

    #[test]
    fn a_video_that_plays_twice_has_each_of_its_captions_twice_as_pieces_of_their_own() {
        let doc = crate::timeline::layout::tests::document(&[(0, 4, 100), (0, 4, 100)]);
        let mut next_word = IdCounter::default();
        let words = ["One.", "Two."].into_iter().zip([0, 2000]);
        let words = words.map(|(text, start)| TranscriptWord {
            id: next_word.mint(),
            text: text.to_owned(),
            heard: None,
            start: Ticks::from_millis(start),
            end: Ticks::from_millis(start + 1500),
            confidence: 1.,
        });
        let segments = vec![TranscriptSegment {
            words: words.collect(),
        }];
        let sources = vec![SourceTranscript {
            source: doc.sources[0].id,
            duration: doc.sources[0].duration,
            language: "en".into(),
            model: "test".into(),
            segments,
        }];
        let captions = captioned(&doc, &Transcript { next_word, sources });
        let said: Vec<_> = captions.iter().map(|c| c.said.as_ref()).collect();
        assert_eq!(said, ["One.", "Two.", "One.", "Two."]);
        let items: std::collections::BTreeSet<Item> = captions.iter().map(|c| c.item).collect();
        assert_eq!(items.len(), 4, "{items:?}");
    }
}
