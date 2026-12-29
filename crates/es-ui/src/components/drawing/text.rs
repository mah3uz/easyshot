use crate::a11y::{Accessible, Role};
use crate::components::choice_menu::Pick;
use crate::components::{Segment, Segmented};
use crate::fl;
use crate::icons::IconName;
use crate::theme::tokens;
use crate::tokens::{Tokens, Typeset};
use es_model::TextAlign;
use gpui::{
    App, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

const ALIGNS: [TextAlign; 3] = [TextAlign::Start, TextAlign::Middle, TextAlign::End];
const EMPHASIS_WIDTH: Pixels = px(90.);

pub fn align_picker(
    current: Option<TextAlign>,
    on_pick: Option<Pick<TextAlign>>,
    cx: &App,
) -> Segmented {
    let choices = [
        Segment::icon(IconName::TextAlignStart, fl!("text-align-start")),
        Segment::icon(IconName::TextAlignCenter, fl!("text-align-center")),
        Segment::icon(IconName::TextAlignEnd, fl!("text-align-end")),
    ];
    let picked = ALIGNS.iter().position(|a| Some(*a) == current);
    Segmented::new("align", fl!("text-align-a11y"), choices)
        .height(tokens(cx).metrics.control_height)
        .selected_or_none(picked)
        .disabled(on_pick.is_none())
        .when_some(on_pick, |picker, on_pick| {
            picker.on_select(move |i, window, cx| {
                if let Some(&align) = ALIGNS.get(i) {
                    on_pick(align, window, cx);
                }
            })
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emphasis {
    Bold,
    Italic,
    Underline,
}

pub fn emphasis_picker(
    on: [bool; 3],
    on_pick: Option<&Pick<(Emphasis, bool)>>,
    t: &Tokens,
) -> impl IntoElement + use<> {
    let all = [
        (
            "bold",
            Emphasis::Bold,
            fl!("text-bold-glyph"),
            fl!("text-bold"),
        ),
        (
            "italic",
            Emphasis::Italic,
            fl!("text-italic-glyph"),
            fl!("text-italic"),
        ),
        (
            "underline",
            Emphasis::Underline,
            fl!("text-underline-glyph"),
            fl!("text-underline"),
        ),
    ];
    let cells = all.into_iter().zip(on);
    let cells = cells.map(|((id, emphasis, glyph, label), is_on)| {
        let fill = if is_on {
            t.selected_segment
        } else {
            gpui::transparent_black()
        };
        let (hover, accent) = (t.hover_fill, t.accent);
        let face = div().child(glyph);
        let face = match emphasis {
            Emphasis::Bold => face.font_weight(FontWeight::BOLD),
            Emphasis::Italic => face.italic(),
            Emphasis::Underline => face.underline(),
        };
        div()
            .id(id)
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(t.metrics.slider_radius - t.metrics.control_inset)
            .border(t.metrics.focus_ring)
            .border_color(accent.opacity(0.))
            .bg(fill)
            .text_color(if is_on { t.text } else { t.text_secondary })
            .accessible(Role::Button, label)
            .toggled(is_on)
            .when_some(on_pick.cloned(), |d, on_pick| {
                d.tab_index(0)
                    .focus_visible(move |s| s.border_color(accent.opacity(0.72)))
                    .hover(move |s| s.bg(hover))
                    .on_click(move |_, window, cx| on_pick((emphasis, !is_on), window, cx))
            })
            .child(face)
    });
    let cells: Vec<_> = cells.collect();
    div()
        .flex()
        .w(EMPHASIS_WIDTH)
        .h(t.metrics.control_height)
        .p(t.metrics.control_inset)
        .rounded(t.metrics.slider_radius)
        .bg(t.segment_track)
        .typeset(t.type_scale.segmented)
        .children(cells)
}
