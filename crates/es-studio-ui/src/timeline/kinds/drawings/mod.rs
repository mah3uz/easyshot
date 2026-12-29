mod edits;
mod make;
mod menu;

pub use make::{Draft, pointer};
pub(crate) use menu::TOOLS;
pub(in crate::timeline) use menu::{add_rows, edit_text_row};

use super::PieceKind;
use super::levelled::{Levelled, OnLevels};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::menu::Choices;
use crate::timeline::rows::Kind;
use es_model::studio::{Annotation, EditDocument, SourceSpan, Ticks};
use es_model::{AnnoShape, ShapeKind, TextProps, Tool};
use es_studio::ops::{AnnotationAdd, AnnotationRemove, AnnotationSet, Op};
use es_ui::components::MenuEntry;
use es_ui::components::drawing::tool_icon;
use es_ui::icons::IconName;
use gpui::Context;

pub type DrawnShape = Levelled<Annotation>;

pub fn name(tool: Tool) -> String {
    match tool {
        Tool::Rectangle | Tool::FilledRectangle => fl!("studio-drawing-rectangle"),
        Tool::Ellipse => fl!("studio-drawing-ellipse"),
        Tool::Line => fl!("studio-drawing-line"),
        Tool::Arrow => fl!("studio-drawing-arrow"),
        Tool::Highlighter => fl!("studio-drawing-highlighter"),
        Tool::NumberedCircle => fl!("studio-drawing-step"),
        Tool::Text => fl!("studio-drawing-text"),
        _ => fl!("studio-drawing-freehand"),
    }
}

pub fn text_in(shape: &AnnoShape) -> Option<&TextProps> {
    match &shape.kind {
        ShapeKind::Text(props) => Some(props),
        _ => None,
    }
}

pub fn in_a_line(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

impl OnLevels for Annotation {
    const KIND: PieceKind = PieceKind::Drawings;

    fn all(document: &EditDocument) -> &[Self] {
        &document.annotations
    }

    fn on(timeline: &Timeline) -> &[Levelled<Self>] {
        &timeline.drawings
    }

    fn row(level: usize) -> Kind {
        Kind::Drawings(level)
    }

    fn item(&self) -> Item {
        Item::Annotation(self.id)
    }

    fn span(&self) -> SourceSpan {
        self.span
    }

    fn name(&self) -> String {
        name(self.shape.tool())
    }

    fn own_words(&self) -> Option<String> {
        match &self.shape.kind {
            ShapeKind::Text(props) => in_a_line(&props.text),
            ShapeKind::Numbered(props) => {
                Some(fl!("studio-drawing-step-number", number = props.value))
            }
            _ => None,
        }
    }

    fn icon(&self) -> IconName {
        tool_icon(self.shape.tool())
    }

    fn fade_in(&self) -> Ticks {
        self.fade_in
    }

    fn copy(&self, span: SourceSpan) -> Op {
        let add = AnnotationAdd {
            range: span.into(),
            shape: self.shape.clone(),
            fade_in: Some(self.fade_in),
            fade_out: Some(self.fade_out),
            r#as: None,
        };
        add.into()
    }

    fn spanning(&self, span: SourceSpan) -> Op {
        let set = AnnotationSet {
            range: Some(span.into()),
            ..AnnotationSet::new(self.id)
        };
        set.into()
    }

    fn removal(item: Item) -> Option<Op> {
        match item {
            Item::Annotation(id) => Some(AnnotationRemove { id: id.into() }.into()),
            _ => None,
        }
    }

    fn removal_label(drawings: usize) -> String {
        fl!("studio-step-drawing-remove", drawings = drawings)
    }

    fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
        menu::choices(timeline, cx)
    }

    fn adds(timeline: &Timeline, here: Option<i64>, cx: &mut Context<Timeline>) -> Vec<MenuEntry> {
        let words = if here.is_some() {
            [
                fl!("studio-menu-add-text-here"),
                fl!("studio-menu-add-shape-here"),
            ]
        } else {
            [fl!("studio-menu-add-text"), fl!("studio-menu-add-shape")]
        };
        add_rows(timeline, words, here, cx).into()
    }
}

impl Timeline {
    pub fn drawings(&self) -> &[DrawnShape] {
        &self.drawings
    }
}
