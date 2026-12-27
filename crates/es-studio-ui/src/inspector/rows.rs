use super::{Inspector, Knob, Wanted};
use es_ui::a11y::{Accessible, Role};
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString,
    Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::{Disableable, Sizable, switch::Switch};

pub(super) const GAP: Pixels = px(14.);
pub(super) const DIMMED: f32 = 0.48;
const LEADING: Pixels = px(16.);
const SWITCH_ROW: Pixels = px(20.);

pub(super) fn label(text: String, t: &Tokens) -> Div {
    div()
        .typeset(t.type_scale.label)
        .text_color(t.text_secondary)
        .child(text)
}

pub(super) fn group(name: String, t: &Tokens) -> Div {
    column(t.metrics.group_label_spacing).child(label(name, t))
}

pub(super) fn beside(name: String, control: impl IntoElement, t: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(label(name, t))
        .child(control)
}

pub(super) fn column(gap: Pixels) -> Div {
    div().flex().flex_col().gap(gap)
}

pub(super) fn heading(name: String, t: &Tokens) -> AnyElement {
    div()
        .mx(-t.metrics.inspector_padding)
        .px(t.metrics.inspector_padding)
        .pt(GAP)
        .border_t(t.metrics.hairline)
        .border_color(t.separator)
        .typeset(t.type_scale.title)
        .child(name)
        .into_any_element()
}

pub(super) fn reason(why: impl Into<SharedString>, t: &Tokens) -> AnyElement {
    let why = why.into();
    div()
        .id("inspector-reason")
        .accessible(Role::Status, why.clone())
        .typeset(t.type_scale.footer)
        .line_height(LEADING)
        .text_color(t.text_secondary)
        .child(why)
        .into_any_element()
}

impl Inspector {
    pub(super) fn slider_row(&self, knob: Knob) -> AnyElement {
        self.slider(knob).clone().into_any_element()
    }

    pub(super) fn switch_row(
        &self,
        id: &'static str,
        (name, is_on): (String, bool),
        can_change: bool,
        t: &Tokens,
        cx: &Context<Self>,
        turn: impl Fn(&mut Self, bool, &mut Context<Self>) + 'static,
    ) -> Div {
        let switch = Switch::new(id)
            .checked(is_on)
            .small()
            .disabled(!can_change)
            .accessibility_label(name.clone())
            .on_click(cx.listener(move |this, on: &bool, _, cx| turn(this, *on, cx)));
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(SWITCH_ROW)
            .typeset(t.type_scale.footer)
            .child(
                div()
                    .when(!can_change, |d| d.opacity(DIMMED))
                    .child(name.clone()),
            )
            .child(switch)
    }

    pub(super) fn refusal(&self, wanted: Wanted, t: &Tokens) -> Option<AnyElement> {
        let why = self.refused(wanted)?.clone();
        Some(
            div()
                .id("inspector-refusal")
                .accessible(Role::Alert, why.clone())
                .typeset(t.type_scale.footer)
                .line_height(LEADING)
                .text_color(t.destructive)
                .child(why)
                .into_any_element(),
        )
    }
}
