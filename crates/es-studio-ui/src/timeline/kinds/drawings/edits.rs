use super::make::made;
use super::name;
use crate::Item;
use crate::strings::fl;
use crate::timeline::{Timeline, TypingWanted};
use es_app::drawing_style::StyleStore;
use es_geom::Size;
use es_model::studio::{Annotation, SourceSpan};
use es_model::{ShapeKind, Tool};
use es_studio::ops::AnnotationAdd;
use gpui::{Context, Entity, Window};

impl Timeline {
    pub(crate) fn drawing_style(&self) -> &Entity<StyleStore> {
        &self.drawing_style
    }

    pub(super) fn add_drawing(
        &mut self,
        tool: Tool,
        frame: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = self.map.source_at(frame.min(self.map.frames() - 1));
        let source = source.and_then(|(_, at)| {
            let document = self.session.read(cx).document()?;
            document.source(at.source)
        });
        let Some(page) = source.map(|s| Size::new(s.width.into(), s.height.into())) else {
            return self.refuse(fl!("studio-placed-outside").into(), cx);
        };
        let style = self.drawing_style.read(cx).preset();
        let Some(mut shape) = made(tool, style, page, self.seen_at(frame, cx)) else {
            return;
        };
        if let ShapeKind::Numbered(props) = &mut shape.kind {
            props.value = self.next_step_number(frame);
        }
        let add = |span: SourceSpan| {
            let add = AnnotationAdd {
                range: span.into(),
                shape,
                fade_in: None,
                fade_out: None,
                r#as: None,
            };
            add.into()
        };
        let label = fl!("studio-step-placed-add", name = name(tool));
        let added = self.add_levelled::<Annotation>((frame, label), add, window, cx);
        if let Some(item) = added.filter(|_| tool == Tool::Text) {
            cx.emit(TypingWanted {
                item,
                selects_all: true,
            });
        }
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
