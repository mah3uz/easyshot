use crate::keys::PANEL;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AppContext, Context, Div, Entity, InteractiveElement, MouseButton, ParentElement, Stateful,
    Styled, Subscription, Window, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputEvent, InputState};

/// A field over what it changes, with all of it selected. `done` is told whether Enter ended it.
pub(crate) fn open<T: 'static>(
    text: String,
    window: &mut Window,
    cx: &mut Context<T>,
    done: fn(&mut T, bool, &mut Window, &mut Context<T>),
) -> (Entity<InputState>, Subscription) {
    let field = cx.new(|cx| InputState::new(window, cx).default_value(text));
    let typed = cx.subscribe_in(
        &field,
        window,
        move |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => done(this, true, window, cx),
            InputEvent::Blur => done(this, false, window, cx),
            InputEvent::Change | InputEvent::Focus => {}
        },
    );
    field.update(cx, |field, cx| {
        field.focus(window, cx);
        field.select_all(window, cx);
    });
    (field, typed)
}

pub(crate) fn over(
    id: &'static str,
    field: &Entity<InputState>,
    label: String,
    t: &Tokens,
) -> Stateful<Div> {
    let field = Input::new(field)
        .xsmall()
        .typeset(t.type_scale.label)
        .aria_label(label);
    div()
        .id(id)
        .key_context(PANEL)
        .absolute()
        .rounded(px(6.))
        .bg(t.window)
        .shadow_md()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(field)
}
