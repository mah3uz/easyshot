use super::{Inspector, Subtitles};
use crate::inspector::colours::{Colours, Ink, colours};
use crate::inspector::rows::{choice_row, column, group, heading};
use crate::inspector::{Knob, What};
use crate::strings::fl;
use es_geom::Rgba;
use es_model::Swatch;
use es_model::studio::{CaptionPosition, CaptionStyle, EditDocument};
use es_studio::ops::{CaptionStyleSet, CaptionsEnable, Op};
use es_ui::background_names::colour_name;
use es_ui::components::{ButtonKind, EditorButton, Segment, Segmented};
use es_ui::tokens::Tokens;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

const POSITIONS: [CaptionPosition; 3] = [
    CaptionPosition::Top,
    CaptionPosition::Middle,
    CaptionPosition::Bottom,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionInk {
    Words,
    Spoken,
    Panel,
}

/// The number of lines is what a colour or a size of its own leaves as it was.
fn is_highlight(style: &CaptionStyle) -> bool {
    style.max_lines == CaptionStyle::highlight().max_lines
}

/// Those of the styles first, which are not quite the ones of the other tools.
fn bright() -> Colours {
    let white = (CaptionStyle::subtitle().color, colour_name("white"));
    let others = [
        Swatch::yellow(),
        Swatch::green(),
        Swatch::red(),
        Swatch::black(),
    ];
    std::iter::once(white).chain(colours(others)).collect()
}

fn behind() -> Colours {
    let black = CaptionStyle::subtitle().background;
    let black = (Rgba { a: 1., ..black }, colour_name("black"));
    let others = [
        Swatch::white(),
        Swatch::blue(),
        Swatch::red(),
        Swatch::yellow(),
    ];
    std::iter::once(black).chain(colours(others)).collect()
}

pub(crate) fn captions_shown(shows: bool) -> (String, Op) {
    let step = match shows {
        true => fl!("studio-step-captions-show"),
        false => fl!("studio-step-captions-hide"),
    };
    let op = CaptionsEnable {
        enabled: shows,
        language: None,
    };
    (step, op.into())
}

impl Inspector {
    pub fn show_captions(&mut self, shows: bool, cx: &mut Context<Self>) {
        let (step, op) = captions_shown(shows);
        self.change(step, op, cx);
    }

    pub fn pick_caption_style(&mut self, highlights: bool, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let style = match highlights {
            true => CaptionStyle::highlight(),
            false => CaptionStyle::subtitle(),
        };
        let style = CaptionStyle {
            position: document.captions.style.position,
            ..style
        };
        let op = CaptionStyleSet::from(&style);
        self.change(fl!("studio-step-captions-style"), op, cx);
    }

    pub fn pick_caption_position(&mut self, to: CaptionPosition, cx: &mut Context<Self>) {
        let op = CaptionStyleSet {
            position: Some(to),
            ..CaptionStyleSet::default()
        };
        self.change(fl!("studio-step-captions-move"), op, cx);
    }

    pub fn colour_spoken_word(&mut self, colours: bool, cx: &mut Context<Self>) {
        let own = CaptionStyle::highlight().spoken_word_color;
        let op = CaptionStyleSet {
            spoken_word_color: Some(own.filter(|_| colours)),
            ..CaptionStyleSet::default()
        };
        self.change(fl!("studio-step-captions-spoken"), op, cx);
    }

    pub fn show_caption_panel(&mut self, shows: bool, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        let seen = CaptionStyle::subtitle().background.a;
        let op = CaptionStyleSet {
            background: Some(Rgba {
                a: if shows { seen } else { 0. },
                ..document.captions.style.background
            }),
            ..CaptionStyleSet::default()
        };
        self.change(fl!("studio-step-captions-panel"), op, cx);
    }

    fn styles(
        &self,
        style: &CaptionStyle,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let names = [
            fl!("studio-captions-subtitle"),
            fl!("studio-captions-highlight"),
        ];
        let choice = Segmented::new(
            "captions-style",
            fl!("studio-captions-style"),
            names.map(Segment::text),
        )
        .selected(usize::from(is_highlight(style)))
        .disabled(!can_change)
        .on_select(cx.processor(|this, i: usize, _, cx| {
            this.pick_caption_style(i == 1, cx);
        }));
        choice_row(choice, t).into_any_element()
    }

    fn positions(
        &self,
        chosen: CaptionPosition,
        can_change: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let names = [
            fl!("studio-captions-top"),
            fl!("studio-captions-middle"),
            fl!("studio-captions-bottom"),
        ];
        let at = POSITIONS.iter().position(|p| *p == chosen);
        let choice = Segmented::new(
            "captions-position",
            fl!("studio-captions-position"),
            names.map(Segment::text),
        )
        .selected(at.unwrap_or(0))
        .disabled(!can_change)
        .on_select(cx.processor(|this, i: usize, _, cx| {
            this.pick_caption_position(POSITIONS[i], cx);
        }));
        choice_row(choice, t).into_any_element()
    }

    fn inks(
        &self,
        style: &CaptionStyle,
        is_shown: bool,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let ink = |ink, label, step, presets, chosen| Ink {
            what: What::CaptionInk(ink),
            label,
            step,
            presets,
            chosen,
        };
        let words = ink(
            CaptionInk::Words,
            fl!("studio-captions-words"),
            fl!("studio-step-captions-words"),
            bright(),
            style.color,
        );
        let words_label = words.label.clone();
        let words = self.ink_row("captions-words", words, is_shown, cx, |color| {
            CaptionStyleSet {
                color: Some(color),
                ..CaptionStyleSet::default()
            }
            .into()
        });

        let own = style.spoken_word_color;
        let says = (fl!("studio-captions-spoken"), own.is_some());
        let turn = self.switch_row(
            "captions-spoken-on",
            says,
            is_shown,
            t,
            cx,
            Self::colour_spoken_word,
        );
        let spoken = own.map(|chosen| {
            let spoken = ink(
                CaptionInk::Spoken,
                fl!("studio-captions-spoken"),
                fl!("studio-step-captions-spoken"),
                bright(),
                chosen,
            );
            self.ink_row("captions-spoken", spoken, is_shown, cx, |color| {
                CaptionStyleSet {
                    spoken_word_color: Some(Some(color)),
                    ..CaptionStyleSet::default()
                }
                .into()
            })
        });

        let back = style.background;
        let has_panel = back.a > 0.;
        let says = (fl!("studio-captions-panel"), has_panel);
        let panel_turn = self.switch_row(
            "captions-panel-on",
            says,
            is_shown,
            t,
            cx,
            Self::show_caption_panel,
        );
        let panel = has_panel.then(|| {
            let panel = ink(
                CaptionInk::Panel,
                fl!("studio-captions-panel"),
                fl!("studio-step-captions-panel"),
                behind(),
                back,
            );
            self.ink_row("captions-panel", panel, is_shown, cx, move |color| {
                CaptionStyleSet {
                    background: Some(Rgba { a: back.a, ..color }),
                    ..CaptionStyleSet::default()
                }
                .into()
            })
        });
        let gap = t.metrics.row_spacing;
        vec![
            group(words_label, t).child(words).into_any_element(),
            column(gap).child(turn).children(spoken).into_any_element(),
            column(gap)
                .child(panel_turn)
                .children(panel)
                .into_any_element(),
        ]
    }

    fn files(&self, t: &Tokens, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let save = Subtitles::ALL.map(|kind| {
            EditorButton::new(("captions-save", kind as usize))
                .kind(ButtonKind::Bordered)
                .label(kind.label())
                .accessible_label(kind.help())
                .tip(kind.help())
                .on_click(cx.listener(move |this, _, _, cx| this.save_subtitles(kind, cx)))
        });
        let can_make = self.can_edit(cx) && !self.is_listening();
        let again = EditorButton::new("captions-again")
            .kind(ButtonKind::Bordered)
            .label(fl!("studio-captions-again"))
            .disabled(!can_make)
            .on_click(cx.listener(|this, _, _, cx| this.make_again(true, cx)));
        let save = div().flex().gap(px(8.)).children(save);
        vec![
            heading(fl!("studio-captions-save"), t),
            column(t.metrics.row_spacing)
                .child(save)
                .children(self.said(t))
                .into_any_element(),
            heading(fl!("studio-captions-from-sound"), t),
            div().flex().child(again).into_any_element(),
        ]
    }

    pub(in crate::inspector) fn captions_rows(
        &self,
        document: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.playback.read(cx).records().is_none() {
            return Vec::new();
        }
        if self.transcript(cx).is_none() || self.captions.is_making_again {
            return self.making_rows(document, t, cx);
        }
        let can_edit = self.can_edit(cx);
        let captions = &document.captions;
        let style = &captions.style;
        let is_shown = can_edit && captions.enabled;
        let first = self
            .progress(t, cx)
            .or_else(|| self.not_heard_row(document, t, cx));
        let show = (fl!("studio-captions-show"), captions.enabled);
        let show = self.switch_row("captions-show", show, can_edit, t, cx, Self::show_captions);
        let choice = self.look_or_words(cx);
        let mut rows: Vec<AnyElement> = std::iter::once(choice).chain(first).collect();
        rows.extend([
            show.into_any_element(),
            self.styles(style, is_shown, t, cx),
            self.slider_row(Knob::CaptionSize),
            self.positions(style.position, is_shown, t, cx),
            heading(fl!("studio-captions-colors"), t),
        ]);
        rows.extend(self.inks(style, is_shown, t, cx));
        rows.extend(self.files(t, cx));
        rows
    }
}
