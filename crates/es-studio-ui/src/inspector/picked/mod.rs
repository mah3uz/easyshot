mod zoom;

use super::{Inspector, Knob, Tab, What, follow};
use crate::{Changes, Item};
use es_model::studio::{EditDocument, ZoomCue};
use es_studio::ops::Op;
use es_ui::components::{ButtonKind, EditorButton, InspectorSlider};
use es_ui::icons::IconName;
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, Styled, Subscription, Window, div,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PickedKnob {
    ZoomAmount,
}

impl PickedKnob {
    const ALL: [PickedKnob; 1] = [PickedKnob::ZoomAmount];

    fn looks_like(self) -> Knob {
        match self {
            PickedKnob::ZoomAmount => Knob::ZoomAmount,
        }
    }

    fn default(self) -> f64 {
        match self {
            PickedKnob::ZoomAmount => ZoomCue::DEFAULT_SCALE,
        }
    }

    fn is_on(self, doc: &EditDocument) -> bool {
        match self {
            PickedKnob::ZoomAmount => doc.zoom.enabled,
        }
    }

    fn read(self, item: Item, doc: &EditDocument) -> Option<f64> {
        match self {
            PickedKnob::ZoomAmount => zoom::amount(item, doc),
        }
    }

    fn op(self, item: Item, value: f64) -> Option<Op> {
        match self {
            PickedKnob::ZoomAmount => zoom::set(item, |set| set.scale = Some(value)),
        }
    }
}

fn tab_of(item: Item) -> Option<Tab> {
    match item {
        Item::Zoom(_) => Some(Tab::Zoom),
        _ => None,
    }
}

pub(super) struct Picked {
    items: Vec<Item>,
    sliders: [Entity<InspectorSlider>; PickedKnob::ALL.len()],
    _subscriptions: Vec<Subscription>,
}

impl Picked {
    pub fn new(window: &mut Window, cx: &mut Context<Inspector>) -> Self {
        let mut subscriptions = Vec::new();
        let sliders = PickedKnob::ALL.map(|knob| {
            let looks = knob.looks_like();
            let (slider, slid) = Inspector::slider_for(
                What::Picked(knob),
                looks.label(),
                knob.default(),
                looks.range(),
                looks.format(),
                window,
                cx,
            );
            subscriptions.push(slid);
            slider
        });
        Picked {
            items: Vec::new(),
            sliders,
            _subscriptions: subscriptions,
        }
    }

    pub fn change(&self, knob: PickedKnob, value: f64) -> (String, Vec<Op>) {
        let ops = self.items.iter().filter_map(|item| knob.op(*item, value));
        (knob.looks_like().step(), ops.collect())
    }

    fn slider(&self, knob: PickedKnob) -> &Entity<InspectorSlider> {
        &self.sliders[knob as usize]
    }
}

impl Inspector {
    pub fn picked_amount(&self) -> &Entity<InspectorSlider> {
        self.picked.slider(PickedKnob::ZoomAmount)
    }

    pub(super) fn selection_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.session.read(cx).selection().iter().copied();
        let items: Vec<Item> = selection.filter(|item| tab_of(*item).is_some()).collect();
        if items == self.picked.items {
            return;
        }
        // Another piece's change would otherwise take the place of this one's.
        self.end_run(cx);
        if let Some(tab) = items.first().copied().and_then(tab_of) {
            self.show(tab, cx);
            self.scroll_to_top();
        }
        self.picked.items = items;
        self.follow(Changes::empty(), window, cx);
    }

    pub(super) fn follow_picked(
        &mut self,
        doc: &EditDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for knob in PickedKnob::ALL {
            let items = self.picked.items.iter();
            let values: Vec<f64> = items.filter_map(|item| knob.read(*item, doc)).collect();
            if !values.is_empty() {
                let is_on = self.can_edit(cx) && knob.is_on(doc);
                follow(self.picked.slider(knob), &values, is_on, window, cx);
            }
        }
    }

    fn change_picked(
        &mut self,
        step: String,
        op: impl Fn(Item) -> Option<Op>,
        cx: &mut Context<Self>,
    ) {
        let ops: Vec<Op> = self.picked.items.iter().copied().filter_map(op).collect();
        self.change_all(step, ops, cx);
    }

    fn picked_remove(
        &self,
        name: String,
        remove: fn(Item) -> Option<Op>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = EditorButton::new("picked-remove")
            .kind(ButtonKind::Bordered)
            .icon(IconName::Trash)
            .label(name.clone())
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_picked(name.clone(), remove, cx);
            }));
        div().flex().child(button).into_any_element()
    }
}
