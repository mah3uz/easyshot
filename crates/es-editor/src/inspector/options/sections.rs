use es_anno::{CurrentStyle, StylePatch};
use es_model::{Arrowhead, DashStyle};
use es_ui::{
    components::{
        Segment, Segmented, StrokeDots,
        drawing::{dash_picker, head_menu},
    },
    theme::tokens,
};
use gpui::{Context, Div, ParentElement, Styled, Window, div, prelude::FluentBuilder, px};

use super::{Control, ToolOptions, facets::Facets, section, text_style};
use crate::strings::fl;
use crate::toolbar::track;

pub(super) fn content(
    page: &mut ToolOptions,
    f: Facets,
    style: &CurrentStyle,
    window: &mut Window,
    cx: &mut Context<ToolOptions>,
) -> Div {
    if f.text {
        return text_style::content(page, style, window, cx);
    }
    let t = tokens(cx).clone();
    let weak = cx.entity().downgrade();
    let strength = f.strength.then(|| page.strength(window, cx));
    let colour = f
        .colour
        .then(|| section(fl!("editor-color"), page.swatches(&style.swatch, cx), &t));
    let stroke = f.stroke.then(|| {
        let dots = StrokeDots::new("stroke", fl!("editor-stroke-width"))
            .selected(style.stroke_width as f32)
            .on_select(move |width, _, cx| {
                let patch = StylePatch::StrokeWidth(f64::from(width));
                let _ = weak.update(cx, |o, cx| o.apply_style(patch, None, cx));
            });
        section(
            fl!("editor-stroke-width"),
            track(&page.drawn, Control::Stroke, dots).w_full(),
            &t,
        )
    });
    div()
        .flex()
        .flex_col()
        .when_some(colour, |d, c| d.child(c))
        .when_some(stroke, |d, s| d.child(s))
        .when(f.heads, |d| d.child(heads(page, style, cx)))
        .when(f.dash, |d| d.child(dash(page, style.dash, cx)))
        .when(f.mode, |d| d.child(highlighter_mode(page, cx)))
        .when_some(strength, |d, s| {
            d.child(track(&page.drawn, Control::Strength, s).w_full())
        })
}

fn heads(page: &ToolOptions, style: &CurrentStyle, cx: &mut Context<ToolOptions>) -> Div {
    let menu = |control,
                id: &'static str,
                label: String,
                current: Arrowhead,
                patch: fn(Arrowhead) -> StylePatch,
                cx: &mut Context<ToolOptions>| {
        let pick = page.picks(patch, cx);
        let menu = head_menu(id, label.clone(), Some(current), Some(pick), cx);
        let menu = track(&page.drawn, control, menu).flex_1();
        section(label, menu, tokens(cx)).flex_1()
    };
    let start = menu(
        Control::ArrowStart,
        "arrow-start",
        fl!("editor-arrowhead-start"),
        style.arrowhead_start,
        StylePatch::ArrowheadStart,
        cx,
    );
    let end = menu(
        Control::ArrowEnd,
        "arrow-end",
        fl!("editor-arrowhead-end"),
        style.arrowhead_end,
        StylePatch::ArrowheadEnd,
        cx,
    );
    div().flex().gap(px(8.)).child(start).child(end)
}

fn dash(page: &ToolOptions, current: DashStyle, cx: &mut Context<ToolOptions>) -> Div {
    let pick = page.picks(StylePatch::Dash, cx);
    section(
        fl!("editor-line-style"),
        track(
            &page.drawn,
            Control::Dash,
            dash_picker(Some(current), Some(pick), cx),
        )
        .w_full(),
        tokens(cx),
    )
}

fn highlighter_mode(page: &ToolOptions, cx: &mut Context<ToolOptions>) -> Div {
    let weak = cx.entity().downgrade();
    let straight = page.doc.read(cx).editor().highlighter_straight();
    let segmented = Segmented::new(
        "highlighter-mode",
        fl!("editor-highlighter-mode"),
        [
            Segment::text(fl!("editor-highlighter-freehand")),
            Segment::text(fl!("editor-highlighter-straight")),
        ],
    )
    .height(tokens(cx).metrics.control_height)
    .selected(usize::from(straight))
    .on_select(move |i, _, cx| {
        if (i == 1) != straight {
            let _ = weak.update(cx, |o, cx| o.switch_highlighter_mode(cx));
        }
    });
    section(
        fl!("editor-highlighter-mode"),
        track(&page.drawn, Control::HighlighterMode, segmented).w_full(),
        tokens(cx),
    )
}
