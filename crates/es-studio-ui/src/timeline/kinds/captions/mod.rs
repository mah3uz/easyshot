mod lane;
mod menu;
mod typing;
mod work;

pub(in crate::timeline) use menu::add_row;
pub(in crate::timeline) use work::Track;

use super::{At, Parts, PieceKind};
use crate::inspector::{Subtitles, Text, WordRun, cuts};
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Grip, Held};
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::{Kind, Row};
use crate::{EditError, Item};
use es_model::studio::EditDocument;
use es_studio::ops::{Batch, Editor, Op};
use es_ui::components::MenuEntry;
use gpui::{App, Context, EventEmitter, SharedString, Window};
use std::collections::HashSet;
use std::ops::Range;

pub(crate) enum CaptionsWanted {
    Typing(WordRun),
    Subtitles(Subtitles),
}

impl EventEmitter<CaptionsWanted> for Timeline {}

#[derive(Debug, Clone, PartialEq)]
pub struct Captioned {
    pub item: Item,
    pub frames: Range<i64>,
    pub said: SharedString,
    run: WordRun,
}

pub struct Captions;

impl Parts for Captions {
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece> {
        let captions = timeline.captions().iter();
        let pieces = captions.map(|caption| Piece {
            item: caption.item,
            places: vec![caption.frames.clone()],
        });
        pieces.collect()
    }

    fn lane(&self, lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane {
        lane::lane(lanes, view, row, cx)
    }

    fn choices(&self, timeline: &Timeline, asked: &Asked, cx: &mut Context<Timeline>) -> Choices {
        menu::choices(timeline, asked, cx)
    }

    fn adds(&self, _: &Timeline, _: Option<i64>, _: &mut Context<Timeline>) -> Vec<MenuEntry> {
        Vec::new()
    }

    fn track_mute(&self, t: &Timeline, _: Kind, cx: &mut Context<Timeline>) -> Option<MenuEntry> {
        Some(menu::hide(t, cx))
    }

    fn track_own(&self, _: &Timeline, cx: &mut Context<Timeline>) -> Option<MenuEntry> {
        Some(menu::save(cx))
    }

    fn can_be_copied(&self) -> bool {
        false
    }

    fn copy(&self, _: &Timeline, _: At, _: &App) -> Option<(String, Vec<Op>)> {
        None
    }

    fn newest(&self, _: &EditDocument) -> Option<Item> {
        None
    }

    fn removal(&self, _: Item) -> Option<Op> {
        None
    }

    fn removal_label(&self, _: usize) -> String {
        fl!("studio-menu-caption-cut")
    }

    fn can_be_split(&self) -> bool {
        false
    }

    fn brings_the_playhead(&self) -> bool {
        true
    }

    fn open(
        &self,
        timeline: &mut Timeline,
        (item, _): At,
        window: &mut Window,
        cx: &mut Context<Timeline>,
    ) {
        timeline.edit_caption(item, window, cx);
    }

    fn hold(
        &self,
        timeline: &mut Timeline,
        _: At,
        _: Grip,
        cx: &mut Context<Timeline>,
    ) -> Option<Held> {
        timeline.refuse(fl!("studio-caption-stays").into(), cx);
        None
    }
}

impl Timeline {
    pub(crate) fn caption(&self, item: Item) -> Option<&Captioned> {
        self.captions().iter().find(|c| c.item == item)
    }

    pub(crate) fn words_selected(&self, cx: &App) -> Option<WordRun> {
        match self.selected(PieceKind::Captions, cx)[..] {
            [item] => self.caption(item).map(|caption| caption.run),
            _ => None,
        }
    }

    /// `ops` and then what takes these captions out of the video that they leave.
    pub(in crate::timeline) fn and_captions_cut(
        &self,
        mut ops: Vec<Op>,
        captions: &[Item],
        cx: &App,
    ) -> Result<Vec<Op>, EditError> {
        let session = self.session.read(cx);
        let (Some(document), Some(transcript)) = (session.document(), session.transcript()) else {
            return Ok(ops);
        };
        if captions.is_empty() {
            return Ok(ops);
        }
        let text = Text::new(document, transcript);
        let runs = captions.iter().filter_map(|item| self.caption(*item));
        let words = runs.filter_map(|caption| text.words_of(&caption.run));
        let places: HashSet<_> = words.flat_map(|words| text.places(words)).collect();
        let cutting = |doc: &EditDocument, text: &Text| {
            Batch::cutting(doc, &cuts(doc, transcript, text, &places)).ops
        };
        if ops.is_empty() {
            return Ok(cutting(document, &text));
        }
        let Ok(mut rest) = Editor::new((**document).clone()) else {
            return Ok(ops);
        };
        rest.apply(&Batch::new(ops.clone()))?;
        let left = rest.document();
        ops.extend(cutting(left, &Text::new(left, transcript)));
        Ok(ops)
    }
}
