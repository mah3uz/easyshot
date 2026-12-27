use super::view::Gallery;
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use es_ui::icons::IconName;
use gpui::{
    AppContext, Context, Div, Hsla, InteractiveElement, ParentElement, SharedString, Stateful,
    Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use std::collections::HashSet;
use uuid::Uuid;

impl Gallery {
    pub(super) fn look_for_edits(&mut self, cx: &mut Context<Self>) {
        let projects: Vec<_> = self
            .items
            .iter()
            .filter_map(|i| i.project.clone())
            .collect();
        let looking = cx.background_spawn(async move {
            let edited = projects
                .into_iter()
                .filter(|dir| es_store::edit::has_edits(dir));
            edited.collect::<HashSet<_>>()
        });
        self.looking_for_edits = Some(cx.spawn(async move |this, cx| {
            let edited = looking.await;
            let _ = this.update(cx, |this, cx| {
                if this.edited != edited {
                    this.edited = edited;
                    cx.notify();
                }
            });
        }));
    }

    pub fn is_edited(&self, id: Uuid) -> bool {
        let project = self.item(id).and_then(|i| i.project.as_ref());
        project.is_some_and(|dir| self.edited.contains(dir))
    }
}

pub(super) fn mark(id: Uuid, ink: Hsla, with_text: bool) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("edited-{id}")))
        .accessible(Role::Image, fl!("gallery-mark-edited-a11y"))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(3.))
        .text_color(ink)
        .child(Icon::new(IconName::Pencil).size(px(11.)).flex_none())
        .when(with_text, |d| d.child(fl!("gallery-mark-edited")))
}
