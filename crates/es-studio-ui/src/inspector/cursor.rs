use super::rows::{DIMMED, beside, column, group, heading, reason};
use super::{Inspector, Knob, What};
use crate::strings::fl;
use es_geom::Rgba;
use es_model::studio::{Ripple, Smoothing, VideoStyle};
use es_model::{Alignment, Swatch};
use es_studio::ops::{CursorSet, KeysSet, RippleChange};
use es_ui::background_names::colour_name;
use es_ui::components::{AlignmentPad, Segment, Segmented, SwatchPick, SwatchStrip};
use es_ui::convert::hsla;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, Context, Hsla, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder,
};

const SMOOTHINGS: [Smoothing; 4] = [
    Smoothing::Slow,
    Smoothing::Smooth,
    Smoothing::Mellow,
    Smoothing::Fast,
];

fn ring_colours() -> Vec<(Rgba, String)> {
    let others = [
        Swatch::red(),
        Swatch::yellow(),
        Swatch::green(),
        Swatch::white(),
    ];
    let blue = (Ripple::default().color, colour_name("blue"));
    let others = others.map(|swatch| (swatch.to_rgba(), colour_name(&swatch.id)));
    std::iter::once(blue).chain(others).collect()
}

/// A colour loses a little on its way through a file.
fn is_same(a: Rgba, b: Rgba) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < 1. / 255.;
    near(a.r, b.r) && near(a.g, b.g) && near(a.b, b.b)
}

impl Inspector {
    fn set_cursor(&mut self, step: String, cursor: CursorSet, cx: &mut Context<Self>) {
        self.change(step, cursor, cx);
    }

    fn pick_ring(&mut self, pick: SwatchPick, cx: &mut Context<Self>) {
        let ring = |color| CursorSet {
            ripple: Some(RippleChange {
                color: Some(color),
                ..RippleChange::default()
            }),
            ..CursorSet::default()
        };
        let step = fl!("studio-step-ring-color");
        match pick {
            SwatchPick::Preset(i) => {
                if let Some((color, _)) = ring_colours().get(i) {
                    self.set_cursor(step, ring(*color), cx);
                }
            }
            SwatchPick::Custom(colour) => {
                let c = gpui::Rgba::from(colour);
                let op = ring(Rgba::new(c.r, c.g, c.b, 1.));
                self.keep_changing(What::Ring, step, [op.into()], cx);
            }
        }
    }

    fn smoothing(
        &self,
        chosen: Smoothing,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let names = [
            fl!("studio-smoothing-slow"),
            fl!("studio-smoothing-smooth"),
            fl!("studio-smoothing-mellow"),
            fl!("studio-smoothing-fast"),
        ];
        let pick = cx.listener(|this, i: &usize, _, cx| {
            let cursor = CursorSet {
                smoothing: Some(SMOOTHINGS[*i]),
                ..CursorSet::default()
            };
            this.set_cursor(fl!("studio-step-smoothing"), cursor, cx);
        });
        let at = SMOOTHINGS.iter().position(|s| *s == chosen);
        let names = names.map(Segment::text);
        let choice = Segmented::new("smoothing", fl!("studio-smoothing"), names)
            .selected(at.unwrap_or(0))
            .disabled(!can_change)
            .on_select(move |i, window, cx| pick(&i, window, cx));
        group(fl!("studio-smoothing"), t)
            .child(choice)
            .into_any_element()
    }

    fn ring(&self, ring: &Ripple, can_change: bool, cx: &mut Context<Self>) -> AnyElement {
        let all = ring_colours();
        let chosen = all.iter().position(|(c, _)| is_same(*c, ring.color));
        let chosen = chosen.map_or(SwatchPick::Custom(hsla(ring.color)), SwatchPick::Preset);
        let presets: Vec<(Hsla, SharedString)> = all
            .into_iter()
            .map(|(colour, name)| (hsla(colour), name.into()))
            .collect();
        let pick = cx.listener(|this, pick: &SwatchPick, _, cx| this.pick_ring(*pick, cx));
        let strip = SwatchStrip::new("ring-color", fl!("studio-ring-color"), presets)
            .selected(chosen)
            .when(can_change, |strip| {
                strip.on_select(move |picked, window, cx| pick(&picked, window, cx))
            });
        div()
            .when(!can_change, |d| d.opacity(DIMMED))
            .child(strip)
            .into_any_element()
    }

