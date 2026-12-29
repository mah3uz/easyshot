use super::edit::{Edit, Result, fail};
use super::piece::{
    Piece, cut_of, fit_fades, halves, move_to, put, reach, set_fades, tell_place, trimmed,
};
use super::wire::{As, Given, Ref, Secs, Wire};
use crate::frame_plan::{frame_ratio, image_frames};
use es_model::studio::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// "x" and "y" are the centre. With "width" they are parts of the finished frame.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "ImagePlace")]
pub enum Place {
    Free {
        x: f64,
        y: f64,
        width: f64,
    },
    Fit,
    /// Over the whole frame, with what does not fit cut away.
    Fill,
}

impl Wire<ImagePlace> for Place {
    fn wire(value: &ImagePlace) -> Self {
        match *value {
            ImagePlace::Free { x, y, width } => Place::Free { x, y, width },
            ImagePlace::Fit => Place::Fit,
            ImagePlace::Fill => Place::Fill,
        }
    }
    fn value(self) -> ImagePlace {
        match self {
            Place::Free { x, y, width } => ImagePlace::Free { x, y, width },
            Place::Fit => ImagePlace::Fit,
            Place::Fill => ImagePlace::Fill,
        }
    }
}

/// `forward` and `back` pass the nearest image that is seen at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    Forward,
    Back,
    ToFront,
    ToBack,
}

adds! {
    /// `at` is a time in the video; the width and the height are those of the file, as shown.
    /// `easyshot agent` reads them from the file when both are left out.
    ImageAdd {
        path: PathBuf = "As::<PathBuf>",
        at: Ticks = "As::<Secs>",
        ? width: u32 = "Given::<u32>",
        ? height: u32 = "Given::<u32>",
        ? length: Ticks = "Given::<Secs>",
        ? place: ImagePlace = "Given::<Place>",
        ? r#as: String = "Given::<String>",
    }

    /// Another file with the same place, times and look; its size is given as in `image_add`.
    ImageReplace {
        id: Ref<ImageId> = "As::<Ref<ImageId>>",
        path: PathBuf = "As::<PathBuf>",
        ? width: u32 = "Given::<u32>",
        ? height: u32 = "Given::<u32>",
    }

    /// `at` is a time in the video.
    ImageMove {
        id: Ref<ImageId> = "As::<Ref<ImageId>>",
        at: Ticks = "As::<Secs>",
    }

    /// Times in the video.
    ImageTrim {
        id: Ref<ImageId> = "As::<Ref<ImageId>>",
        ? start: Ticks = "Given::<Secs>",
        ? end: Ticks = "Given::<Secs>",
    }

    /// Divides an image at a time of the video; the later half is the new one.
    ImageSplit {
        id: Ref<ImageId> = "As::<Ref<ImageId>>",
        output_at: Ticks = "As::<Secs>",
        ? r#as: String = "Given::<String>",
    }

    /// The same image once more, right after the first.
    ImageDuplicate {
        id: Ref<ImageId> = "As::<Ref<ImageId>>",
        ? r#as: String = "Given::<String>",
    }

    /// Which image lies over which; a new one lies over all others.
    ImageOrder {
        id: Ref<ImageId> = "As::<Ref<ImageId>>",
        to: Order = "As::<Order>",
    }

    ImageRemove {
        id: Ref<ImageId> = "As::<Ref<ImageId>>",
    }
}

item_changes! {
    ImageSet for ImageId, ImagePiece {
        + fade_in: Ticks = "Given::<Secs>",
        + fade_out: Ticks = "Given::<Secs>",
        place: ImagePlace = "Given::<Place>",
        opacity: f64 = "Given::<f64>",
        corners: f64 = "Given::<f64>",
    }
}

impl Piece for ImagePiece {
    fn at(&self) -> Ticks {
        self.at
    }
    fn at_mut(&mut self) -> &mut Ticks {
        &mut self.at
    }
    fn fades_mut(&mut self) -> (&mut Ticks, &mut Ticks) {
        (&mut self.fade_in, &mut self.fade_out)
    }
    fn length_in(&self, _: &EditDocument) -> Ticks {
        self.length
    }
    fn room_for_fades(&self) -> Ticks {
        self.length
    }
}

