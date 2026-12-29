use super::rows::DIMMED;
use super::{Inspector, What};
use es_geom::Rgba;
use es_model::Swatch;
use es_studio::ops::Op;
use es_ui::background_names::colour_name;
use es_ui::components::{SwatchPick, SwatchStrip};
use es_ui::convert::hsla;
use gpui::{
    AnyElement, Context, Hsla, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder,
};

pub(super) type Colours = Vec<(Rgba, String)>;

pub(super) fn colours(swatches: impl IntoIterator<Item = Swatch>) -> Colours {
    let swatches = swatches.into_iter();
    swatches
        .map(|swatch| (swatch.to_rgba(), colour_name(&swatch.id)))
        .collect()
}

/// A colour loses a little on its way through a file.
fn is_same(a: Rgba, b: Rgba) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < 1. / 255.;
    near(a.r, b.r) && near(a.g, b.g) && near(a.b, b.b)
}

pub(super) struct Ink {
    pub what: What,
    pub label: String,
    pub step: String,
    pub presets: Colours,
    pub chosen: Rgba,
}

impl Inspector {
    /// `op` gets an opaque colour. A drag in the picker is one step.
    pub(super) fn ink_row(
        &self,
        id: &'static str,
        ink: Ink,
        can_change: bool,
        cx: &mut Context<Self>,
        op: impl Fn(Rgba) -> Op + 'static,
    ) -> AnyElement {
        let Ink {
            what,
            label,
            step,
            presets: all,
            chosen,
        } = ink;
        let at = all.iter().position(|(c, _)| is_same(*c, chosen));
        let opaque = hsla(chosen).opacity(1.);
        let picked = at.map_or(SwatchPick::Custom(opaque), SwatchPick::Preset);
        let colours: Vec<Rgba> = all.iter().map(|(colour, _)| *colour).collect();
        let presets: Vec<(Hsla, SharedString)> = all
            .into_iter()
            .map(|(colour, name)| (hsla(colour), name.into()))
            .collect();
        let pick = cx.processor(move |this, pick, _, cx| match pick {
            SwatchPick::Preset(i) => this.change(step.clone(), op(colours[i]), cx),
            SwatchPick::Custom(colour) => {
                let c = gpui::Rgba::from(colour);
                let op = op(Rgba::new(c.r, c.g, c.b, 1.));
                this.keep_changing(what, step.clone(), [op], cx);
            }
        });
        let strip = SwatchStrip::new(id, label, presets)
            .selected(picked)
            .when(can_change, |strip| strip.on_select(pick));
        div()
            .when(!can_change, |d| d.opacity(DIMMED))
            .child(strip)
            .into_any_element()
    }
}
