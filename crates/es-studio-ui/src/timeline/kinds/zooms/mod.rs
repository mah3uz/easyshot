mod lane;
mod menu;

use super::spanned::Spanned;
use super::{At, Parts, PieceKind, stretch};
use crate::Item;
use crate::strings::fl;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Grip, Held};
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::{RULER, Row};
use crate::timeline::{Timeline, Tool};
use es_model::studio::{EditDocument, FrameRate, SourceSpan, Ticks, ZoomCue, ZoomId};
use es_studio::TimeMap;
use es_studio::ops::{Op, ZoomAdd, ZoomMove, ZoomRemove, ZoomSet};
use es_ui::components::MenuEntry;
use gpui::{App, ClickEvent, Context, Pixels, Point, Window, point, px};
use std::ops::Range;

const LENGTH: Ticks = Ticks(2 * Ticks::PER_SECOND);
/// A shorter one ends before the picture has moved in.
const LEAST: Ticks = Ticks::from_millis(500);

pub type Zoomed = Spanned<ZoomCue>;

pub fn zooms(doc: &EditDocument, map: &TimeMap) -> Vec<Zoomed> {
    let cues = doc.zoom.cues.iter();
    let zooms =
        cues.filter_map(|cue| Spanned::new((Item::Zoom(cue.id), cue.clone()), cue.span, doc, map));
    let mut zooms: Vec<Zoomed> = zooms.collect();
    zooms.sort_by_key(Spanned::first_frame);
    zooms
}

fn frames(fps: FrameRate, length: Ticks) -> i64 {
    fps.nearest_frame(length).max(1)
}

fn zoom_of(item: Item) -> Option<ZoomId> {
    match item {
        Item::Zoom(id) => Some(id),
        _ => None,
    }
}

pub struct Zooms;

impl Parts for Zooms {
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece> {
        timeline.zooms.iter().map(Spanned::piece).collect()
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
        vec![menu::add(timeline, here, cx)]
    }

    fn copy(&self, timeline: &Timeline, at: At, _: &App) -> Option<(String, Vec<Op>)> {
        menu::copy(timeline, at)
    }

    fn newest(&self, document: &EditDocument) -> Option<Item> {
        document.zoom.cues.last().map(|z| Item::Zoom(z.id))
    }

    fn can_be_split(&self) -> bool {
        false
    }

    fn removal(&self, item: Item) -> Option<Op> {
        let id = zoom_of(item)?.into();
        Some(ZoomRemove { id }.into())
    }

    fn removal_label(&self, zooms: usize) -> String {
        fl!("studio-step-zoom-remove", zooms = zooms)
    }

    fn brings_the_playhead(&self) -> bool {
        true
    }

    fn hold(
        &self,
        timeline: &mut Timeline,
        (item, place): At,
        grip: Grip,
        _: &mut Context<Timeline>,
    ) -> Option<Held> {
        let (map, id) = (&timeline.map, zoom_of(item)?);
        let zoom = timeline.zoomed(id)?;
        let others = timeline.other_zooms(Some(id));
        zoom.held(map, (place, grip), &others, frames(map.fps(), LEAST))
    }

    fn moved(
        &self,
        timeline: &Timeline,
        (item, _): (Item, Item),
        held: &Held,
        to: &Range<i64>,
    ) -> Option<(String, Vec<Op>)> {
        let id = zoom_of(item)?;
        let (zoom, others) = (timeline.zoomed(id)?, timeline.other_zooms(Some(id)));
        let span = zoom.moved(&timeline.map, held, to, &others);
        let span = span.filter(|span| *span != zoom.span)?;
        let label = match held.grip {
            Grip::Body => fl!("studio-step-zoom-move"),
            Grip::Edge(_) => fl!("studio-step-zoom-length"),
        };
        let op = ZoomMove {
            id: id.into(),
            range: span.into(),
        };
        Some((label, vec![op.into()]))
    }
}

impl Timeline {
    pub fn zooms(&self) -> &[Zoomed] {
        &self.zooms
    }

