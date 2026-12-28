mod arrange;
mod lane;
mod look;
mod trim;

pub use arrange::{Moving, landing};
pub use look::{marks, speed_label};
pub use trim::Trimming;

use super::{At, Parts, Pointer};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::piece::Piece;
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::Row;
use arrange::clip_of;
use es_studio::ops::{DeleteClip, Op};
use gpui::{Context, Window};

pub struct Clips;

impl Parts for Clips {
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece> {
        let clips = timeline.map.clips().iter();
        let pieces = clips.map(|clip| Piece {
            item: Item::Clip(clip.id),
            places: vec![clip.output()],
        });
        pieces.collect()
    }

    fn lane(&self, lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane {
        lane::lane(lanes, view, row, cx)
    }

    fn open_menu(
        &self,
        timeline: &mut Timeline,
        (item, _): At,
        pointer: Pointer,
        window: &mut Window,
        cx: &mut Context<Timeline>,
    ) {
        if let Some(id) = clip_of(item) {
            timeline.open_menu(id, Some(pointer), window, cx);
        }
    }

    fn removal(&self, item: Item) -> Option<Op> {
        let id = clip_of(item)?.into();
        Some(DeleteClip { id }.into())
    }

    fn removal_label(&self, clips: usize) -> String {
        fl!("studio-step-delete", clips = clips)
    }
}