fn size(width: Option<u32>, height: Option<u32>) -> Result<(u32, u32)> {
    match (width, height) {
        (Some(width), Some(height)) => Ok((width, height)),
        (None, _) => fail("width", "is missing; give the size of the file"),
        (_, None) => fail("height", "is missing; give the size of the file"),
    }
}

impl ImageAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let size = size(self.width, self.height)?;
        let ratio = frame_ratio(&edit.doc);
        let mut piece = ImagePiece::new(edit.mint()?, self.path.clone(), size, self.at, ratio);
        if let Some(length) = self.length {
            piece.length = reach("length", length, MIN_CLIP, Ticks::MAX)?;
        }
        piece.place = self.place.unwrap_or(piece.place);
        fit_fades(&mut piece);
        tell_place(edit, &piece);
        edit.add(&self.r#as, piece)
    }
}

impl ImageReplace {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let size = size(self.width, self.height)?;
        let image = edit.change::<ImagePiece>(&self.id)?;
        image.path.clone_from(&self.path);
        (image.width, image.height) = size;
        Ok(())
    }
}

impl ImageMove {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        move_to::<ImagePiece>(edit, &self.id, self.at)
    }
}

impl ImageTrim {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<ImagePiece>("id", &self.id)?;
        let given = (self.start, self.end);
        if given == (None, None) {
            return fail("", "give start, end or both");
        }
        let mut piece = edit.doc.images[index].clone();
        let (start, end) = trimmed(piece.at, piece.length, given)?;
        (piece.at, piece.length) = (start, end - start);
        fit_fades(&mut piece);
        put(edit, index, piece);
        Ok(())
    }
}

impl ImageSplit {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<ImagePiece>("id", &self.id)?;
        let mut first = edit.doc.images[index].clone();
        let end = first.at + first.length;
        let room = (first.at + MIN_CLIP, end - MIN_CLIP);
        let cut = cut_of(&first, first.length, room, self.output_at)?;
        let second = ImagePiece {
            id: edit.mint()?,
            at: cut,
            length: end - cut,
            ..first.clone()
        };
        first.length = cut - first.at;
        let second = halves(edit, index, first, second);
        edit.insert(&self.r#as, index + 1, second)
    }
}

impl ImageSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<ImagePiece>("id", &self.id)?;
        let mut piece = edit.doc.images[index].clone();
        self.change(&mut piece);
        set_fades(&mut piece, (self.fade_in, self.fade_out))?;
        put(edit, index, piece);
        Ok(())
    }
}

impl ImageDuplicate {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<ImagePiece>("id", &self.id)?;
        let piece = edit.doc.images[index].clone();
        let copy = ImagePiece {
            id: edit.mint()?,
            at: piece.at + piece.length,
            ..piece
        };
        tell_place(edit, &copy);
        edit.insert(&self.r#as, index + 1, copy)
    }
}

impl ImageOrder {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<ImagePiece>("id", &self.id)?;
        let fps = edit.doc.fps;
        let images = &mut edit.doc.images;
        let image = images[index].clone();
        let seen = image_frames(fps, &image);
        let is_seen_with = |other: &ImagePiece| {
            let other = image_frames(fps, other);
            other.start < seen.end && seen.start < other.end
        };
        let to = match self.to {
            Order::Forward => {
                let above = images[index + 1..].iter().position(is_seen_with);
                above.map_or(index, |n| index + 1 + n)
            }
            Order::Back => {
                let below = images[..index].iter().rposition(is_seen_with);
                below.unwrap_or(index)
            }
            Order::ToFront => images.len() - 1,
            Order::ToBack => 0,
        };
        if to != index {
            edit.moved = Some(image.id.to_string());
            images.remove(index);
            images.insert(to, image);
        }
        Ok(())
    }
}

impl ImageRemove {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.remove::<ImagePiece>(&self.id)
    }
}
