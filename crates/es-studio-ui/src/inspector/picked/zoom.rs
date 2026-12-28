use super::PickedKnob;
use crate::Item;
use crate::inspector::Inspector;
use crate::inspector::rows::{choice_row, column, heading, note, reason, title};
use crate::strings::fl;
use es_model::studio::{EditDocument, UnitRect, ZoomCue, ZoomEase, ZoomFocus, ZoomId};
use es_studio::ops::{Op, ZoomRemove, ZoomSet};
use es_ui::components::{Segment, Segmented};
use es_ui::tokens::Tokens;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};

const EASES: [ZoomEase; 3] = [ZoomEase::Spring, ZoomEase::Linear, ZoomEase::Instant];

fn id(item: Item) -> Option<ZoomId> {
    match item {
        Item::Zoom(id) => Some(id),
        _ => None,
    }
}

fn cue(item: Item, doc: &EditDocument) -> Option<&ZoomCue> {
    let id = id(item)?;
    doc.zoom.cues.iter().find(|cue| cue.id == id)
}

pub(super) fn amount(item: Item, doc: &EditDocument) -> Option<f64> {
    Some(cue(item, doc)?.scale)
}

pub(super) fn set(item: Item, change: impl Fn(&mut ZoomSet)) -> Option<Op> {
    let mut set = ZoomSet::new(id(item)?);
    change(&mut set);
    Some(set.into())
}

fn remove(item: Item) -> Option<Op> {
    let id = id(item)?.into();
    Some(ZoomRemove { id }.into())
}

fn middle(doc: &EditDocument) -> ZoomFocus {
    let crop = doc.crop.unwrap_or(UnitRect::FULL);
    ZoomFocus::Pinned {
        x: crop.x + crop.w / 2.,
        y: crop.y + crop.h / 2.,
    }
}

impl Inspector {
    fn follow_row(
        &self,
        cue: &ZoomCue,
        doc: &EditDocument,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices = [
            (fl!("studio-zoom-smart"), fl!("studio-zoom-smart-help")),
            (fl!("studio-zoom-pointer"), fl!("studio-zoom-pointer-help")),
            (fl!("studio-zoom-place"), fl!("studio-zoom-place-help")),
        ];
        let focuses = [ZoomFocus::Smart, ZoomFocus::Pointer, middle(doc)];
        let at = match cue.focus {
            ZoomFocus::Smart => 0,
            ZoomFocus::Pointer => 1,
            ZoomFocus::Pinned { .. } => 2,
        };
        let what = choices[at].1.clone();
        let segments = choices.map(|(name, help)| Segment::text(name).help(help));
        let choice = Segmented::new("picked-follow", fl!("studio-zoom-follow"), segments)
            .selected(at)
            .disabled(!can_change)
            .on_select(cx.processor(move |this, i: usize, _, cx| {
                let focus = |set: &mut ZoomSet| set.focus = Some(focuses[i]);
                this.change_picked(fl!("studio-step-zoom-follow"), |item| set(item, focus), cx);
            }));
        choice_row(choice, t)
            .child(note(what, t))
            .into_any_element()
    }

    fn ease_row(
        &self,
        cue: &ZoomCue,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let segments = [
            Segment::text(fl!("studio-zoom-spring")).help(fl!("studio-zoom-spring-help")),
            Segment::text(fl!("studio-zoom-linear")).help(fl!("studio-zoom-linear-help")),
            Segment::text(fl!("studio-zoom-instant")).help(fl!("studio-zoom-instant-help")),
        ];
        let at = EASES.iter().position(|ease| *ease == cue.ease);
        let choice = Segmented::new("picked-ease", fl!("studio-zoom-ease"), segments)
            .selected(at.unwrap_or(0))
            .disabled(!can_change)
            .on_select(cx.processor(|this, i: usize, _, cx| {
                let ease = |set: &mut ZoomSet| set.ease = Some(EASES[i]);
                this.change_picked(fl!("studio-step-zoom-ease"), |item| set(item, ease), cx);
            }));
        choice_row(choice, t).into_any_element()
    }

    fn lock_row(&self, cues: &[&ZoomCue], t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let count = cues.len();
        let locked = cues.iter().filter(|cue| cue.locked).count();
        let name = if (1..count).contains(&locked) {
            fl!("studio-zoom-some-locked", locked = locked, zooms = count)
        } else {
            fl!("studio-zoom-lock")
        };
        let lock = self.switch_row(
            "picked-locked",
            (name, locked == count),
            self.can_edit(cx),
            t,
            cx,
            move |this, on, cx| {
                let step = if on {
                    fl!("studio-step-zoom-lock", zooms = count)
                } else {
                    fl!("studio-step-zoom-unlock", zooms = count)
                };
                this.change_picked(step, |item| set(item, |set| set.locked = Some(on)), cx);
            },
        );
        column(t.metrics.group_label_spacing)
            .child(lock)
            .child(note(fl!("studio-zoom-lock-help"), t))
            .into_any_element()
    }

    pub(in crate::inspector) fn picked_zoom_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let items = self.picked.items.iter();
        let cues: Vec<&ZoomCue> = items.filter_map(|item| cue(*item, doc)).collect();
        let Some(first) = cues.first() else {
            return Vec::new();
        };
        let count = cues.len();
        let can_change = self.can_edit(cx) && doc.zoom.enabled;
        let mut rows =
            vec![title(fl!("studio-zoom-selected", zooms = count), t).into_any_element()];
        if !doc.zoom.enabled {
            rows.push(reason(fl!("studio-zoom-selected-off"), t));
        }
        let amount = self.picked.slider(PickedKnob::ZoomAmount);
        rows.push(amount.clone().into_any_element());
        if count == 1 {
            rows.push(self.follow_row(first, doc, can_change, t, cx));
            rows.push(self.ease_row(first, can_change, t, cx));
        }
        rows.extend([
            self.lock_row(&cues, t, cx),
            div()
                .flex()
                .child(self.picked_remove(
                    fl!("studio-step-zoom-remove", zooms = count),
                    remove,
                    cx,
                ))
                .into_any_element(),
            heading(fl!("studio-zoom-every"), t),
        ]);
        rows
    }
}
