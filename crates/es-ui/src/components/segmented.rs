use std::rc::Rc;

use crate::components::Tip;
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, relative, transparent_black,
};
use gpui_component::Icon;

use crate::{
    a11y::{Accessible, Role},
    components::{
        button::{Interaction, focus_halo, keyed_focus, shows_focus},
        rows::DIMMED,
    },
    icons::IconName,
    motion::{THUMB_GLIDE, tween},
    theme::tokens,
    tokens::{Appearance, Typeset},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    label: SharedString,
    icon: Option<IconName>,
    help: Option<SharedString>,
    disabled: bool,
}

impl Segment {
    pub fn text(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            help: None,
            disabled: false,
        }
    }

    /// The label is still required: assistive technology reads it in place of the glyph.
    pub fn icon(icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: Some(icon),
            help: None,
            disabled: false,
        }
    }

    /// A tooltip for an option whose label alone does not say what it does.
    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// An option that cannot be picked now; `reason` is its tooltip.
    pub fn disabled(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled = true;
        self.help(reason)
    }
}

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    label: SharedString,
    segments: Vec<Segment>,
    selected: Option<usize>,
    height: Option<Pixels>,
    by_label: bool,
    disabled: bool,
    glides: bool,
    preview: Option<(usize, Interaction)>,
    on_select: Option<SelectHandler>,
}

impl Segmented {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        segments: impl IntoIterator<Item = Segment>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            segments: segments.into_iter().collect(),
            selected: Some(0),
            height: None,
            by_label: false,
            disabled: false,
            glides: false,
            preview: None,
            on_select: None,
        }
    }

    pub(crate) fn label(&self) -> &SharedString {
        &self.label
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.selected = Some(index);
        self
    }

    pub fn selected_or_none(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// Each segment as wide as its label, sharing the spare room, instead of all equal.
    pub fn sized_by_label(mut self) -> Self {
        self.by_label = true;
        self
    }

    pub fn height(mut self, height: Pixels) -> Self {
        self.height = Some(height);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Slides the selection to a newly picked segment instead of moving it at once.
    pub fn glide(mut self) -> Self {
        self.glides = true;
        self
    }

    /// Pins one segment, or the whole control for `Focused`, to a state.
    pub fn preview(mut self, index: usize, state: Interaction) -> Self {
        self.preview = Some((index, state));
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx).clone();
        let m = t.metrics;
        let inset = m.control_inset;
        let segment_radius = m.slider_radius - inset;
        let focus = keyed_focus(&self.id, window, cx);
        let pinned = |i: usize| match self.preview {
            Some((p, state)) if p == i => state,
            _ => Interaction::Rest,
        };
        let whole = self.preview.map_or(Interaction::Rest, |(_, s)| s);
        let ring = !self.disabled && shows_focus(&focus, whole, window);
        let count = self.segments.len();
        let selected = self.selected;
        let selected_border = match t.appearance {
            Appearance::Light => t.border,
            Appearance::Dark => transparent_black(),
        };
        let hover_fill = t.bordered_fill;
        let share = 1.0 / count.max(1) as f32;
        let thumb_at = selected.map(|selected| match self.glides {
            true => tween(self.id.clone(), selected as f32, THUMB_GLIDE, window, cx),
            false => selected as f32,
        });
        let thumb = |at: f32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(at * share))
                .w(relative(share))
                .rounded(segment_radius)
                .border(m.hairline)
                .border_color(selected_border)
                .bg(t.selected_segment)
        };
        let interactive = !self.disabled && self.on_select.is_some();
        let can_pick: Vec<bool> = self.segments.iter().map(|s| !s.disabled).collect();
        let segments = self.segments.into_iter().enumerate().map(|(i, segment)| {
            let on = Some(i) == selected;
            let interactive = interactive && !segment.disabled;
            let text = match (segment.disabled, on) {
                (true, _) => t.text_tertiary,
                (false, true) => t.text,
                (false, false) => t.text_secondary,
            };
            let fill = match (on, pinned(i)) {
                (false, Interaction::Hover | Interaction::Pressed) => hover_fill,
                _ => transparent_black(),
            };
            let on_select = self.on_select.clone();
            let by_label = self.by_label;
            div()
                .id(i)
                .map(|d| if by_label { d.flex_auto() } else { d.flex_1() })
                .h_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(6.))
                .rounded(segment_radius)
                .bg(fill)
                .text_color(text)
                .accessible(Role::RadioButton, segment.label.clone())
                .toggled(on)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(count)
                .when(interactive && !on && pinned(i) == Interaction::Rest, |d| {
                    d.hover(move |s| s.bg(hover_fill))
                })
                .when_some(segment.help, |d, help| {
                    d.aria_description(help.clone()).tip(help)
                })
                .map(|d| match segment.icon {
                    Some(icon) => d.child(Icon::new(icon).size(px(14.)).flex_none()),
                    None => d.child(div().truncate().child(segment.label)),
                })
                .when_some(on_select.filter(|_| interactive), |d, on_select| {
                    d.on_click(move |_, window, cx| {
                        if !on {
                            on_select(i, window, cx);
                        }
                    })
                })
        });
        let on_key = self.on_select.clone().filter(|_| interactive);
        div()
            .id(self.id)
            .relative()
            .flex()
            .w_full()
            .h(self.height.unwrap_or(m.slider_height))
            .p(inset)
            .rounded(m.slider_radius)
            .bg(t.segment_track)
            .typeset(t.type_scale.segmented)
            .accessible(Role::RadioGroup, self.label)
            .when(self.disabled, |d| d.opacity(DIMMED))
            .when(!self.disabled, |d| d.track_focus(&focus).tab_index(0))
            .when_some(on_key, |d, on_select| {
                let (before, after) = selected.map_or((count, 0), |i| (i, i + 1));
                d.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let next = match event.keystroke.key.as_str() {
                        "left" | "up" => (0..before).rev().find(|&n| can_pick[n]),
                        "right" | "down" => (after..count).find(|&n| can_pick[n]),
                        _ => return,
                    };
                    cx.stop_propagation();
                    if let Some(next) = next {
                        on_select(next, window, cx);
                    }
                })
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .size_full()
                    .children(thumb_at.map(thumb))
                    .children(segments),
            )
            .when(ring, |d| d.child(focus_halo(&t, m.slider_radius)))
    }
}
