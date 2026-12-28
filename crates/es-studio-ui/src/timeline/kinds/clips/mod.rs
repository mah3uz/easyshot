mod arrange;
mod edits;
mod lane;
mod look;
mod menu;
mod trim;

pub use arrange::{Moving, clip_of, landing};
pub(crate) use edits::{Counts, chosen, speed_ops};
pub use look::{marks, speed_label};
pub use trim::Trimming;

use super::{At, Parts};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::Row;
use es_model::studio::EditDocument;
use es_studio::ops::{DeleteClip, Op};
use es_ui::components::MenuEntry;
use gpui::{App, Context};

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

    fn choices(&self, timeline: &Timeline, asked: &Asked, cx: &mut Context<Timeline>) -> Choices {
        menu::choices(timeline, asked, cx)
    }

    fn adds(
        &self,
        timeline: &Timeline,
        here: Option<i64>,
        cx: &mut Context<Timeline>,
    ) -> Vec<MenuEntry> {
        vec![timeline.add_videos_row(here, cx)]
    }

    fn copy(&self, timeline: &Timeline, (item, _): At, cx: &App) -> Option<(String, Vec<Op>)> {
        menu::copy(timeline, item, cx)
    }

    fn newest(&self, document: &EditDocument) -> Option<Item> {
        document.clips.iter().map(|c| Item::Clip(c.id)).max()
    }

    fn removal(&self, item: Item) -> Option<Op> {
        let id = clip_of(item)?.into();
        Some(DeleteClip { id }.into())
    }

    fn removal_label(&self, clips: usize) -> String {
        fl!("studio-step-delete", clips = clips)
    }
}
