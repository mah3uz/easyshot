use super::styled::{Patch, Styled, chosen, shared};
use super::{PickedKnob, buttons, header};
use crate::inspector::rows::{DIMMED, beside, column, label};
use crate::inspector::{Inspector, What};
use crate::strings::fl;
use crate::timeline::kinds::PieceKind;
use crate::timeline::kinds::drawings::name;
use es_anno::{BundledText, StylePatch};
use es_model::shape::FillStyle;
use es_model::studio::EditDocument;
use es_model::{Arrowhead, Swatch, TextProps};
use es_ui::components::choice_menu::Pick;
use es_ui::components::drawing::{
    Emphasis, FontPicked, FontPicker, SizeField, SizePicked, align_picker, dash_picker,
    emphasis_picker, head_menu, none_pill, swatch_strip,
};
use es_ui::components::{ButtonKind, EditorButton, Segment, Segmented, StrokeDots};
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, IntoElement, ParentElement, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder, px,
};
use std::rc::Rc;

const FILLS: [FillStyle; 2] = [FillStyle::None, FillStyle::Solid];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::inspector) enum Painted {
    Shape,
    Behind,
}

pub(super) struct TextOptions {
    size: Entity<SizeField>,
    fonts: Option<Entity<FontPicker>>,
    is_reading_fonts: bool,
    _subscriptions: Vec<Subscription>,
}

impl TextOptions {
    pub fn new(window: &mut Window, cx: &mut Context<Inspector>) -> Self {
        let size = cx.new(|cx| SizeField::new(window, cx));
        let on_change = cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.follow_text(window, cx);
        });
        let on_pick = cx.subscribe(&size, |this, _, picked: &SizePicked, cx| {
            this.restyle(StylePatch::FontSize(picked.0), cx);
        });
        TextOptions {
            size,
            fonts: None,
            is_reading_fonts: false,
            _subscriptions: vec![on_change, on_pick],
        }
    }
}

fn mixed(name: String, is_mixed: bool, t: &Tokens) -> Div {
    match is_mixed {
        true => beside(name, label(fl!("studio-mixed"), t), t),
        false => label(name, t),
    }
}

fn option<T>(name: String, value: &Option<T>, control: impl IntoElement, t: &Tokens) -> AnyElement {
    column(t.metrics.group_label_spacing)
        .child(mixed(name, value.is_none(), t))
        .child(control)
        .into_any_element()
}

fn emphasis(all: &[Styled]) -> [Option<bool>; 3] {
    let shared = |read: fn(&TextProps) -> bool| {
        shared(all, |styled| styled.text().map(read)).unwrap_or_default()
    };
    [
        shared(|text| text.is_bold),
        shared(|text| text.is_italic),
        shared(|text| text.is_underline),
    ]
}

impl Inspector {
    fn styled(&self, cx: &Context<Self>) -> Vec<Styled> {
        let document = self.document(cx);
        let kind = self.tab.is_for();
        let styled = document.zip(kind);
        styled.map_or_else(Vec::new, |(doc, kind)| {
            chosen(kind, &self.picked.placed, &doc)
        })
    }

    fn restyle(&mut self, style: StylePatch, cx: &mut Context<Self>) {
        self.repaint(Patch::Style(style), None, cx);
    }

    fn repaint(&mut self, patch: Patch, dragged: Option<Painted>, cx: &mut Context<Self>) {
        let ops: Vec<_> = (self.styled(cx).iter())
            .filter_map(|styled| styled.patched(&patch))
            .collect();
        if ops.is_empty() || !self.can_edit(cx) {
            return;
        }
        let step = match (self.tab.is_for(), &patch) {
            (Some(PieceKind::Titles), _) => fl!("studio-step-title-style"),
            (_, Patch::Style(StylePatch::Swatch(_))) => fl!("studio-step-drawing-color"),
            _ => fl!("studio-step-drawing-style"),
        };
        match dragged {
            Some(painted) => self.keep_changing(What::Painted(painted), step, ops, cx),
            None => self.change_all(step, ops, cx),
        }
        // The size of a text on a video says nothing about one on a screenshot.
        let is_a_size = matches!(patch, Patch::Style(StylePatch::FontSize(_)));
        if let (Some(PieceKind::Drawings), Patch::Style(style)) = (self.tab.is_for(), patch)
            && !is_a_size
        {
            let last = self.timeline.read(cx).drawing_style().clone();
            last.update(cx, |last, cx| {
                let preset = style.apply_to_preset(&last.preset());
                last.changed(preset, cx);
            });
        }
    }

