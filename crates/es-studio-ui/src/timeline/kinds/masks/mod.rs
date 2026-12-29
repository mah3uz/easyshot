mod edits;
mod lane;
mod menu;

pub(in crate::timeline) use menu::add_row;

use super::images::frames;
use super::spanned::Spanned;
use super::{At, Parts, PieceKind};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Grip, Held};
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::{Kind, Row, free_row};
use es_model::studio::{EditDocument, FrameRate, MIN_CLIP, Mask, MaskEffect, MaskId};
use es_studio::TimeMap;
use es_studio::ops::{MaskRemove, MaskSet, Op};
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use gpui::{App, Context};
use std::mem::discriminant;
use std::ops::Range;

pub const EFFECTS: [MaskEffect; 3] = [
    MaskEffect::BLUR,
    MaskEffect::PIXELATE,
    MaskEffect::HIGHLIGHT,
];

#[derive(Debug, Clone, PartialEq)]
pub struct Masked {
    pub on: Spanned<Mask>,
    pub level: usize,
}

pub fn masks(doc: &EditDocument, map: &TimeMap) -> Vec<Masked> {
    let masks = doc.masks.iter();
    let masks = masks.filter_map(|m| Spanned::new((Item::Mask(m.id), m.clone()), m.span, doc, map));
    let mut masks: Vec<Spanned<Mask>> = masks.collect();
    masks.sort_by_key(Spanned::first_frame);
    let mut taken = Vec::new();
    let masks = masks.into_iter().map(|on| Masked {
        level: free_row(&mut taken, on.places()),
        on,
    });
    let mut masks: Vec<Masked> = masks.collect();
    masks.sort_by_key(|mask| mask.level);
    masks
}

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

fn mask_of(item: Item) -> Option<MaskId> {
    match item {
        Item::Mask(id) => Some(id),
        _ => None,
    }
}

fn least(fps: FrameRate) -> i64 {
    frames(fps, MIN_CLIP)
}

pub struct Masks;

impl Parts for Masks {
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece> {
        timeline.masks.iter().map(|mask| mask.on.piece()).collect()
    }

    fn lane(&self, lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane {
        lane::lane(lanes, view, row, cx)
    }

    fn choices(&self, timeline: &Timeline, _: &Asked, cx: &mut Context<Timeline>) -> Choices {
        menu::choices(timeline, cx)
    }

    fn adds(
        &self,
        timeline: &Timeline,
        here: Option<i64>,
        cx: &mut Context<Timeline>,
    ) -> Vec<MenuEntry> {
        let words = if here.is_some() {
            fl!("studio-menu-add-mask-here")
        } else {
            fl!("studio-menu-add-mask")
        };
        vec![add_row(timeline, words, here, cx)]
    }

    fn copy(&self, timeline: &Timeline, at: At, _: &App) -> Option<(String, Vec<Op>)> {
        timeline.copy_of_a_mask(at)
    }

    fn newest(&self, document: &EditDocument) -> Option<Item> {
        document.masks.last().map(|m| Item::Mask(m.id))
    }

    fn removal(&self, item: Item) -> Option<Op> {
        let id = mask_of(item)?.into();
        Some(MaskRemove { id }.into())
    }

    fn removal_label(&self, masks: usize) -> String {
        fl!("studio-step-mask-remove", masks = masks)
    }

    fn split(
        &self,
        timeline: &mut Timeline,
        items: &[Item],
        frame: i64,
        cx: &mut Context<Timeline>,
    ) {
        timeline.split_masks(items, frame, cx);
    }

    fn brings_the_playhead(&self) -> bool {
        true
    }

    fn hold(
        &self,
        timeline: &mut Timeline,
        (item, place): At,
        grip: Grip,
        _: &mut Context<Timeline>,
    ) -> Option<Held> {
        let map = &timeline.map;
        let mask = timeline.mask(item)?;
        mask.held(map, (place, grip), &[], least(map.fps()))
    }

    fn moved(
        &self,
        timeline: &Timeline,
        (item, _): (Item, Item),
        held: &Held,
        to: &Range<i64>,
    ) -> Option<(String, Vec<Op>)> {
        let mask = timeline.mask(item)?;
        let span = mask.moved(&timeline.map, held, to, &[]);
        let span = span.filter(|span| *span != mask.span)?;
        let name = name(mask.what.effect);
        let label = match held.grip {
            Grip::Body => fl!("studio-step-placed-move", name = name),
            Grip::Edge(_) => fl!("studio-step-placed-length", name = name),
        };
        let op = MaskSet {
            range: Some(span.into()),
            ..MaskSet::new(mask.what.id)
        };
        Some((label, vec![op.into()]))
    }
}

impl Timeline {
    pub fn masks(&self) -> &[Masked] {
        &self.masks
    }

    pub(in crate::timeline) fn mask_row(&self, item: Item) -> Option<Kind> {
        let mask = self.masks.iter().find(|mask| mask.on.item == item)?;
        Some(Kind::Masks(mask.level))
    }

    fn mask(&self, item: Item) -> Option<&Spanned<Mask>> {
        let mut masks = self.masks.iter().map(|mask| &mask.on);
        masks.find(|mask| mask.item == item)
    }

    pub(crate) fn selected_masks(&self, cx: &App) -> Vec<Item> {
        self.selected(PieceKind::Masks, cx)
    }
}
