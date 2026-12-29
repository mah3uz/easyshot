use super::{PickedKnob, header};
use crate::Item;
use crate::inspector::Inspector;
use crate::inspector::rows::choice_row;
use crate::strings::fl;
use crate::timeline::kinds::masks::{EFFECTS, Masks, is_same, name};
use crate::timeline::kinds::{Parts, PieceKind};
use es_model::studio::{EditDocument, Mask, MaskEffect};
use es_studio::ops::{MaskSet, Op};
use es_ui::components::{Segment, Segmented};
use es_ui::tokens::Tokens;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};
use std::ops::RangeInclusive;

/// Blocks are shown in pixels of a frame this high.
const SHORT_SIDE: f64 = 1080.;
pub(super) const BLOCKS: RangeInclusive<f64> = 4.0..=80.0;

pub(super) const KNOBS: [PickedKnob; 3] = [
    PickedKnob::BlurStrength,
    PickedKnob::BlockSize,
    PickedKnob::DimOutside,
];

pub(super) fn chosen<'a>(masks: &[Item], doc: &'a EditDocument) -> impl Iterator<Item = &'a Mask> {
    let all = doc.masks.iter();
    all.filter(|mask| masks.contains(&Item::Mask(mask.id)))
}

pub(super) fn read(knob: PickedKnob, effect: MaskEffect) -> Option<f64> {
    match (knob, effect) {
        (PickedKnob::BlurStrength, MaskEffect::Blur { amount }) => Some(amount),
        (PickedKnob::BlockSize, MaskEffect::Pixelate { block }) => Some(block * SHORT_SIDE),
        (PickedKnob::DimOutside, MaskEffect::Highlight { dim }) => Some(dim),
        _ => None,
    }
}

pub(super) fn default(knob: PickedKnob) -> f64 {
    let mut values = EFFECTS.into_iter().filter_map(|effect| read(knob, effect));
    values.next().unwrap_or_default()
}

pub(super) fn set(knob: PickedKnob, mask: &Mask, value: f64) -> Option<Op> {
    read(knob, mask.effect)?;
    let effect = match mask.effect {
        MaskEffect::Blur { .. } => MaskEffect::Blur { amount: value },
        MaskEffect::Pixelate { .. } => MaskEffect::Pixelate {
            block: value / SHORT_SIDE,
        },
        MaskEffect::Highlight { .. } => MaskEffect::Highlight { dim: value },
    };
    let set = MaskSet {
        effect: Some(effect),
        ..MaskSet::new(mask.id)
    };
    Some(set.into())
}

impl Inspector {
    fn effect_row(&self, effects: &[MaskEffect], t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let is_of_all = |effect: &MaskEffect| effects.iter().all(|e| is_same(*e, *effect));
        let shared = EFFECTS.iter().position(is_of_all);
        let mixed = shared.is_none().then(|| fl!("studio-mixed"));
        let segments = EFFECTS.map(name).into_iter().chain(mixed);
        let choice = Segmented::new(
            "picked-effect",
            fl!("studio-mask-effect"),
            segments.map(Segment::text),
        )
        .selected(shared.unwrap_or(EFFECTS.len()))
        .disabled(!self.can_edit(cx))
        .on_select(cx.processor(|this, i: usize, _, cx| {
            let effect = EFFECTS[i];
            this.timeline
                .update(cx, |t, cx| t.set_mask_effect(effect, cx));
        }));
        choice_row(choice, t).into_any_element()
    }

    pub(in crate::inspector) fn picked_mask_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let effects = chosen(&self.picked.masks, doc).map(|mask| mask.effect);
        let effects: Vec<MaskEffect> = effects.collect();
        let count = effects.len();
        let is_there = |knob: &PickedKnob| effects.iter().any(|e| read(*knob, *e).is_some());
        let sliders = KNOBS.into_iter().filter(is_there);
        let sliders = sliders.map(|knob| self.picked.slider(knob).clone().into_any_element());
        let remove = self
            .remove_button(Masks.removal_label(count), cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.timeline
                    .update(cx, |t, cx| t.delete_selected_of(PieceKind::Masks, cx));
            }));
        let first = [
            header(fl!("studio-mask-selected", masks = count), None, t),
            self.effect_row(&effects, t, cx),
        ];
        let remove = div().flex().child(remove).into_any_element();
        first.into_iter().chain(sliders).chain([remove]).collect()
    }
}
