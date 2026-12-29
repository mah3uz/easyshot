use super::{buttons, header, named};
use crate::Item;
use crate::inspector::Inspector;
use crate::strings::fl;
use crate::timeline::kinds::images::Images;
use crate::timeline::kinds::{Parts, PieceKind};
use es_model::studio::EditDocument;
use es_ui::tokens::Tokens;
use gpui::{AnyElement, Context};

impl Inspector {
    pub(in crate::inspector) fn picked_image_rows(
        &self,
        doc: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let images = &self.picked.images;
        let alone = match images[..] {
            [item] => Some(item),
            _ => None,
        };
        let mut all = doc.images.iter();
        let file = alone.and_then(|item| all.find(|i| Item::Image(i.id) == item));
        let file = file.map(|image| named(&image.path));
        let count = images.len();
        let replace = alone.map(|item| self.replace_button(item, cx));
        let remove = self
            .remove_button(Images.removal_label(count), cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.timeline
                    .update(cx, |t, cx| t.delete_selected_of(PieceKind::Images, cx));
            }));
        vec![
            header(fl!("studio-image-selected", images = count), file, t),
            buttons(replace, remove),
        ]
    }
}
