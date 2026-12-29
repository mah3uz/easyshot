use super::stretch::{Stretch, apart, carried, room, stretches};
use crate::Item;
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Dragging, Edge, Grip, Held};
use es_model::studio::{EditDocument, SourceSpan, Ticks};
use es_studio::TimeMap;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct Spanned<T> {
    pub item: Item,
    pub what: T,
    pub span: SourceSpan,
    pub stretches: Vec<Stretch>,
    source_length: Ticks,
}

impl<T> Spanned<T> {
    pub fn new(
        (item, what): (Item, T),
        span: SourceSpan,
        doc: &EditDocument,
        map: &TimeMap,
    ) -> Option<Self> {
        let stretches = stretches(map, span);
        (!stretches.is_empty()).then(|| Spanned {
            item,
            what,
            span,
            stretches,
            source_length: doc.source(span.source).map_or(Ticks::MAX, |s| s.duration),
        })
    }

    pub fn first_frame(&self) -> i64 {
        self.stretches[0].frames.start
    }

    pub fn places(&self) -> Vec<Range<i64>> {
        self.stretches.iter().map(|s| s.frames.clone()).collect()
    }

    pub fn piece(&self) -> Piece {
        Piece {
            item: self.item,
            places: self.places(),
        }
    }

    pub fn has_edge(&self, stretch: &Stretch, edge: Edge) -> bool {
        self.stretches.iter().all(|s| match edge {
            Edge::Start => stretch.span.start <= s.span.start,
            Edge::End => stretch.span.end >= s.span.end,
        })
    }

    pub fn held(
        &self,
        map: &TimeMap,
        (place, grip): (usize, Grip),
        others: &[SourceSpan],
        least: i64,
    ) -> Option<Held> {
        let from = self.stretches.get(place)?.frames.clone();
        let room = room(map, from.start, self.span.start, others);
        Some(Held::new(from, grip, room, least))
    }

    pub fn moved(
        &self,
        map: &TimeMap,
        held: &Held,
        to: &Range<i64>,
        others: &[SourceSpan],
    ) -> Option<SourceSpan> {
        if *to == held.from {
            return Some(self.span);
        }
        let stretch = self.stretches.iter().find(|s| s.frames == held.from)?;
        let all = (self.span, &self.stretches[..]);
        let moved = carried(map, all, (stretch, held.grip), to)?;
        apart(moved, self.span.start, others, self.source_length)
    }

    pub fn follow(&mut self, dragging: &Dragging, map: &TimeMap, others: &[SourceSpan]) {
        if let Some(span) = self.moved(map, &dragging.held, &dragging.frames, others) {
            self.stretches = stretches(map, span);
        }
    }
}
