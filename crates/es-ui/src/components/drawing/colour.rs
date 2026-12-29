use crate::a11y::{Accessible, Role};
use crate::components::choice_menu::Pick;
use crate::components::{SwatchPick, SwatchStrip};
use crate::fl;
use crate::tokens::{Tokens, Typeset};
use es_model::Swatch;
use gpui::{
    Div, Hsla, InteractiveElement, ParentElement, Rgba, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

pub fn custom_title() -> String {
    fl!("swatch-custom")
}

pub fn swatch_title(swatch: &Swatch) -> String {
    match swatch.id.as_str() {
        "black" => fl!("swatch-black"),
        "red" => fl!("swatch-red"),
        "orange" => fl!("swatch-orange"),
        "yellow" => fl!("swatch-yellow"),
        "green" => fl!("swatch-green"),
        "turquoise" => fl!("swatch-turquoise"),
        "blue" => fl!("swatch-blue"),
        "purple" => fl!("swatch-purple"),
        "pink" => fl!("swatch-pink"),
        "white" => fl!("swatch-white"),
        _ => custom_title(),
    }
}

pub fn swatch_colour(swatch: &Swatch) -> Hsla {
    Rgba {
        r: swatch.red as f32,
        g: swatch.green as f32,
        b: swatch.blue as f32,
        a: swatch.alpha as f32,
    }
    .into()
}

pub fn custom_swatch(colour: Hsla) -> Swatch {
    let rgba = Rgba::from(colour);
    Swatch {
        id: "custom".into(),
        title: custom_title(),
        red: f64::from(rgba.r),
        green: f64::from(rgba.g),
        blue: f64::from(rgba.b),
        alpha: 1.0,
    }
}

pub fn swatch_strip(
    id: &'static str,
    label: String,
    current: Option<&Swatch>,
    on_pick: Option<Pick<Swatch>>,
) -> SwatchStrip {
    let palette = Swatch::palette();
    let pick = current.map(
        |current| match palette.iter().position(|s| s.id == current.id) {
            Some(i) => SwatchPick::Preset(i),
            None => SwatchPick::Custom(swatch_colour(current)),
        },
    );
    let presets: Vec<(Hsla, SharedString)> = palette
        .iter()
        .map(|s| (swatch_colour(s), swatch_title(s).into()))
        .collect();
    SwatchStrip::new(id, label, presets)
        .when_some(pick, SwatchStrip::selected)
        .when_some(on_pick, |strip, on_pick| {
            strip.on_select(move |pick, window, cx| {
                let swatch = match pick {
                    SwatchPick::Preset(i) => Swatch::palette().into_iter().nth(i),
                    SwatchPick::Custom(colour) => Some(custom_swatch(colour)),
                };
                if let Some(swatch) = swatch {
                    on_pick(swatch, window, cx);
                }
            })
        })
}

pub fn none_pill(
    id: &'static str,
    is_on: bool,
    on_pick: Option<Pick<()>>,
    t: &Tokens,
) -> Stateful<Div> {
    let (hover, accent) = (t.hover_fill, t.accent);
    div()
        .id(id)
        .border(t.metrics.focus_ring)
        .border_color(accent.opacity(0.))
        .px(px(10.))
        .h(px(20.))
        .flex()
        .items_center()
        .rounded(t.metrics.slider_radius)
        .bg(if is_on {
            t.selected_segment
        } else {
            t.segment_track
        })
        .text_color(if is_on { t.text } else { t.text_secondary })
        .typeset(t.type_scale.label)
        .accessible(Role::Button, fl!("drawing-none"))
        .toggled(is_on)
        .when_some(on_pick, |d, on_pick| {
            d.tab_index(0)
                .focus_visible(move |s| s.border_color(accent.opacity(0.72)))
                .hover(move |s| s.bg(hover))
                .on_click(move |_, window, cx| on_pick((), window, cx))
        })
        .child(fl!("drawing-none"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_custom_colour_survives_the_round_trip_through_the_swatch() {
        let picked = swatch_colour(&Swatch::orange());
        let back = custom_swatch(picked);
        assert!((back.red - 1.0).abs() < 1e-3 && (back.blue - 0.08).abs() < 1e-3);
        assert_eq!(swatch_title(&back), custom_title());
    }
}
