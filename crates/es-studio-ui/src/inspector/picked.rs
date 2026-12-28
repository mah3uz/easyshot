use super::rows::{column, group, heading, label, note, reason, title};
use super::{Inspector, Knob, What, follow};
use crate::strings::fl;
use crate::{Changes, Item};
use es_model::studio::{EditDocument, UnitRect, ZoomCue, ZoomEase, ZoomFocus, ZoomId};
use es_studio::ops::{Op, ZoomRemove, ZoomSet};
use es_ui::components::{ButtonKind, EditorButton, InspectorSlider, Segment, Segmented};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Subscription,
    Window, div,
};

const EASES: [ZoomEase; 3] = [ZoomEase::Spring, ZoomEase::Linear, ZoomEase::Instant];

pub(super) struct Picked {
    zooms: Vec<ZoomId>,
    pub amount: Entity<InspectorSlider>,
    _slid: Subscription,
}

fn all(zooms: &[ZoomId], change: impl Fn(&mut ZoomSet)) -> Vec<Op> {
    let ops = zooms.iter().map(|id| {
        let mut set = ZoomSet::new(*id);
        change(&mut set);
        set.into()
    });
    ops.collect()
}

fn middle(doc: &EditDocument) -> ZoomFocus {
    let crop = doc.crop.unwrap_or(UnitRect::FULL);
    ZoomFocus::Pinned {
        x: crop.x + crop.w / 2.,
        y: crop.y + crop.h / 2.,
    }
}

impl Picked {
    pub fn new(window: &mut Window, cx: &mut Context<Inspector>) -> Self {
        let knob = Knob::ZoomAmount;
        let default = ZoomCue::DEFAULT_SCALE;
        let amount = cx.new(|cx| {
            InspectorSlider::new(
                knob.label(),
                default,
                knob.range(),
                knob.format(),
                window,
                cx,
            )
            .with_default(default)
        });
        Picked {
            _slid: cx.subscribe(&amount, |this, _, event, cx| {
                this.slid(What::Picked, event, cx);
            }),
            zooms: Vec::new(),
            amount,
        }
    }

    pub fn change(&self, amount: f64) -> (String, Vec<Op>) {
        let ops = all(&self.zooms, |set| set.scale = Some(amount));
        (Knob::ZoomAmount.step(), ops)
    }
}

impl Inspector {
    pub fn picked_amount(&self) -> &Entity<InspectorSlider> {
        &self.picked.amount
    }

