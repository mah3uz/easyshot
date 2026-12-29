use crate::{
    a11y::{Accessible, Role, Toggled},
    icons::IconName,
    tokens::Tokens,
};
use gpui::{
    Div, ElementId, InteractiveElement, ParentElement, Pixels, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::Icon;

const SIZE: Pixels = px(18.);

pub fn checked_of(picked: usize, all: usize) -> Toggled {
    match picked {
        0 => Toggled::False,
        n if n == all => Toggled::True,
        _ => Toggled::Mixed,
    }
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: Toggled,
    t: &Tokens,
) -> Stateful<Div> {
    let on = state != Toggled::False;
    div()
        .id(id)
        .accessible(Role::CheckBox, label)
        .aria_toggled(state)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(SIZE)
        .rounded(px(5.))
        .border_1()
        .border_color(if on { t.on_accent } else { t.text_secondary })
        .bg(if on { t.accent } else { t.window })
        .text_color(t.on_accent)
        .when(on, |d| {
            let icon = match state {
                Toggled::Mixed => IconName::Minus,
                _ => IconName::Check,
            };
            d.child(Icon::new(icon).size(px(12.)))
        })
}