    pub(crate) fn zooms_now(&self) -> Vec<Zoomed> {
        let mut zooms = self.zooms.clone();
        if let Some(dragging) = self.dragging()
            && let Some(zoom) = zooms.iter_mut().find(|z| z.item == dragging.item)
        {
            zoom.follow(dragging, &self.map, &self.other_zooms(Some(zoom.what.id)));
        }
        zooms
    }

    pub fn zoom_place(&self, frame: i64) -> Point<Pixels> {
        self.place(frame) + point(px(0.), px(RULER as f32 + 8.))
    }

    fn zoomed(&self, id: ZoomId) -> Option<&Zoomed> {
        self.zooms.iter().find(|z| z.what.id == id)
    }

    fn other_zooms(&self, id: Option<ZoomId>) -> Vec<SourceSpan> {
        let others = self.zooms.iter().filter(|z| Some(z.what.id) != id);
        others.map(|z| z.span).collect()
    }

    pub(crate) fn selected_zooms(&self, cx: &gpui::App) -> Vec<ZoomId> {
        let zooms = self.selected(PieceKind::Zooms, cx).into_iter();
        zooms.filter_map(zoom_of).collect()
    }

    pub fn focused_zoom(&self, window: &Window) -> Option<ZoomId> {
        self.focused_piece(window).and_then(zoom_of)
    }

    pub(crate) fn lock_zooms(&mut self, is_locked: bool, cx: &mut Context<Self>) {
        let zooms = self.selected_zooms(cx);
        let differs = |id: &&ZoomId| self.zoomed(**id).is_none_or(|z| z.what.locked != is_locked);
        let ops = zooms.iter().filter(differs).map(|id| {
            Op::from(ZoomSet {
                locked: Some(is_locked),
                ..ZoomSet::new(*id)
            })
        });
        let label = if is_locked {
            fl!("studio-step-zoom-lock", zooms = zooms.len())
        } else {
            fl!("studio-step-zoom-unlock", zooms = zooms.len())
        };
        self.change_all(label, ops.collect(), cx);
    }

    pub(crate) fn add_zoom_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_zoom(self.playback.read(cx).frame(), window, cx);
    }

    pub(crate) fn add_zoom(&mut self, frame: i64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_clips() || !self.can_edit(cx) {
            return;
        }
        let range = match self.room_for_a_zoom(frame, frames(self.map.fps(), LENGTH)) {
            Ok(range) => range,
            Err(why) => return self.refuse(why.into(), cx),
        };
        let op = ZoomAdd {
            range: range.into(),
            scale: None,
            focus: None,
            ease: None,
            r#as: None,
        };
        let label = fl!("studio-menu-add-zoom");
        self.add_piece(PieceKind::Zooms, label, op.into(), window, cx);
    }

    pub(crate) fn add_zoom_at(
        &mut self,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(at) = event.mouse_position()
            && self.tool(cx) == Tool::Select
        {
            let frame = self.split_place(at.x, event.modifiers());
            self.add_zoom(frame, window, cx);
        }
    }

    fn room_for_a_zoom(&self, frame: i64, length: i64) -> Result<SourceSpan, String> {
        let nothing = || fl!("studio-zoom-outside");
        let (_, moment) = self.map.source_at(frame).ok_or_else(nothing)?;
        if self.pieces(PieceKind::Zooms).iter().any(|z| z.is_at(frame)) {
            return Err(fl!("studio-zoom-already"));
        }
        let fps = self.map.fps();
        let others = self.other_zooms(None);
        let room = stretch::room(&self.map, frame, moment.at, &others);
        let end = room.end.min(frame + length);
        if end - frame < frames(fps, LEAST) {
            let seconds = LEAST.to_seconds();
            return Err(if room.end < stretch::run(&self.map, frame).end {
                fl!("studio-zoom-near-zoom", seconds = seconds)
            } else {
                fl!("studio-zoom-near-end", seconds = seconds)
            });
        }
        let span = stretch::span_of(&self.map, &(frame..end)).ok_or_else(nothing)?;
        stretch::apart(span, moment.at, &others, Ticks::MAX)
            .ok_or_else(|| fl!("studio-zoom-already"))
    }
}