    fn picked_cues<'a>(&self, doc: &'a EditDocument) -> Vec<&'a ZoomCue> {
        let cues = doc.zoom.cues.iter();
        cues.filter(|c| self.picked.zooms.contains(&c.id)).collect()
    }

    pub(super) fn selection_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.session.read(cx).selection().iter();
        let zooms = selection.filter_map(|item| match item {
            Item::Zoom(id) => Some(*id),
            _ => None,
        });
        let zooms: Vec<ZoomId> = zooms.collect();
        if zooms == self.picked.zooms {
            return;
        }
        // Another zoom's change would otherwise take the place of this one's.
        self.end_run(cx);
        self.picked.zooms = zooms;
        if !self.picked.zooms.is_empty() {
            self.show(super::Tab::Zoom, cx);
            self.scroll_to_top();
        }
        self.follow(Changes::empty(), window, cx);
    }

    pub(super) fn follow_picked(
        &mut self,
        doc: &EditDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let amount = self.picked_cues(doc).first().map(|cue| cue.scale);
        if let Some(amount) = amount {
            let is_on = self.can_edit(cx) && doc.zoom.enabled;
            follow(&self.picked.amount, amount, is_on, window, cx);
        }
    }

    fn change_picked(
        &mut self,
        step: String,
        change: impl Fn(&mut ZoomSet),
        cx: &mut Context<Self>,
    ) {
        self.change_all(step, all(&self.picked.zooms, change), cx);
    }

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
        let pick = cx.listener(move |this, i: &usize, _, cx| {
            let focus = Some(focuses[*i]);
            this.change_picked(fl!("studio-step-zoom-follow"), |set| set.focus = focus, cx);
        });
        let choice = Segmented::new(
            "picked-follow",
            fl!("studio-zoom-follow"),
            choices.map(|(name, help)| Segment::text(name).help(help)),
        )
        .selected(at)
        .disabled(!can_change)
        .on_select(move |i, window, cx| pick(&i, window, cx));
        column(t.metrics.group_label_spacing)
            .child(label(fl!("studio-zoom-follow"), t))
            .child(choice)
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
        let pick = cx.listener(|this, i: &usize, _, cx| {
            let ease = Some(EASES[*i]);
            this.change_picked(fl!("studio-step-zoom-ease"), |set| set.ease = ease, cx);
        });
        let at = EASES.iter().position(|ease| *ease == cue.ease);
        let choice = Segmented::new("picked-ease", fl!("studio-zoom-ease"), segments)
            .selected(at.unwrap_or(0))
            .disabled(!can_change)
            .on_select(move |i, window, cx| pick(&i, window, cx));
        group(fl!("studio-zoom-ease"), t)
            .child(choice)
            .into_any_element()
    }

    fn picked_amount_row(&self, cues: &[&ZoomCue], t: &Tokens) -> AnyElement {
        let scales = cues.iter().map(|cue| cue.scale);
        let least = scales.clone().fold(f64::INFINITY, f64::min);
        let most = scales.fold(0., f64::max);
        let format = Knob::ZoomAmount.format();
        let mixed = (least < most).then(|| {
            let (least, most) = (format.display(least), format.display(most));
            let range = fl!(
                "studio-zoom-mixed",
                least = least.to_string(),
                most = most.to_string()
            );
            label(range, t)
        });
        column(t.metrics.group_label_spacing)
            .children(mixed)
            .child(self.picked.amount.clone())
            .into_any_element()
    }

    pub(super) fn picked_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let cues = self.picked_cues(doc);
        let Some(first) = cues.first() else {
            return Vec::new();
        };
        let can_edit = self.can_edit(cx);
        let can_change = can_edit && doc.zoom.enabled;
        let (count, locked) = (cues.len(), cues.iter().filter(|cue| cue.locked).count());
        let mut rows = vec![title(fl!("studio-zoom-selected", zooms = count), t)];
        if !doc.zoom.enabled {
            rows.push(reason(fl!("studio-zoom-selected-off"), t));
        }
        rows.push(self.picked_amount_row(&cues, t));
        if count == 1 {
            rows.push(self.follow_row(first, doc, can_change, t, cx));
            rows.push(self.ease_row(first, can_change, t, cx));
        }
        let name = if (1..count).contains(&locked) {
            fl!("studio-zoom-some-locked", locked = locked, zooms = count)
        } else {
            fl!("studio-zoom-lock")
        };
        let is_locked = locked == count;
        let lock = self.switch_row(
            "picked-locked",
            (name, is_locked),
            can_edit,
            t,
            cx,
            |this, on, cx| {
                let zooms = this.picked.zooms.len();
                let step = if on {
                    fl!("studio-step-zoom-lock", zooms = zooms)
                } else {
                    fl!("studio-step-zoom-unlock", zooms = zooms)
                };
                this.change_picked(step, |set| set.locked = Some(on), cx);
            },
        );
        let remove = EditorButton::new("picked-remove")
            .kind(ButtonKind::Bordered)
            .icon(IconName::Trash)
            .label(fl!("studio-step-zoom-remove", zooms = count))
            .disabled(!can_edit)
            .on_click(cx.listener(|this, _, _, cx| {
                let zooms = this.picked.zooms.clone();
                let step = fl!("studio-step-zoom-remove", zooms = zooms.len());
                let ops = zooms
                    .iter()
                    .map(|id| ZoomRemove { id: (*id).into() }.into());
                this.change_all(step, ops, cx);
            }));
        rows.extend([
            column(t.metrics.group_label_spacing)
                .child(lock)
                .child(note(fl!("studio-zoom-lock-help"), t))
                .into_any_element(),
            div().flex().child(remove).into_any_element(),
            heading(fl!("studio-zoom-every"), t),
        ]);
        rows
    }
}