    pub(super) fn cursor_rows(
        &self,
        style: &VideoStyle,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let cursor = &style.cursor;
        let has_cursor = self.has_cursor(cx);
        let is_shown = has_cursor && cursor.show;
        let show = (fl!("studio-cursor-show"), cursor.show);
        let show = self.switch_row("cursor-show", show, has_cursor, t, cx, |this, on, cx| {
            let step = match on {
                true => fl!("studio-step-show-cursor"),
                false => fl!("studio-step-hide-cursor"),
            };
            let show = Some(on);
            let cursor = CursorSet {
                show,
                ..CursorSet::default()
            };
            this.set_cursor(step, cursor, cx);
        });
        let hide = (fl!("studio-cursor-hide-still"), cursor.hide_idle);
        let hide = self.switch_row(
            "cursor-hide-still",
            hide,
            is_shown,
            t,
            cx,
            |this, on, cx| {
                let cursor = CursorSet {
                    hide_idle: Some(on),
                    ..CursorSet::default()
                };
                this.set_cursor(fl!("studio-step-hide-still"), cursor, cx);
            },
        );
        let ring = (fl!("studio-cursor-ring"), cursor.ripple.enabled);
        let ring = self.switch_row("cursor-ring", ring, is_shown, t, cx, |this, on, cx| {
            let ripple = RippleChange {
                enabled: Some(on),
                ..RippleChange::default()
            };
            let cursor = CursorSet {
                ripple: Some(ripple),
                ..CursorSet::default()
            };
            this.set_cursor(fl!("studio-step-ring"), cursor, cx);
        });
        let gap = t.metrics.row_spacing;
        let mut rows = vec![
            show.into_any_element(),
            self.slider_row(Knob::CursorSize),
            self.smoothing(cursor.smoothing, is_shown, t, cx),
            self.slider_row(Knob::Blur),
            column(gap)
                .child(hide)
                .child(self.slider_row(Knob::Delay))
                .into_any_element(),
            heading(fl!("studio-clicks"), t),
            self.slider_row(Knob::Shrink),
            column(gap)
                .child(ring)
                .child(self.ring(&cursor.ripple, is_shown && cursor.ripple.enabled, cx))
                .into_any_element(),
        ];
        rows.extend(self.keys_rows(style, t, cx));
        rows
    }

    fn keys_rows(&self, style: &VideoStyle, t: &Tokens, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let keys = &style.keys;
        let has_keys = self.has_keys(cx);
        let is_shown = has_keys && keys.show;
        let show = (fl!("studio-keys-show"), keys.show);
        let show = self.switch_row("keys-show", show, has_keys, t, cx, |this, on, cx| {
            let step = match on {
                true => fl!("studio-step-show-keys"),
                false => fl!("studio-step-hide-keys"),
            };
            let keys = KeysSet {
                show: Some(on),
                ..KeysSet::default()
            };
            this.change(step, keys, cx);
        });
        let pick = cx.listener(|this, at: &Alignment, _, cx| {
            let keys = KeysSet {
                placement: Some(*at),
                ..KeysSet::default()
            };
            this.change(fl!("studio-step-keys-place"), keys, cx);
        });
        let place = AlignmentPad::new("keys-place", fl!("studio-keys-place"))
            .selected(keys.placement)
            .disabled(!is_shown)
            .on_select(move |at, window, cx| pick(&at, window, cx));
        let why = (self.has_cursor(cx) && !has_keys).then(|| reason(fl!("studio-no-keys"), t));
        let mut rows = vec![heading(fl!("studio-keys"), t)];
        rows.extend(why);
        rows.extend([
            show.into_any_element(),
            self.slider_row(Knob::KeysSize),
            beside(fl!("studio-keys-place"), place, t).into_any_element(),
        ]);
        rows
    }
}
