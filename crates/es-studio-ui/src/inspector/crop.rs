use super::rows::{beside, drop_button, group, note, title};
use super::{Inspector, Tab, follow};
use crate::strings::fl;
use crate::window::Cropping;
use es_anno::crop::{AspectPreset, CropState};
use es_model::studio::{EditDocument, Source};
use es_ui::components::crop_frame::aspect_title;
use es_ui::components::{
    ButtonKind, EditorButton, HasMenu, InspectorSlider, Menu, MenuEntry, SliderEvent, ValueFormat,
};
use es_ui::tokens::Tokens;
use gpui::{
    Anchor, AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Styled, Subscription, Window, div, px,
};
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Width,
    Height,
}

impl Side {
    const ALL: [Side; 2] = [Side::Width, Side::Height];

    fn read(self, state: &CropState) -> f64 {
        let (width, height) = state.output_size();
        match self {
            Side::Width => width.into(),
            Side::Height => height.into(),
        }
    }

    fn range(self, state: &CropState) -> RangeInclusive<f64> {
        let (least, most) = (state.min_size(), state.max_size());
        match self {
            Side::Width => least.width.ceil()..=most.width.round(),
            Side::Height => least.height.ceil()..=most.height.round(),
        }
    }

    fn set(self, state: &mut CropState, value: f64) {
        match self {
            Side::Width => state.set_width(value.round()),
            Side::Height => state.set_height(value.round()),
        }
    }
}

type Sized = (Side, Entity<InspectorSlider>, Subscription);

pub(super) struct Crop {
    cropping: Entity<Cropping>,
    sizes: Vec<Sized>,
}

impl Crop {
    pub fn new(cropping: Entity<Cropping>) -> Self {
        Crop {
            cropping,
            sizes: Vec::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        !self.sizes.is_empty()
    }
}

fn others(document: &EditDocument) -> Vec<&Source> {
    let Some((first, rest)) = document.sources.split_first() else {
        return Vec::new();
    };
    let ratio = |s: &Source| f64::from(s.width) / f64::from(s.height);
    let is_other = |s: &&Source| {
        let is_used = document.clips.iter().any(|clip| clip.span.source == s.id);
        is_used && (ratio(s) / ratio(first) - 1.).abs() > 0.01
    };
    rest.iter().filter(is_other).collect()
}

impl Inspector {
    pub(super) fn crop_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.crop.cropping.read(cx).state().cloned() else {
            if self.crop.is_open() {
                self.crop.sizes.clear();
                if self.tab == Tab::Crop {
                    self.show(self.tab_before, cx);
                }
                cx.notify();
            }
            return;
        };
        if !self.crop.is_open() {
            let sizes = Side::ALL.map(|side| Self::size_slider(side, &state, window, cx));
            self.crop.sizes.extend(sizes);
            self.show(Tab::Crop, cx);
        }
        for (side, slider, _) in &self.crop.sizes {
            let range = side.range(&state);
            slider.update(cx, |slider, cx| slider.set_range(range, cx));
            follow(slider, &[side.read(&state)], true, window, cx);
        }
        cx.notify();
    }

    fn size_slider(
        side: Side,
        state: &CropState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Sized {
        let label = match side {
            Side::Width => fl!("studio-crop-width"),
            Side::Height => fl!("studio-crop-height"),
        };
        let (range, format) = (side.range(state), ValueFormat::pixels());
        let whole = side.read(&CropState::new(state.image_size()));
        let slider = cx.new(|cx| {
            InspectorSlider::new(label, side.read(state), range, format, window, cx)
                .with_default(whole)
        });
        let slid = cx.subscribe(&slider, move |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Changed(value) | SliderEvent::Reset(value) = *event {
                let cropping = &this.crop.cropping;
                cropping.update(cx, |c, cx| c.change(cx, |state| side.set(state, value)));
            }
        });
        (side, slider, slid)
    }

    pub fn crop_size(&self, side: Side) -> Option<&Entity<InspectorSlider>> {
        let mut sizes = self.crop.sizes.iter();
        sizes
            .find(|(s, ..)| *s == side)
            .map(|(_, slider, _)| slider)
    }

    fn crop_shape(&self, t: &Tokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chosen = self.crop.cropping.read(cx).state()?.aspect();
        let label = fl!("studio-crop-shape");
        let shown = aspect_title(chosen).into();
        let cropping = self.crop.cropping.clone();
        let menu = move |_: &mut App| {
            let choices = AspectPreset::ALL.map(|aspect| {
                let cropping = cropping.clone();
                MenuEntry::new(aspect_title(aspect))
                    .checked(aspect == chosen)
                    .on_click(move |_, _, cx| {
                        cropping.update(cx, |c, cx| c.set_aspect(aspect, cx));
                    })
            });
            Menu::new().items(choices)
        };
        let button = drop_button("crop-shape", label.clone(), shown, false, t)
            .w(px(168.))
            .tab_index(0)
            .drop_menu(Anchor::TopRight, menu);
        Some(beside(label, button, t).into_any_element())
    }

    pub(super) fn crop_rows(
        &self,
        document: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let press = |act: fn(&mut Cropping, &mut Context<Cropping>)| {
            let cropping = self.crop.cropping.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| cropping.update(cx, act)
        };
        let buttons = div()
            .flex()
            .gap(px(8.))
            .child(
                EditorButton::new("crop-reset")
                    .label(fl!("studio-crop-reset"))
                    .tip(fl!("studio-crop-reset-help"))
                    .on_click(press(Cropping::reset)),
            )
            .child(div().flex_1())
            .child(
                EditorButton::new("crop-cancel")
                    .label(fl!("studio-crop-cancel"))
                    .tip(fl!("studio-crop-cancel-help"))
                    .on_click(press(Cropping::cancel)),
            )
            .child(
                EditorButton::new("crop-done")
                    .kind(ButtonKind::Prominent)
                    .label(fl!("studio-crop-done"))
                    .tip(fl!("studio-crop-done-help"))
                    .on_click(press(Cropping::done)),
            );
        let sizes = self.crop.sizes.iter().map(|(_, slider, _)| slider.clone());
        let others = others(document);
        let other = others.first().map(|first| {
            let name = first.path.file_name().unwrap_or_default().to_string_lossy();
            let words = fl!(
                "studio-crop-others",
                videos = others.len(),
                name = name.into_owned()
            );
            note(words, t).into_any_element()
        });
        let heading = title(fl!("studio-crop"), t)
            .child(note(fl!("studio-crop-help"), t))
            .into_any_element();
        [Some(heading), self.crop_shape(t, cx)]
            .into_iter()
            .flatten()
            .chain([group(fl!("studio-crop-size"), t)
                .children(sizes)
                .into_any_element()])
            .chain([buttons.into_any_element()])
            .chain(other)
            .collect()
    }
}
