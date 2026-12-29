mod edits;
mod menu;

pub(in crate::timeline) use menu::add_row;

use super::PieceKind;
use super::levelled::{Levelled, OnLevels};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::menu::Choices;
use crate::timeline::rows::Kind;
use es_model::studio::{EditDocument, Mask, MaskEffect, SourceSpan};
use es_studio::ops::{MaskAdd, MaskRemove, MaskSet, Op};
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::Context;
use std::mem::discriminant;

pub const EFFECTS: [MaskEffect; 3] = [
    MaskEffect::BLUR,
    MaskEffect::PIXELATE,
    MaskEffect::HIGHLIGHT,
];

pub type Masked = Levelled<Mask>;

pub fn name(effect: MaskEffect) -> String {
    match effect {
        MaskEffect::Blur { .. } => fl!("studio-mask-blur"),
        MaskEffect::Pixelate { .. } => fl!("studio-mask-pixelate"),
        MaskEffect::Highlight { .. } => fl!("studio-mask-highlight"),
    }
}

fn icon(effect: MaskEffect) -> IconName {
    match effect {
        MaskEffect::Blur { .. } => IconName::Droplet,
        MaskEffect::Pixelate { .. } => IconName::Pixelate,
        MaskEffect::Highlight { .. } => IconName::Highlight,
    }
}

pub fn is_same(a: MaskEffect, b: MaskEffect) -> bool {
    discriminant(&a) == discriminant(&b)
}

impl OnLevels for Mask {
    const KIND: PieceKind = PieceKind::Masks;

    fn all(document: &EditDocument) -> &[Self] {
        &document.masks
    }

    fn on(timeline: &Timeline) -> &[Levelled<Self>] {
        &timeline.masks
    }

    fn row(level: usize) -> Kind {
        Kind::Masks(level)
    }

    fn item(&self) -> Item {
        Item::Mask(self.id)
    }

    fn span(&self) -> SourceSpan {
        self.span
    }

    fn name(&self) -> String {
        name(self.effect)
    }

    fn icon(&self) -> IconName {
        icon(self.effect)
    }

    fn copy(&self, span: SourceSpan) -> Op {
        let add = MaskAdd {
            range: span.into(),
            rect: self.rect,
            effect: self.effect,
            r#as: None,
        };
        add.into()
    }

    fn spanning(&self, span: SourceSpan) -> Op {
        let set = MaskSet {
            range: Some(span.into()),
            ..MaskSet::new(self.id)
        };
        set.into()
    }

    fn removal(item: Item) -> Option<Op> {
        match item {
            Item::Mask(id) => Some(MaskRemove { id: id.into() }.into()),
            _ => None,
        }
    }

    fn removal_label(masks: usize) -> String {
        fl!("studio-step-mask-remove", masks = masks)
    }

    fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
        menu::choices(timeline, cx)
    }

    fn adds(timeline: &Timeline, here: Option<i64>, cx: &mut Context<Timeline>) -> Vec<MenuEntry> {
        let words = if here.is_some() {
            fl!("studio-menu-add-mask-here")
        } else {
            fl!("studio-menu-add-mask")
        };
        vec![add_row(timeline, words, here, cx)]
    }
}

impl Timeline {
    pub fn masks(&self) -> &[Masked] {
        &self.masks
    }
}
