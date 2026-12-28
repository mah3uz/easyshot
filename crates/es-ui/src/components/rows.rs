use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{Disableable, Sizable, switch::Switch};

use crate::{
    a11y::{Accessible, Role},
    components::Segmented,
    tokens::{Tokens, Typeset},
};

pub const GAP: Pixels = px(14.);
pub const DIMMED: f32 = 0.48;
const LEADING: Pixels = px(16.);
const SWITCH_ROW: Pixels = px(20.);

pub fn column(gap: Pixels) -> Div {
    div().flex().flex_col().gap(gap)
}

pub fn label(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .typeset(t.type_scale.label)
        .text_color(t.text_secondary)
        .child(text.into())
}

pub fn group(name: impl Into<SharedString>, t: &Tokens) -> Div {
    column(t.metrics.group_label_spacing).child(label(name, t))
}

pub fn beside(name: impl Into<SharedString>, control: impl IntoElement, t: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(label(name, t))
        .child(control)
}

pub fn title(name: impl Into<SharedString>, t: &Tokens) -> Div {
    div().typeset(t.type_scale.title).child(name.into())
}

pub fn heading(name: impl Into<SharedString>, t: &Tokens) -> AnyElement {
    title(name, t)
        .mx(-t.metrics.inspector_padding)
        .px(t.metrics.inspector_padding)
        .pt(GAP)
        .border_t(t.metrics.hairline)
        .border_color(t.separator)
        .into_any_element()
}

pub fn note(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .typeset(t.type_scale.footer)
        .line_height(LEADING)
        .text_color(t.text_secondary)
        .child(text.into())
}

pub fn reason(why: impl Into<SharedString>, t: &Tokens) -> AnyElement {
    let why = why.into();
    note(why.clone(), t)
        .id("inspector-reason")
        .accessible(Role::Status, why)
        .into_any_element()
}

pub fn choice_row(choice: Segmented, t: &Tokens) -> Div {
    group(choice.label().clone(), t).child(choice)
}

pub fn switch_row(
    id: impl Into<ElementId>,
    (name, is_on): (impl Into<SharedString>, bool),
    can_change: bool,
    t: &Tokens,
    on_turn: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    let name = name.into();
    let switch = Switch::new(id)
        .checked(is_on)
        .small()
        .disabled(!can_change)
        .accessibility_label(name.clone())
        .on_click(on_turn);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .h(SWITCH_ROW)
        .typeset(t.type_scale.footer)
        .child(
            div()
                .min_w_0()
                .truncate()
                .when(!can_change, |d| d.opacity(DIMMED))
                .child(name),
        )
        .child(switch)
}
