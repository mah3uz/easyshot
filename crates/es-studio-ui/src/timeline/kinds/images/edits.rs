use super::place::{aligned, place_op};
use super::{Image, Images, image_of};
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::Parts;
use crate::{EditError, Item};
use es_model::Alignment;
use es_model::studio::{EditDocument, ImageId, ImagePiece, ImagePlace, MIN_CLIP};
use es_project::ImageFound;
use es_studio::ops::{ImageOrder, ImageReplace, ImageSplit, Op, Order};
use gpui::Context;

impl Timeline {
    pub(super) fn split_images(&mut self, items: &[Item], frame: i64, cx: &mut Context<Self>) {
        let at = self.map.fps().frame_start(frame);
        let images = items.iter().filter_map(|item| self.image(*item));
        let there: Vec<&Image> = images.filter(|i| i.frames.contains(&frame)).collect();
        if there.is_empty() {
            return self.refuse(fl!("studio-image-split-outside").into(), cx);
        }
        let is_too_short = there.iter().any(|image| {
            let before = at - image.piece.at;
            before.min(image.piece.length - before) < MIN_CLIP
        });
        if is_too_short {
            let seconds = MIN_CLIP.to_seconds();
            let why = fl!("studio-image-split-too-short", seconds = seconds);
            return self.refuse(why.into(), cx);
        }
        let split = there.iter().map(|image| {
            Op::from(ImageSplit {
                id: image.piece.id.into(),
                output_at: at,
                r#as: None,
            })
        });
        let ops = split.collect();
        self.change_all(fl!("studio-step-image-split"), ops, cx);
    }

    fn place_each(
        &mut self,
        label: String,
        place: impl Fn(&ImagePiece, &EditDocument) -> ImagePlace,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self.session.read(cx).document() else {
            return;
        };
        let chosen = self.selected_images(cx).into_iter();
        let chosen = chosen.filter_map(|item| self.image(item));
        let ops = chosen.filter_map(|Image { piece, .. }| {
            let to = place(piece, doc);
            (to != piece.place).then(|| place_op(piece.id, to))
        });
        let ops = ops.collect();
        self.change_all(label, ops, cx);
    }

    pub(crate) fn align_images(&mut self, at: Alignment, cx: &mut Context<Self>) {
        let label = fl!("studio-step-image-place");
        self.place_each(label, |image, doc| aligned(image, doc, at), cx);
    }

    pub(crate) fn place_images(&mut self, place: ImagePlace, cx: &mut Context<Self>) {
        let label = match place {
            ImagePlace::Fill => fl!("studio-step-image-fill"),
            ImagePlace::Fit | ImagePlace::Free { .. } => fl!("studio-step-image-fit"),
        };
        self.place_each(label, |_, _| place, cx);
    }

    pub(crate) fn order_image(&mut self, item: Item, to: Order, cx: &mut Context<Self>) {
        let Some(id) = image_of(item) else {
            return;
        };
        let label = match to {
            Order::Forward | Order::ToFront => fl!("studio-step-image-forward"),
            Order::Back | Order::ToBack => fl!("studio-step-image-back"),
        };
        let id = id.into();
        if self.change_all(label, vec![ImageOrder { id, to }.into()], cx) {
            self.bring_later(item, cx);
        }
    }

    pub(crate) fn replace_image(
        &mut self,
        item: Item,
        found: &ImageFound,
        cx: &mut Context<Self>,
    ) -> Result<(), EditError> {
        let Some(id) = image_of(item) else {
            return Ok(());
        };
        let replace = ImageReplace {
            id: id.into(),
            path: found.path.clone(),
            width: Some(found.width),
            height: Some(found.height),
        };
        let label = fl!("studio-step-image-replace");
        self.edit(label, vec![replace.into()], cx)
    }

    pub(crate) fn remove_image_file(&mut self, lost: ImageId, cx: &mut Context<Self>) {
        let Some(path) = self.image(Item::Image(lost)).map(|i| &i.piece.path) else {
            return;
        };
        let images = self.images.iter().filter(|i| i.piece.path == *path);
        let ops: Vec<Op> = images.filter_map(|i| Images.removal(i.item())).collect();
        self.change_all(Images.removal_label(ops.len()), ops, cx);
    }
}
