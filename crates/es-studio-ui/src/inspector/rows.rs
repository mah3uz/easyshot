use super::{Inspector, Knob, Wanted};
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton, IconButton, Tip};
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::{Disableable, Icon, Sizable, switch::Switch};
use std::path::Path;

pub(super) const GAP: Pixels = px(14.);
pub(super) const DIMMED: f32 = 0.48;
const LEADING: Pixels = px(16.);
const SWITCH_ROW: Pixels = px(20.);

pub(super) fn label(text: String, t: &Tokens) -> Div {
    div()
        .typeset(t.type_scale.label)
        .text_color(t.text_secondary)
        .child(text)
}

pub(super) fn group(name: String, t: &Tokens) -> Div {
    column(t.metrics.group_label_spacing).child(label(name, t))
}

pub(super) fn beside(name: String, control: impl IntoElement, t: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(label(name, t))
        .child(control)
}

pub(super) fn column(gap: Pixels) -> Div {
    div().flex().flex_col().gap(gap)
}

pub(super) fn title(name: String, t: &Tokens) -> AnyElement {
    div()
        .typeset(t.type_scale.title)
        .child(name)
        .into_any_element()
}

pub(super) fn heading(name: String, t: &Tokens) -> AnyElement {
    div()
        .mx(-t.metrics.inspector_padding)
        .px(t.metrics.inspector_padding)
        .pt(GAP)
        .border_t(t.metrics.hairline)
        .border_color(t.separator)
        .typeset(t.type_scale.title)
        .child(name)
        .into_any_element()
}

pub(super) fn note(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .typeset(t.type_scale.footer)
        .line_height(LEADING)
        .text_color(t.text_secondary)
        .child(text.into())
}

pub(super) fn reason(why: impl Into<SharedString>, t: &Tokens) -> AnyElement {
    let why = why.into();
    note(why.clone(), t)
        .id("inspector-reason")
        .accessible(Role::Status, why)
        .into_any_element()
}

pub(super) fn refused(why: SharedString, t: &Tokens) -> AnyElement {
    div()
        .id("inspector-refusal")
        .accessible(Role::Alert, why.clone())
        .typeset(t.type_scale.footer)
        .line_height(LEADING)
        .text_color(t.destructive)
        .child(why)
        .into_any_element()
}

impl Inspector {
    pub(super) fn slider_row(&self, knob: Knob) -> AnyElement {
        self.slider(knob).clone().into_any_element()
    }

    pub(super) fn switch_row(
        &self,
        id: impl Into<ElementId>,
        (name, is_on): (String, bool),
        can_change: bool,
        t: &Tokens,
        cx: &Context<Self>,
        turn: impl Fn(&mut Self, bool, &mut Context<Self>) + 'static,
    ) -> Div {
        let switch = Switch::new(id)
            .checked(is_on)
            .small()
            .disabled(!can_change)
            .accessibility_label(name.clone())
            .on_click(cx.listener(move |this, on: &bool, _, cx| turn(this, *on, cx)));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .h(SWITCH_ROW)
            .typeset(t.type_scale.footer)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(!can_change, |d| d.opacity(DIMMED))
                    .child(name.clone()),
            )
            .child(switch)
    }

    pub(super) fn add_row(&self, wanted: Wanted, cx: &mut Context<Self>) -> AnyElement {
        let add = EditorButton::new(("file-add", wanted as usize))
            .kind(ButtonKind::Bordered)
            .icon(IconName::Plus)
            .label(match wanted {
                Wanted::Music => fl!("studio-music-add"),
                Wanted::Wallpaper | Wanted::Watermark => fl!("studio-watermark-add"),
            })
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(wanted, cx)));
        div().flex().child(add).into_any_element()
    }

    pub(super) fn file_row(
        &self,
        wanted: Wanted,
        file: &Path,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_edit = self.can_edit(cx);
        let name = file.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        let (icon, removal) = match wanted {
            Wanted::Music => (IconName::Music, fl!("studio-step-no-music")),
            Wanted::Wallpaper | Wanted::Watermark => {
                (IconName::Image, fl!("studio-step-no-watermark"))
            }
        };
        let shown = div()
            .id(("file", wanted as usize))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(6.))
            .typeset(t.type_scale.footer)
            .tip(file.display().to_string())
            .child(
                Icon::new(icon)
                    .size(px(14.))
                    .flex_none()
                    .text_color(t.text_secondary),
            )
            .child(div().min_w_0().truncate().child(name));
        let change = EditorButton::new(("file-change", wanted as usize))
            .kind(ButtonKind::Bordered)
            .height(px(28.))
            .label(fl!("studio-watermark-change"))
            .accessible_label(wanted.prompt())
            .disabled(!can_edit)
            .on_click(cx.listener(move |this, _, _, cx| this.choose(wanted, cx)));
        let remove = IconButton::new(("file-remove", wanted as usize), IconName::Trash, removal)
            .size(px(28.), px(14.))
            .disabled(!can_edit)
            .on_click(cx.listener(move |this, _, _, cx| match wanted {
                Wanted::Music => this.remove_music(cx),
                Wanted::Wallpaper | Wanted::Watermark => this.remove_watermark(cx),
            }));
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(shown)
            .child(change)
            .child(remove)
            .into_any_element()
    }

    pub(super) fn refusal(&self, wanted: Wanted, t: &Tokens) -> Option<AnyElement> {
        Some(refused(self.refused(wanted)?.clone(), t))
    }
}
