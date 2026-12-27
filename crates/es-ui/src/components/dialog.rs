use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    ParentElement, RenderOnce, SharedString, Styled, Window, black, div, prelude::FluentBuilder,
    px,
};

use crate::{
    a11y::{Accessible, Role},
    theme::tokens,
    tokens::Typeset,
};

#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    label: SharedString,
    message: SharedString,
    detail: Option<SharedString>,
    focus: Option<FocusHandle>,
    buttons: Vec<AnyElement>,
}

impl Dialog {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            message: SharedString::default(),
            detail: None,
            focus: None,
            buttons: Vec::new(),
        }
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = message.into();
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Focused by the caller as the dialog opens, so Tab goes to the buttons.
    pub fn focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }
}

impl ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.buttons.extend(elements);
    }
}

impl RenderOnce for Dialog {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx).clone();
        div()
            .id(self.id)
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.4))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("panel")
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .w(px(420.))
                    .p(px(20.))
                    .rounded(t.metrics.popover_radius)
                    .bg(t.window)
                    .border(t.metrics.hairline)
                    .border_color(t.border)
                    .text_color(t.text)
                    .typeset(t.type_scale.label)
                    .accessible(Role::AlertDialog, self.label)
                    .when_some(self.focus, |d, focus| d.track_focus(&focus))
                    .child(self.message)
                    .when_some(self.detail, |d, detail| {
                        d.child(div().text_color(t.text_secondary).child(detail))
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .children(self.buttons),
                    ),
            )
    }
}
