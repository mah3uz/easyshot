use crate::a11y::{Accessible, Role};
use crate::components::Tip;
use crate::fl;
use crate::icons::IconName;
use crate::theme::tokens;
use crate::tokens::{Tokens, Typeset};
use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::input::{Escape, Input, InputEvent, InputState};

pub const TEXT_SIZE_RANGE: (f64, f64) = (4.0, 300.0);
const STEP_WIDTH: Pixels = px(24.);
const FIELD_WIDTH: Pixels = px(30.);

pub struct SizePicked(pub f64);

pub struct SizeField {
    field: Entity<InputState>,
    size: Option<f64>,
    is_disabled: bool,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<SizePicked> for SizeField {}

fn words(size: Option<f64>) -> SharedString {
    size.map_or_else(|| "–".into(), |size| format!("{size:.0}").into())
}

fn parse_size(text: &str) -> Option<f64> {
    let size: f64 = text.trim().parse().ok()?;
    let (lo, hi) = TEXT_SIZE_RANGE;
    size.is_finite().then(|| size.round().clamp(lo, hi))
}

impl SizeField {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx));
        let focus = field.focus_handle(cx);
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.commit(cx);
                window.blur(cx);
            }
        });
        let selecting = cx.on_focus(&focus, window, Self::select_all);
        let leaving = cx.on_blur(&focus, window, |this, window, cx| {
            this.commit(cx);
            this.show_size(window, cx);
        });
        SizeField {
            field,
            size: None,
            is_disabled: false,
            _subscriptions: [events, selecting, leaving],
        }
    }

    /// Leaves the field alone while it is being typed in.
    pub fn show(
        &mut self,
        size: Option<f64>,
        is_disabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if (self.size, self.is_disabled) != (size, is_disabled) {
            (self.size, self.is_disabled) = (size, is_disabled);
            cx.notify();
        }
        if !self.field.focus_handle(cx).is_focused(window) {
            self.show_size(window, cx);
        }
    }

    pub fn text(&self, cx: &gpui::App) -> SharedString {
        self.field.read(cx).value()
    }

    fn show_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = words(self.size);
        if self.text(cx) != words {
            self.field
                .update(cx, |f, cx| f.set_value(words, window, cx));
        }
    }

    fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |f, cx| f.select_all(window, cx));
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let typed = self.text(cx);
        if typed != words(self.size)
            && let Some(size) = parse_size(&typed)
        {
            // Leaving the field commits again, before the new size has come back.
            self.size = Some(size);
            cx.emit(SizePicked(size));
        }
    }

    fn step(
        &self,
        (id, label, glyph): (&'static str, String, IconName),
        by: f64,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let hover = t.hover_fill;
        let (lo, hi) = TEXT_SIZE_RANGE;
        let next = self.size.filter(|_| !self.is_disabled);
        let next = next.map(|size| (size + by).clamp(lo, hi));
        div()
            .id(id)
            .w(STEP_WIDTH)
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .accessible(Role::Button, label)
            .when_none(&next, |d| d.text_color(t.text_tertiary))
            .when_some(next, |d, next| {
                d.hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(SizePicked(next))))
            })
            .child(gpui_component::Icon::new(glyph).size(px(11.)))
    }
}

impl Focusable for SizeField {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Render for SizeField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let m = t.metrics;
        let rule = || div().w(m.hairline).h(px(13.)).bg(t.separator);
        let (lo, hi) = TEXT_SIZE_RANGE;
        let help = fl!("font-size-help", min = lo, max = hi);
        let is_typing = self.field.focus_handle(cx).is_focused(window);
        let down = ("size-down", fl!("font-size-decrease"), IconName::Minus);
        let up = ("size-up", fl!("font-size-increase"), IconName::Plus);
        div()
            .flex()
            .items_center()
            .h(m.control_height)
            .rounded(m.field_radius)
            .bg(t.track)
            .border(m.hairline)
            .border_color(if is_typing {
                t.accent.opacity(0.72)
            } else {
                t.border
            })
            .overflow_hidden()
            .child(self.step(down, -1., &t, cx))
            .child(rule())
            .child(
                div()
                    .id("size")
                    .w(FIELD_WIDTH)
                    .h_full()
                    .flex()
                    .items_center()
                    .tip(help)
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.select_all(window, cx)),
                    )
                    .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                        cx.stop_propagation();
                        this.show_size(window, cx);
                        window.blur(cx);
                    }))
                    .child(
                        Input::new(&self.field)
                            .appearance(false)
                            .disabled(self.is_disabled)
                            .aria_label(fl!("font-size"))
                            .px(px(2.))
                            .py_0()
                            .text_center()
                            .typeset(t.type_scale.value),
                    ),
            )
            .child(rule())
            .child(self.step(up, 1., &t, cx))
    }
}
