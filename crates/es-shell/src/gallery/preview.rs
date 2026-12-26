use super::model::MediaKind;
use super::thumbs::{self, Thumb};
use super::view::Gallery;
use crate::strings::fl;
use es_ui::{
    a11y::{Accessible, Role},
    components::IconButton,
    icons::IconName,
    tokens::Tokens,
};
use gpui::{
    AnyElement, AppContext, Context, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    RenderImage, StatefulInteractiveElement, Styled, StyledImage, div, img, prelude::FluentBuilder,
    px,
};
use gpui_component::Icon;
use std::sync::Arc;
use uuid::Uuid;

/// One item shown large over the others.
pub(super) struct Preview {
    id: Uuid,
    picture: Thumb,
}

/// A large picture is not kept once it is out of sight.
fn release(preview: Option<Preview>, cx: &mut Context<Gallery>) {
    if let Some(Preview {
        picture: Thumb::Ready(image),
        ..
    }) = preview
    {
        cx.defer(move |cx| cx.drop_image(image, None));
    }
}

impl Gallery {
    pub fn previewed(&self) -> Option<Uuid> {
        self.preview.as_ref().map(|p| p.id)
    }

    /// The large picture has loaded.
    pub fn preview_ready(&self) -> bool {
        matches!(&self.preview, Some(p) if matches!(p.picture, Thumb::Ready(_)))
    }

    pub fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        if self.preview.is_some() {
            return self.close_preview(cx);
        }
        if let Some(id) = self.selection.cursor() {
            self.selection.only(id);
            self.show_preview(id, cx);
        }
    }

    pub fn close_preview(&mut self, cx: &mut Context<Self>) {
        release(self.preview.take(), cx);
        cx.notify();
    }

    pub(super) fn show_preview(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if self.previewed() == Some(id) {
            return;
        }
        let Some((file, kind)) = self.item(id).map(|i| (i.file.clone(), i.kind)) else {
            return;
        };
        let loading = Preview {
            id,
            picture: Thumb::Loading,
        };
        release(self.preview.replace(loading), cx);
        cx.notify();
        let files = self.files.clone();
        let load = cx.background_spawn(async move { thumbs::full(files.as_ref(), kind, &file) });
        cx.spawn(async move |this, cx| {
            let image: Option<Arc<RenderImage>> = load.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(preview) = this.preview.as_mut().filter(|p| p.id == id) {
                    preview.picture = image.map_or(Thumb::Unavailable, Thumb::Ready);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// When the item shown has gone, the one now in its place takes over.
    pub(super) fn follow_preview(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.previewed() else { return };
        if self.shown.iter().any(|i| i.id == id) {
            return;
        }
        match self.selection.cursor() {
            Some(next) => {
                self.selection.only(next);
                self.show_preview(next, cx);
            }
            None => self.close_preview(cx),
        }
    }

    pub(super) fn preview_layer(&self, t: &Tokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let preview = self.preview.as_ref()?;
        let item = self.item(preview.id)?;
        let small = self.thumbs.get(&item.file);
        let shown = match &preview.picture {
            Thumb::Loading => small,
            other => Some(other),
        };
        let picture = match shown {
            Some(Thumb::Ready(image)) => img(image.clone())
                .size_full()
                .object_fit(ObjectFit::ScaleDown)
                .into_any_element(),
            _ => Icon::new(match item.kind {
                MediaKind::Screenshot => IconName::Image,
                MediaKind::Video => IconName::Video,
            })
            .size(px(72.))
            .text_color(t.text_tertiary)
            .into_any_element(),
        };
        let label = fl!("gallery-preview-a11y", title = item.name.clone());
        let details: Vec<String> = [
            item.dimensions(),
            (item.bytes > 0).then(|| super::model::bytes_text(item.bytes)),
        ]
        .into_iter()
        .flatten()
        .collect();
        Some(
            div()
                .id("gallery-preview")
                .accessible(Role::Dialog, label)
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .flex_col()
                .bg(t.window)
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                    if event.click_count() < 2 {
                        this.close_preview(cx);
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .p(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(picture),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .gap(px(10.))
                        .px(px(48.))
                        .pb(px(14.))
                        .text_size(px(12.))
                        .child(div().min_w_0().truncate().child(item.file_name()))
                        .when(!details.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_color(t.text_secondary)
                                    .child(details.join(" · ")),
                            )
                        }),
                )
                .child(
                    div().absolute().top(px(10.)).right(px(10.)).child(
                        IconButton::new("close-preview", IconName::X, fl!("gallery-preview-close"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_preview(cx);
                            })),
                    ),
                )
                .into_any_element(),
        )
    }
}
