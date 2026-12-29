mod edits;
mod lane;
pub(crate) mod menu;
pub(crate) mod place;

use super::sounds::whole_frames;
use super::{At, Parts, PieceKind};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::layout::a_frame;
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Edge, Grip, Held};
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::{Kind, Row};
use es_model::studio::{EditDocument, FrameRate, ImageId, ImagePiece, MIN_CLIP, Speed, Ticks};
use es_studio::image_frames;
use es_studio::ops::{ImageDuplicate, ImageMove, ImageRemove, ImageTrim, Op};
use es_ui::components::MenuEntry;
use gpui::{App, Context, Pixels, Point, point};
use std::cmp::Reverse;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub piece: ImagePiece,
    pub level: usize,
    pub frames: Range<i64>,
    pub has_one_over_it: bool,
}

impl Image {
    pub fn item(&self) -> Item {
        Item::Image(self.piece.id)
    }

    pub fn row(&self) -> Kind {
        Kind::Images(self.level)
    }

    pub fn name(&self) -> String {
        let stem = self.piece.path.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    }

    fn is_seen_in(&self, frames: &Range<i64>) -> bool {
        self.frames.start < frames.end && frames.start < self.frames.end
    }

    pub fn has_one_under_it(&self) -> bool {
        self.level > 0
    }

    fn moved(&self, fps: FrameRate, to: &Range<i64>) -> Image {
        let mut image = self.clone();
        image.piece.length = fps.frame_start(to.end) - fps.frame_start(to.start);
        image.frames = to.clone();
        image
    }
}

pub fn images(doc: &EditDocument) -> Vec<Image> {
    let mut images: Vec<Image> = Vec::new();
    for piece in &doc.images {
        let (frames, mut level) = (image_frames(doc.fps, piece), 0);
        for under in images.iter_mut().filter(|i| i.is_seen_in(&frames)) {
            under.has_one_over_it = true;
            level = level.max(under.level + 1);
        }
        images.push(Image {
            piece: piece.clone(),
            level,
            frames,
            has_one_over_it: false,
        });
    }
    images.sort_by_key(|i| (Reverse(i.level), i.frames.start));
    images
}

pub(crate) fn image_of(item: Item) -> Option<ImageId> {
    match item {
        Item::Image(id) => Some(id),
        _ => None,
    }
}

fn frames(fps: FrameRate, length: Ticks) -> i64 {
    whole_frames(length, a_frame(fps, Speed::NORMAL))
}

pub struct Images;

impl Parts for Images {
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece> {
        let images = timeline.images.iter();
        let pieces = images.map(|image| Piece {
            item: image.item(),
            places: vec![image.frames.clone()],
        });
        pieces.collect()
    }

    fn lane(&self, lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane {
        lane::lane(lanes, view, row, cx)
    }

    fn choices(&self, timeline: &Timeline, _: &Asked, cx: &mut Context<Timeline>) -> Choices {
        menu::choices(timeline, cx)
    }

    fn adds(
        &self,
        timeline: &Timeline,
        here: Option<i64>,
        cx: &mut Context<Timeline>,
    ) -> Vec<MenuEntry> {
        vec![timeline.add_images_row(here, cx)]
    }

    fn copy(&self, _: &Timeline, (item, _): At, _: &App) -> Option<(String, Vec<Op>)> {
        let id = image_of(item)?.into();
        let copy = ImageDuplicate { id, r#as: None };
        Some((fl!("studio-step-image-duplicate"), vec![copy.into()]))
    }

    fn newest(&self, document: &EditDocument) -> Option<Item> {
        document.images.iter().map(|i| Item::Image(i.id)).max()
    }

    fn removal(&self, item: Item) -> Option<Op> {
        let id = image_of(item)?.into();
        Some(ImageRemove { id }.into())
    }

    fn removal_label(&self, images: usize) -> String {
        fl!("studio-step-image-remove", images = images)
    }

    fn split(
        &self,
        timeline: &mut Timeline,
        items: &[Item],
        frame: i64,
        cx: &mut Context<Timeline>,
    ) {
        timeline.split_images(items, frame, cx);
    }

    fn can_be_replaced(&self) -> bool {
        true
    }

    fn brings_the_playhead(&self) -> bool {
        true
    }

    /// Not where it starts: nothing is seen of it before it has faded in.
    fn best_seen(&self, timeline: &Timeline, (item, _): At) -> Option<i64> {
        let image = timeline.image(item)?;
        let faded_in = image.frames.start + frames(timeline.map.fps(), image.piece.fade_in);
        Some(faded_in.min(image.frames.end - 1))
    }

    fn hold(
        &self,
        timeline: &mut Timeline,
        (item, _): At,
        grip: Grip,
        _: &mut Context<Timeline>,
    ) -> Option<Held> {
        let (from, end) = (timeline.image(item)?.frames.clone(), timeline.map.frames());
        let room = match grip {
            Grip::Body => 0..end + from.end - from.start,
            Grip::Edge(_) => 0..end,
        };
        let least = frames(timeline.map.fps(), MIN_CLIP);
        Some(Held::new(from, grip, room, least))
    }

    fn moved(
        &self,
        timeline: &Timeline,
        (item, _): (Item, Item),
        held: &Held,
        to: &Range<i64>,
    ) -> Option<(String, Vec<Op>)> {
        let image = timeline.image(item).filter(|_| *to != held.from)?;
        let (id, fps) = (image.piece.id.into(), timeline.map.fps());
        let at = |frame| fps.frame_start(frame);
        let (first, last) = (image.piece.at, image.piece.at + image.piece.length);
        let Grip::Edge(edge) = held.grip else {
            let at = at(to.start);
            let moved = ImageMove { id, at };
            return Some((fl!("studio-step-image-move"), vec![moved.into()]));
        };
        // The other edge can lie between two frames, and then the frames do not tell the length.
        let (start, end) = match edge {
            Edge::Start => (Some(at(to.start).min(last - MIN_CLIP)), None),
            Edge::End => (None, Some(at(to.end).max(first + MIN_CLIP))),
        };
        let trimmed = ImageTrim { id, start, end };
        Some((fl!("studio-step-image-trim"), vec![trimmed.into()]))
    }
}

impl Timeline {
    pub fn images(&self) -> &[Image] {
        &self.images
    }

    pub fn image(&self, item: Item) -> Option<&Image> {
        self.images.iter().find(|image| image.item() == item)
    }

    fn images_in(&self, row: Kind) -> Vec<Image> {
        let images = self.images.iter().filter(|i| i.row() == row);
        let mut images: Vec<Image> = images.cloned().collect();
        if let Some(dragging) = self.dragging()
            && let Some(at) = images.iter().position(|i| i.item() == dragging.item)
        {
            // Last, so that it lies over the others.
            let image = images.remove(at);
            images.push(image.moved(self.map.fps(), &dragging.frames));
        }
        images
    }

    pub fn image_place(&self, item: Item, frame: i64, cx: &App) -> Option<Point<Pixels>> {
        let row = self.image(item)?.row();
        Some(point(self.place(frame).x, self.middle_of(row, cx)?))
    }

    pub(crate) fn selected_images(&self, cx: &App) -> Vec<Item> {
        self.selected(PieceKind::Images, cx)
    }
}
