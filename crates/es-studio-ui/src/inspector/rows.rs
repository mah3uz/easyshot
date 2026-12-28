use super::{Inspector, Knob, Wanted};
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::rows;
pub(super) use es_ui::components::rows::{
    DIMMED, GAP, beside, choice_row, column, group, heading, label, note, reason, title,
};
use es_ui::components::{ButtonKind, EditorButton, IconButton, Tip};
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, div, px,
};
use gpui_component::Icon;
use std::path::Path;

pub(super) fn refused(why: SharedString, t: &Tokens) -> AnyElement {
    note(why.clone(), t)
        .text_color(t.destructive)
        .id("inspector-refusal")
        .accessible(Role::Alert, why)
        .into_any_element()
}

pub(super) fn file_name(
    id: impl Into<ElementId>,
    icon: IconName,
    file: &Path,
    t: &Tokens,
) -> AnyElement {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    div()
        .id(id.into())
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
        .child(div().min_w_0().truncate().child(name.into_owned()))
        .into_any_element()
}

impl Inspector {
    pub(super) fn slider_row(&self, knob: Knob) -> AnyElement {
        self.slider(knob).clone().into_any_element()
    }

    pub(super) fn switch_row(
        &self,
        id: impl Into<ElementId>,
        named: (String, bool),
        can_change: bool,
        t: &Tokens,
        cx: &Context<Self>,
        turn: impl Fn(&mut Self, bool, &mut Context<Self>) + 'static,
    ) -> Div {
        let turn = cx.listener(move |this, on: &bool, _, cx| turn(this, *on, cx));
        rows::switch_row(id, named, can_change, t, turn)
    }

    pub(super) fn add_row(&self, wanted: Wanted, cx: &mut Context<Self>) -> AnyElement {
        let add = EditorButton::new(("file-add", wanted as usize))
            .kind(ButtonKind::Bordered)
            .icon(IconName::Plus)
            .label(fl!("studio-watermark-add"))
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
        let removal = fl!("studio-step-no-watermark");
        let shown = file_name(("file", wanted as usize), IconName::Image, file, t);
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
            .on_click(cx.listener(|this, _, _, cx| this.remove_watermark(cx)));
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
