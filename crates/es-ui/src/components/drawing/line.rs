use crate::components::choice_menu::{Pick, choice_menu, menu_trigger};
use crate::components::{Segment, Segmented};
use crate::fl;
use crate::theme::tokens;
use es_model::{Arrowhead, DashStyle};
use gpui::{App, IntoElement, Styled, prelude::FluentBuilder};

const HEADS: [Arrowhead; 8] = [
    Arrowhead::None,
    Arrowhead::Arrow,
    Arrowhead::Triangle,
    Arrowhead::Square,
    Arrowhead::Dot,
    Arrowhead::Diamond,
    Arrowhead::Inverted,
    Arrowhead::Bar,
];
const DASHES: [DashStyle; 3] = [DashStyle::Solid, DashStyle::Dashed, DashStyle::Dotted];

fn head_title(head: Arrowhead) -> String {
    match head {
        Arrowhead::None => fl!("drawing-none"),
        Arrowhead::Arrow => fl!("arrowhead-arrow"),
        Arrowhead::Triangle => fl!("arrowhead-triangle"),
        Arrowhead::Square => fl!("arrowhead-square"),
        Arrowhead::Dot => fl!("arrowhead-dot"),
        Arrowhead::Diamond => fl!("arrowhead-diamond"),
        Arrowhead::Inverted => fl!("arrowhead-inverted"),
        Arrowhead::Bar => fl!("arrowhead-bar"),
    }
}

pub fn head_menu(
    id: &'static str,
    label: String,
    current: Option<Arrowhead>,
    on_pick: Option<Pick<Arrowhead>>,
    cx: &App,
) -> impl IntoElement + use<> {
    let shown = current.map_or_else(|| fl!("controls-slider-mixed"), head_title);
    let trigger = menu_trigger(id, label, None, Some(shown.into()), on_pick.is_none(), cx)
        .w_full()
        .bg(tokens(cx).track);
    let Some(on_pick) = on_pick else {
        return trigger.into_any_element();
    };
    let choices = HEADS.iter().map(|&h| (h, head_title(h), None)).collect();
    choice_menu(trigger, choices, current, on_pick).into_any_element()
}

pub fn dash_picker(
    current: Option<DashStyle>,
    on_pick: Option<Pick<DashStyle>>,
    cx: &App,
) -> Segmented {
    let choices = [
        Segment::text(fl!("dash-solid")),
        Segment::text(fl!("dash-dashed")),
        Segment::text(fl!("dash-dotted")),
    ];
    let picked = DASHES.iter().position(|d| Some(*d) == current);
    Segmented::new("dash", fl!("dash-a11y"), choices)
        .height(tokens(cx).metrics.control_height)
        .selected_or_none(picked)
        .disabled(on_pick.is_none())
        .when_some(on_pick, |picker, on_pick| {
            picker.on_select(move |i, window, cx| {
                if let Some(&dash) = DASHES.get(i) {
                    on_pick(dash, window, cx);
                }
            })
        })
}
