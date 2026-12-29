use es_anno::{CurrentStyle, StylePatch};
use es_model::{Swatch, TextBorder};
use es_ui::{
    components::{
        StrokeDots,
        drawing::none_pill,
        rows::{beside, column},
    },
    theme::tokens,
};
use gpui::{Context, Div, ParentElement, Styled};

use super::{Control, LABEL_GAP, ToolOptions};
use crate::strings::fl;
use crate::toolbar::track;

const BORDER_WIDTHS: [f32; 3] = [2., 3., 5.];

fn none(
    id: &'static str,
    control: Control,
    is_on: bool,
    patch: StylePatch,
    page: &ToolOptions,
    cx: &mut Context<ToolOptions>,
) -> Div {
    let pick = page.picks(move |()| patch.clone(), cx);
    let pill = none_pill(id, is_on, Some(pick), tokens(cx));
    track(&page.drawn, control, pill)
}

pub(super) fn fill(page: &ToolOptions, style: &CurrentStyle, cx: &mut Context<ToolOptions>) -> Div {
    let none = none(
        "text-fill-none",
        Control::TextFillNone,
        style.text_fill.is_none(),
        StylePatch::TextFill(None),
        page,
        cx,
    );
    column(LABEL_GAP)
        .child(beside(fl!("editor-text-background"), none, tokens(cx)))
        .child(page.swatch_strip(
            ("text-fill", fl!("editor-text-background")),
            Control::TextFill,
            style.text_fill.as_ref(),
            |swatch| StylePatch::TextFill(Some(swatch)),
            cx,
        ))
}

pub(super) fn border(
    page: &ToolOptions,
    style: &CurrentStyle,
    cx: &mut Context<ToolOptions>,
) -> Div {
    let weak = cx.entity().downgrade();
    let none = none(
        "text-border-none",
        Control::TextBorderNone,
        style.text_border.is_none(),
        StylePatch::TextBorder(None),
        page,
        cx,
    );
    let width = style.text_border.as_ref().map(|b| b.width);
    let keep = width.unwrap_or(TextBorder::default().width);
    let strip = page.swatch_strip(
        ("text-border", fl!("editor-text-border")),
        Control::TextBorder,
        style.text_border.as_ref().map(|b| &b.swatch),
        move |swatch: Swatch| {
            StylePatch::TextBorder(Some(TextBorder {
                swatch,
                width: keep,
            }))
        },
        cx,
    );
    let swatch = style.text_border.as_ref().map(|b| b.swatch.clone());
    let widths = swatch.map(|swatch| {
        let dots = StrokeDots::new("text-border-width", fl!("editor-text-border-width"))
            .widths(BORDER_WIDTHS)
            .selected(width.unwrap_or(keep) as f32)
            .on_select(move |w, _, cx| {
                let border = TextBorder {
                    swatch: swatch.clone(),
                    width: f64::from(w),
                };
                let patch = StylePatch::TextBorder(Some(border));
                let _ = weak.update(cx, |o, cx| o.apply_style(patch, None, cx));
            });
        track(&page.drawn, Control::TextBorderWidth, dots).w_full()
    });
    column(LABEL_GAP)
        .child(beside(fl!("editor-text-border"), none, tokens(cx)))
        .child(strip)
        .children(widths)
}