    fn picks<T: 'static>(
        &self,
        patch: impl Fn(T) -> StylePatch + 'static,
        cx: &Context<Self>,
    ) -> Option<Pick<T>> {
        let this = cx.weak_entity();
        self.can_edit(cx).then(|| -> Pick<T> {
            Rc::new(move |value, _, cx| {
                let patch = patch(value);
                let _ = this.update(cx, |this, cx| this.restyle(patch, cx));
            })
        })
    }

    /// The well of any colour tells of each one while it is dragged, which is one step.
    fn paints(&self, painted: Painted, cx: &Context<Self>) -> Option<Pick<Swatch>> {
        let this = cx.weak_entity();
        self.can_edit(cx).then(|| -> Pick<Swatch> {
            Rc::new(move |swatch, _, cx| {
                let is_dragged = Swatch::by_id(&swatch.id).is_none();
                let _ = this.update(cx, |this, cx| {
                    let patch = match painted {
                        Painted::Shape => StylePatch::Swatch(swatch),
                        Painted::Behind => {
                            let alpha = this.strength(cx);
                            StylePatch::TextFill(Some(Swatch { alpha, ..swatch }))
                        }
                    };
                    let dragged = is_dragged.then_some(painted);
                    this.repaint(Patch::Style(patch), dragged, cx);
                });
            })
        })
    }

    fn strength(&self, cx: &Context<Self>) -> f64 {
        if self.tab.is_for() != Some(PieceKind::Titles) {
            return 1.;
        }
        let all = self.styled(cx);
        let mut strengths = all.iter().filter_map(|s| s.read(PickedKnob::TitleStrength));
        strengths
            .next()
            .unwrap_or(PickedKnob::TitleStrength.looks().default)
    }

    pub fn text_size(&self) -> &Entity<SizeField> {
        &self.picked.text.size
    }

    pub fn fonts(&self) -> Option<&Entity<FontPicker>> {
        self.picked.text.fonts.as_ref()
    }

    fn follow_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.styled(cx);
        let Some(size) = shared(&all, Styled::text_size) else {
            return;
        };
        let family = shared(&all, |s| s.text().map(|text| text.font_family.clone())).flatten();
        let is_off = !self.can_edit(cx);
        self.picked.text.size.update(cx, |field, cx| {
            field.show(size, is_off, window, cx);
        });
        if let Some(fonts) = &self.picked.text.fonts {
            fonts.update(cx, |f, cx| f.show(family.as_ref(), is_off, window, cx));
        } else if !std::mem::replace(&mut self.picked.text.is_reading_fonts, true) {
            let families =
                cx.background_spawn(async { BundledText::installed().installed_families() });
            cx.spawn_in(window, async move |this, cx| {
                let families = families.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let fonts = cx.new(|cx| FontPicker::new(&families, window, cx));
                    let on_pick = cx.subscribe(&fonts, |this, _, picked: &FontPicked, cx| {
                        this.restyle(StylePatch::FontFamily(picked.0.clone()), cx);
                    });
                    this.picked.text._subscriptions.push(on_pick);
                    this.picked.text.fonts = Some(fonts);
                    this.follow_text(window, cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn colour_row(&self, all: &[Styled], t: &Tokens, cx: &Context<Self>) -> Option<AnyElement> {
        let colour = shared(all, Styled::colour)?;
        let name = fl!("studio-drawing-color");
        let paints = self.paints(Painted::Shape, cx);
        let strip = swatch_strip("drawing-color", name.clone(), colour.as_ref(), paints);
        Some(option(name, &colour, self.dimmed(strip, cx), t))
    }

    fn dimmed(&self, control: impl IntoElement, cx: &Context<Self>) -> Div {
        let is_off = !self.can_edit(cx);
        div().when(is_off, |d| d.opacity(DIMMED)).child(control)
    }

    fn fill_row(&self, all: &[Styled], t: &Tokens, cx: &Context<Self>) -> Option<AnyElement> {
        let fill = shared(all, Styled::fill)?;
        let name = fl!("studio-drawing-fill");
        let choices = [
            Segment::text(fl!("studio-drawing-outline")),
            Segment::text(fl!("studio-drawing-filled")),
        ];
        let choice = Segmented::new("drawing-fill", name.clone(), choices)
            .selected_or_none(FILLS.iter().position(|f| Some(*f) == fill))
            .disabled(!self.can_edit(cx))
            .on_select(cx.processor(|this, i: usize, _, cx| {
                this.repaint(Patch::Fill(FILLS[i]), None, cx);
            }));
        Some(option(name, &fill, choice, t))
    }

    fn width_row(&self, all: &[Styled], t: &Tokens, cx: &Context<Self>) -> Option<AnyElement> {
        let width = shared(all, Styled::width)?;
        let name = fl!("studio-drawing-width");
        let dots = StrokeDots::new("drawing-width", name.clone())
            .selected(width.unwrap_or_default() as f32)
            .disabled(!self.can_edit(cx))
            .on_select(cx.processor(|this, width: f32, _, cx| {
                this.restyle(StylePatch::StrokeWidth(width.into()), cx);
            }));
        Some(option(name, &width, dots, t))
    }

    fn dash_row(&self, all: &[Styled], t: &Tokens, cx: &Context<Self>) -> Option<AnyElement> {
        let dash = shared(all, |s| s.line().map(|line| line.dash))?;
        let picker = dash_picker(dash, self.picks(StylePatch::Dash, cx), cx);
        Some(option(picker.label().to_string(), &dash, picker, t))
    }

    fn heads_row(&self, all: &[Styled], t: &Tokens, cx: &Context<Self>) -> Option<AnyElement> {
        let start = shared(all, |s| s.arrow().map(|arrow| arrow.arrowhead_start))?;
        let end = shared(all, |s| s.arrow().map(|arrow| arrow.arrowhead_end))?;
        let menu = |id, name: String, head: Option<Arrowhead>, patch: fn(_) -> StylePatch| {
            let menu = head_menu(id, name.clone(), head, self.picks(patch, cx), cx);
            let named = column(t.metrics.group_label_spacing).child(label(name, t));
            named.flex_1().min_w_0().child(menu)
        };
        let start = menu(
            "drawing-start",
            fl!("studio-drawing-start"),
            start,
            StylePatch::ArrowheadStart,
        );
        let end = menu(
            "drawing-end",
            fl!("studio-drawing-end"),
            end,
            StylePatch::ArrowheadEnd,
        );
        let both = div().flex().gap(px(8.)).child(start).child(end);
        Some(both.into_any_element())
    }

    fn text_rows(&self, all: &[Styled], t: &Tokens, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(size) = shared(all, Styled::text_size) else {
            return Vec::new();
        };
        let family = shared(all, |s| s.text().map(|text| text.font_family.clone())).flatten();
        let fonts = div()
            .min_h(t.metrics.control_height)
            .children(self.fonts().cloned());
        let emphasis = emphasis(all);
        let is_shared = size.is_some() && emphasis.iter().all(Option::is_some);
        let on_emphasis = self.picks(
            |(emphasis, is_on)| match emphasis {
                Emphasis::Bold => StylePatch::Bold(is_on),
                Emphasis::Italic => StylePatch::Italic(is_on),
                Emphasis::Underline => StylePatch::Underline(is_on),
            },
            cx,
        );
        let style = div()
            .flex()
            .items_center()
            .justify_between()
            .child(self.picked.text.size.clone())
            .child(self.dimmed(
                emphasis_picker(
                    emphasis.map(Option::unwrap_or_default),
                    on_emphasis.as_ref(),
                    t,
                ),
                cx,
            ));
        let align = shared(all, |s| s.text().map(|text| text.align)).flatten();
        let picker = align_picker(align, self.picks(StylePatch::Align, cx), cx);
        let mut rows = vec![
            option(fl!("studio-drawing-font"), &family, fonts, t),
            option(
                fl!("studio-drawing-text-style"),
                &is_shared.then_some(()),
                style,
                t,
            ),
            option(picker.label().to_string(), &align, picker, t),
        ];
        rows.extend(self.background_row(all, t, cx));
        rows
    }

    fn background_row(&self, all: &[Styled], t: &Tokens, cx: &Context<Self>) -> Option<AnyElement> {
        let behind = shared(all, |s| {
            let fill = s.text()?.fill.clone();
            Some(fill.map(|fill| Swatch { alpha: 1., ..fill }))
        })?;
        let name = fl!("studio-drawing-background");
        let is_none = behind == Some(None);
        let none = none_pill(
            "drawing-no-background",
            is_none,
            self.picks(|()| StylePatch::TextFill(None), cx),
            t,
        );
        let mixed = behind.is_none().then(|| label(fl!("studio-mixed"), t));
        let right = div().flex().items_center().gap(px(8.));
        let right = right.children(mixed).child(none);
        let shown = behind.flatten();
        let paints = self.paints(Painted::Behind, cx);
        let strip = swatch_strip("drawing-background", name.clone(), shown.as_ref(), paints);
        let row = column(t.metrics.group_label_spacing)
            .child(beside(name, right, t))
            .child(self.dimmed(strip, cx));
        Some(row.into_any_element())
    }

    fn edit_text_button(&self, all: &[Styled], cx: &Context<Self>) -> Option<EditorButton> {
        let [only] = all else {
            return None;
        };
        let item = only.text().map(|_| only.item)?;
        let button = EditorButton::new("picked-edit-text")
            .kind(ButtonKind::Bordered)
            .icon(IconName::Pencil)
            .label(fl!("studio-edit-text"))
            .disabled(!self.can_edit(cx));
        Some(button.on_click(cx.listener(move |this, _, _, cx| {
            this.timeline.update(cx, |t, cx| t.edit_text(item, cx));
        })))
    }

    pub(in crate::inspector) fn picked_drawing_rows(
        &self,
        kind: PieceKind,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let all = chosen(kind, &self.picked.placed, doc);
        let words = match (&all[..], kind) {
            (_, PieceKind::Titles) => fl!("studio-title-selected", titles = all.len()),
            ([only], _) => fl!("studio-drawing-selected", name = name(only.shape.tool())),
            _ => fl!("studio-drawings-selected", drawings = all.len()),
        };
        let slider = |knob: PickedKnob| {
            let is_there = all.iter().any(|styled| styled.read(knob).is_some());
            let slider = self.picked.slider(knob).clone();
            is_there.then(|| slider.into_any_element())
        };
        let mut rows = vec![header(words, None, t)];
        rows.extend(self.colour_row(&all, t, cx));
        rows.extend(self.fill_row(&all, t, cx));
        rows.extend(self.width_row(&all, t, cx));
        rows.extend(self.dash_row(&all, t, cx));
        rows.extend(self.heads_row(&all, t, cx));
        rows.extend(self.text_rows(&all, t, cx));
        rows.extend(match kind {
            PieceKind::Titles => slider(PickedKnob::TitleStrength),
            _ => slider(PickedKnob::DrawingOpacity),
        });
        if let [only] = &all[..] {
            rows.extend(self.order_row(only.item, cx));
        }
        let edit = self.edit_text_button(&all, cx);
        rows.push(buttons(edit, self.remove_kind(kind, all.len(), cx)));
        rows
    }
}
