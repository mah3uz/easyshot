mod bars;
pub mod captions;
pub mod clips;
pub mod drawings;
pub mod images;
pub mod levelled;
pub mod masks;
mod order;
pub mod sounds;
mod spanned;
mod stretch;
pub mod titles;
pub mod zooms;

use super::Timeline;
use super::lanes::{Lanes, View};
use super::menu::{Asked, Choices};
use super::piece::Piece;
use super::piece::bar::{Grip, Held};
use super::piece::look::Lane;
use super::rows::{self, Kind, Row};
use crate::Item;
use es_model::studio::{Annotation, EditDocument, Mask, TitleCard};
use es_studio::ops::Op;
use es_ui::components::MenuEntry;
use gpui::{App, Context, Modifiers, Pixels, Point, Window};
use std::collections::BTreeSet;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PieceKind {
    Clips,
    Captions,
    Images,
    Drawings,
    Titles,
    Zooms,
    Masks,
    Sounds,
}

impl PieceKind {
    pub const ALL: [PieceKind; 8] = [
        Self::Clips,
        Self::Captions,
        Self::Images,
        Self::Drawings,
        Self::Titles,
        Self::Zooms,
        Self::Masks,
        Self::Sounds,
    ];

    pub fn of(item: Item) -> Option<PieceKind> {
        match item {
            Item::Clip(_) => Some(Self::Clips),
            Item::Caption(..) => Some(Self::Captions),
            Item::Image(_) => Some(Self::Images),
            Item::Zoom(_) => Some(Self::Zooms),
            Item::Annotation(_) => Some(Self::Drawings),
            Item::TitleCard(_) => Some(Self::Titles),
            Item::Mask(_) => Some(Self::Masks),
            Item::TiedSound(..) | Item::FreeSound(_) => Some(Self::Sounds),
            _ => None,
        }
    }

    pub fn of_row(row: &Row) -> PieceKind {
        match row.kind {
            rows::Kind::Captions => Self::Captions,
            rows::Kind::Images(_) => Self::Images,
            rows::Kind::Zooms => Self::Zooms,
            rows::Kind::Drawings(_) => Self::Drawings,
            rows::Kind::Titles(_) => Self::Titles,
            rows::Kind::Masks(_) => Self::Masks,
            rows::Kind::Clips => Self::Clips,
            rows::Kind::Sound(_) | rows::Kind::More(..) | rows::Kind::Files(_) => Self::Sounds,
        }
    }

    pub fn parts(self) -> &'static dyn Parts {
        match self {
            Self::Clips => &clips::Clips,
            Self::Captions => &captions::Captions,
            Self::Images => &images::Images,
            Self::Zooms => &zooms::Zooms,
            Self::Drawings => &levelled::Levels::<Annotation>::PARTS,
            Self::Titles => &levelled::Levels::<TitleCard>::PARTS,
            Self::Masks => &levelled::Levels::<Mask>::PARTS,
            Self::Sounds => &sounds::Sounds,
        }
    }
}

/// A piece in one of its places.
pub type At = (Item, usize);
pub type Pointer = (Point<Pixels>, Modifiers);

/// What one kind of piece brings of its own. All the rest is in `piece`.
pub trait Parts {
    /// In the order in which the keyboard goes through them.
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece>;

    fn lane(&self, lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane;

    /// Only what the kind has of its own: `Timeline::piece_choices` adds the rest.
    fn choices(&self, timeline: &Timeline, asked: &Asked, cx: &mut Context<Timeline>) -> Choices;

    fn adds(
        &self,
        timeline: &Timeline,
        here: Option<i64>,
        cx: &mut Context<Timeline>,
    ) -> Vec<MenuEntry>;

    fn track_mute(&self, _: &Timeline, _: Kind, _: &mut Context<Timeline>) -> Option<MenuEntry> {
        None
    }

    fn track_own(&self, _: &Timeline, _: &mut Context<Timeline>) -> Option<MenuEntry> {
        None
    }

    fn can_be_copied(&self) -> bool {
        true
    }

    fn copy(&self, timeline: &Timeline, at: At, cx: &App) -> Option<(String, Vec<Op>)>;

    fn newest(&self, document: &EditDocument) -> Option<Item>;

    fn removal(&self, item: Item) -> Option<Op>;

    fn removal_label(&self, pieces: usize) -> String;

    /// Whether something else that is selected takes this piece along.
    fn goes_along(&self, _: Item, _: &BTreeSet<Item>) -> bool {
        false
    }

    fn can_be_split(&self) -> bool {
        true
    }

    fn split(&self, timeline: &mut Timeline, _: &[Item], frame: i64, cx: &mut Context<Timeline>) {
        timeline.split(frame, cx);
    }

    fn can_be_replaced(&self) -> bool {
        false
    }

    /// Whether the playhead goes to a piece that is chosen or dropped.
    fn brings_the_playhead(&self) -> bool {
        false
    }

    fn open(&self, _: &mut Timeline, _: At, _: &mut Window, _: &mut Context<Timeline>) {}

    fn best_seen(&self, timeline: &Timeline, (item, place): At) -> Option<i64> {
        let piece = timeline.piece(item)?;
        piece.places.get(place).map(|place| place.start)
    }

    /// `None` when it cannot be moved now.
    fn hold(&self, _: &mut Timeline, _: At, _: Grip, _: &mut Context<Timeline>) -> Option<Held> {
        None
    }

    /// The second item is what the piece was before a run of moves, which are one step.
    fn moved(
        &self,
        _: &Timeline,
        _: (Item, Item),
        _: &Held,
        _: &Range<i64>,
    ) -> Option<(String, Vec<Op>)> {
        None
    }

    /// What to select after a move, for a kind in which a move makes another item.
    fn became(&self, _: &Timeline, _: (Item, Item), _: &gpui::App) -> Option<Item> {
        None
    }
}
