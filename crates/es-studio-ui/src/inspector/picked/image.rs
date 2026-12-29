use super::{PickedKnob, buttons, fade_within, header, named};
use crate::Item;
use crate::inspector::Inspector;
use crate::inspector::rows::{beside, choice_row, column};
use crate::strings::fl;
use crate::timeline::kinds::images::Images;
use crate::timeline::kinds::images::menu::orders;
use crate::timeline::kinds::images::place::{LEAST_WIDTH, alignment, sized, whole_of};
use crate::timeline::kinds::{Parts, PieceKind};
use es_model::Alignment;
use es_model::studio::{EditDocument, ImagePiece, ImagePlace};
use es_studio::ops::{ImageSet, Op};
use es_ui::components::{AlignmentPad, ButtonKind, EditorButton, Segment, Segmented};
use es_ui::tokens::Tokens;
use gpui::{AnyElement, Context, IntoElement, ParentElement};
use std::ops::RangeInclusive;

const PLACES: [ImagePlace; 2] = [ImagePlace::Fit, ImagePlace::Fill];

pub(super) fn chosen<'a>(items: &[Item], doc: &'a EditDocument) -> Vec<&'a ImagePiece> {
    let images = doc.images.iter();
    images
        .filter(|image| items.contains(&Item::Image(image.id)))
        .collect()
}

/// To the width of the frame, so that a small image can be sized well, and on only for a larger one.
pub(super) fn sizes(now: &[f64]) -> RangeInclusive<f64> {
    let is_larger = now.iter().any(|width| *width > 1.);
    LEAST_WIDTH..=if is_larger { ImagePlace::MAX_WIDTH } else { 1. }
}

pub(super) fn read(knob: PickedKnob, image: &ImagePiece, doc: &EditDocument) -> f64 {
    match knob {
        PickedKnob::ImageOpacity => image.opacity,
        PickedKnob::ImageCorners => image.corners,
        PickedKnob::ImageFadeIn => image.fade_in.to_seconds(),
        PickedKnob::ImageFadeOut => image.fade_out.to_seconds(),
        _ => whole_of(image, doc).w,
    }
}

pub(super) fn set(knob: PickedKnob, image: &ImagePiece, doc: &EditDocument, value: f64) -> Op {
    let mut set = ImageSet::new(image.id);
    let fade = |other| fade_within(image.length, other, value);
    match knob {
        PickedKnob::ImageOpacity => set.opacity = Some(value),
        PickedKnob::ImageCorners => set.corners = Some(value),
        PickedKnob::ImageFadeIn => set.fade_in = fade(image.fade_out),
        PickedKnob::ImageFadeOut => set.fade_out = fade(image.fade_in),
        _ => set.place = Some(sized(image, doc, value)),
    }
    set.into()
}

fn shared<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let first = all.next()?;
    all.all(|other| other == first).then_some(first)
}

impl Inspector {
    fn image_place_row(
        &self,
        images: &[&ImagePiece],
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let at = shared(images.iter().map(|image| alignment(image, doc))).flatten();
        let pad = AlignmentPad::new("picked-place", fl!("studio-image-place"))
            .selected(at)
            .disabled(!self.can_edit(cx))
            .on_select(cx.processor(|this, at: Alignment, _, cx| {
                this.timeline.update(cx, |t, cx| t.align_images(at, cx));
            }));
        beside(fl!("studio-image-place"), pad, t).into_any_element()
    }

    fn image_fit_row(
        &self,
        images: &[&ImagePiece],
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let place = shared(images.iter().map(|image| image.place));
        let segments = [
            Segment::text(fl!("studio-fit-fit")).help(fl!("studio-image-fit-help")),
            Segment::text(fl!("studio-fit-fill")).help(fl!("studio-image-fill-help")),
        ];
        let choice = Segmented::new("picked-fit", fl!("studio-image-frame"), segments)
            .selected_or_none(PLACES.iter().position(|p| Some(*p) == place))
            .disabled(!self.can_edit(cx))
            .on_select(cx.processor(|this, i: usize, _, cx| {
                let place = PLACES[i];
                this.timeline.update(cx, |t, cx| t.place_images(place, cx));
            }));
        choice_row(choice, t).into_any_element()
    }

    fn image_order_row(&self, item: Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        let orders = orders(self.timeline.read(cx).image(item)?);
        let can_edit = self.can_edit(cx);
        let [forward, back] = orders.map(|choice| {
            EditorButton::new(("picked-order", choice.to as usize))
                .kind(ButtonKind::Bordered)
                .icon(choice.icon)
                .label(choice.words)
                .disabled(!can_edit || !choice.can_go)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let to = choice.to;
                    this.timeline
                        .update(cx, |t, cx| t.order_image(item, to, cx));
                }))
        });
        Some(buttons(Some(forward), back))
    }

    pub(in crate::inspector) fn picked_image_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let images = chosen(&self.picked.images, doc);
        let count = images.len();
        let alone = match images[..] {
            [image] => Some(image),
            _ => None,
        };
        let item = alone.map(|image| Item::Image(image.id));
        let file = alone.map(|image| named(&image.path));
        let sliders = |knobs: &[PickedKnob]| {
            let sliders = knobs.iter().map(|knob| self.picked.slider(*knob).clone());
            column(t.metrics.row_spacing)
                .children(sliders)
                .into_any_element()
        };
        let replace = item.map(|item| self.replace_button(item, cx));
        let remove = self
            .remove_button(Images.removal_label(count), cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.timeline
                    .update(cx, |t, cx| t.delete_selected_of(PieceKind::Images, cx));
            }));
        let mut rows = vec![
            header(fl!("studio-image-selected", images = count), file, t),
            sliders(&[PickedKnob::ImageSize]),
            self.image_place_row(&images, doc, t, cx),
            self.image_fit_row(&images, t, cx),
            sliders(&[
                PickedKnob::ImageOpacity,
                PickedKnob::ImageCorners,
                PickedKnob::ImageFadeIn,
                PickedKnob::ImageFadeOut,
            ]),
        ];
        rows.extend(item.and_then(|item| self.image_order_row(item, cx)));
        rows.push(buttons(replace, remove));
        rows
    }
}
