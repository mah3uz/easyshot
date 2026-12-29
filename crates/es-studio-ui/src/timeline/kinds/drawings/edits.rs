use super::make::{Draft, quick_words};
use crate::Item;
use crate::strings::fl;
use crate::timeline::kinds::PieceKind;
use crate::timeline::{Timeline, TypingWanted};
use es_anno::{BundledText, TextMeasure};
use es_app::drawing_style::StyleStore;
use es_geom::Size;
use es_model::{ShapeKind, StylePreset, TextAlign, Tool};
use gpui::{Context, Entity, Window};
use std::sync::Arc;

impl Timeline {
    pub(crate) fn drawing_style(&self) -> &Entity<StyleStore> {
        &self.drawing_style
    }

    fn draft(
        &mut self,
        style: StylePreset,
        frame: i64,
        words: Box<dyn TextMeasure>,
        cx: &mut Context<Self>,
    ) -> Option<Draft> {
        let source = self.map.source_at(frame.min(self.map.frames() - 1));
        let page = source.and_then(|(_, at)| {
            let source = self.session.read(cx).document()?.source(at.source)?;
            Some(Size::new(source.width.into(), source.height.into()))
        });
        let Some((page, span)) = page.zip(self.span_of_a_new_one(frame)) else {
            self.refuse(fl!("studio-placed-outside").into(), cx);
            return None;
        };
        let number = self.next_step_number(frame);
        Some(Draft::new(style, words, page, span, number))
    }

    pub(super) fn add_drawing(
        &mut self,
        tool: Tool,
        frame: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let style = StylePreset {
            tool,
            highlighter_straight: true,
            text_align: TextAlign::Middle,
            ..self.drawing_style.read(cx).preset()
        };
        if !self.can_edit(cx) {
            return;
        }
        let Some(mut draft) = self.draft(style, frame, quick_words(), cx) else {
            return;
        };
        draft.put_in_the_middle(self.seen_at(frame, cx));
        let Some(op) = draft.op(true) else {
            return;
        };
        let added = self.add_faded(PieceKind::Drawings, draft.label(), op, window, cx);
        if let Some(item) = added.filter(|_| tool == Tool::Text) {
            cx.emit(TypingWanted {
                item,
                selects_all: true,
            });
        }
    }

    pub(crate) fn draft_by_hand(
        &mut self,
        tool: Tool,
        frame: i64,
        words: Arc<BundledText>,
        cx: &mut Context<Self>,
    ) -> Option<Draft> {
        let document = self.session.read(cx).document()?;
        let mut cards = document.title_cards.iter();
        if cards.any(|card| self.map.spans_of(card.span).any(|s| s.contains(&frame))) {
            self.refuse(fl!("studio-draw-under-title").into(), cx);
            return None;
        }
        let style = StylePreset {
            tool,
            ..self.drawing_style.read(cx).preset()
        };
        self.draft(style, frame, Box::new(words), cx)
    }

    pub(crate) fn now_drawn(&mut self, item: Item, cx: &mut Context<Self>) {
        self.now_chosen(vec![item], cx);
        self.bring_later(item, cx);
        self.go_past_the_fade(item, cx);
    }

    fn next_step_number(&self, frame: i64) -> u32 {
        let seen = self.drawings.iter().map(|drawn| &drawn.on);
        let seen = seen.filter(|on| on.places().iter().any(|p| p.contains(&frame)));
        let numbers = seen.filter_map(|on| match &on.what.shape.kind {
            ShapeKind::Numbered(props) => Some(props.value),
            _ => None,
        });
        numbers.max().unwrap_or_default().saturating_add(1)
    }

    pub(crate) fn edit_text(&mut self, item: Item, cx: &mut Context<Self>) {
        let is_seen = self.piece(item).is_some_and(|p| p.is_at(self.now(cx)));
        if !is_seen {
            self.go_to(item, 0, cx);
        }
        cx.emit(TypingWanted {
            item,
            selects_all: false,
        });
    }
}
