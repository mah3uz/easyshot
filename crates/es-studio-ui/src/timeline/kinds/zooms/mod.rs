mod lane;
mod menu;
mod stretch;

use super::{At, Parts, PieceKind};
use crate::Item;
use crate::strings::fl;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Dragging, Edge, Grip, Held};
use crate::timeline::piece::look::Lane;
use crate::timeline::rows::{RULER, Row};
use crate::timeline::{Timeline, Tool};
use es_model::studio::{EditDocument, FrameRate, SourceSpan, Ticks, ZoomCue, ZoomId};
use es_studio::TimeMap;
use es_studio::ops::{Op, ZoomAdd, ZoomMove, ZoomRemove, ZoomSet};
use es_ui::components::MenuEntry;
use gpui::{App, ClickEvent, Context, Pixels, Point, Window, point, px};
use std::ops::Range;
use stretch::{Stretch, stretches};

const LENGTH: Ticks = Ticks(2 * Ticks::PER_SECOND);
/// A shorter one ends before the picture has moved in.
const LEAST: Ticks = Ticks::from_millis(500);

#[derive(Debug, Clone, PartialEq)]
pub struct Zoomed {
    pub cue: ZoomCue,
    source_length: Ticks,
    pub stretches: Vec<Stretch>,
}

impl Zoomed {
    pub fn has_edge(&self, stretch: &Stretch, edge: Edge) -> bool {
        self.stretches.iter().all(|s| match edge {
            Edge::Start => stretch.span.start <= s.span.start,
            Edge::End => stretch.span.end >= s.span.end,
        })
    }
}

pub fn zooms(doc: &EditDocument, map: &TimeMap) -> Vec<Zoomed> {
    let cues = doc.zoom.cues.iter();
    let mut zooms: Vec<Zoomed> = cues
        .map(|cue| Zoomed {
            cue: cue.clone(),
            source_length: doc
                .source(cue.span.source)
                .map_or(Ticks::MAX, |s| s.duration),
            stretches: stretches(map, cue.span),
        })
        .filter(|zoom| !zoom.stretches.is_empty())
        .collect();
    zooms.sort_by_key(|zoom| zoom.stretches[0].frames.start);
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
        let zooms = timeline.zooms.iter();
        let pieces = zooms.map(|zoom| Piece {
            item: Item::Zoom(zoom.cue.id),
            places: zoom.stretches.iter().map(|s| s.frames.clone()).collect(),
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
        let from = zoom.stretches.get(place)?.frames.clone();
        let others = timeline.other_zooms(Some(id));
        let room = stretch::room(map, from.start, zoom.cue.span.start, &others);
        Some(Held::new(from, grip, room, frames(map.fps(), LEAST)))
    }

    fn moved(
        &self,
        timeline: &Timeline,
        (item, _): (Item, Item),
        held: &Held,
        to: &Range<i64>,
    ) -> Option<(String, Vec<Op>)> {
        let id = zoom_of(item)?;
        let was = timeline.zoomed(id)?.cue.span;
        let span = timeline.zoom_span(id, held, to);
        let span = span.filter(|span| *span != was)?;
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
        if let Some(Dragging {
            item: Item::Zoom(id),
            held,
            frames,
            ..
        }) = self.dragging()
            && let Some(span) = self.zoom_span(*id, held, frames)
            && let Some(zoom) = zooms.iter_mut().find(|z| z.cue.id == *id)
        {
            zoom.stretches = stretches(&self.map, span);
        }
        zooms
    }

    pub fn zoom_place(&self, frame: i64) -> Point<Pixels> {
        self.place(frame) + point(px(0.), px(RULER as f32 + 8.))
    }

    fn zoomed(&self, id: ZoomId) -> Option<&Zoomed> {
        self.zooms.iter().find(|z| z.cue.id == id)
    }

    fn other_zooms(&self, id: Option<ZoomId>) -> Vec<SourceSpan> {
        let others = self.zooms.iter().filter(|z| Some(z.cue.id) != id);
        others.map(|z| z.cue.span).collect()
    }

    fn zoom_span(&self, id: ZoomId, held: &Held, to: &Range<i64>) -> Option<SourceSpan> {
        let zoom = self.zoomed(id)?;
        let span = zoom.cue.span;
        if *to == held.from {
            return Some(span);
        }
        let stretch = zoom.stretches.iter().find(|s| s.frames == held.from)?;
        let all = (span, &zoom.stretches[..]);
        let moved = stretch::carried(&self.map, all, (stretch, held.grip), to)?;
        let others = self.other_zooms(Some(id));
        stretch::apart(moved, span.start, &others, zoom.source_length)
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
        let differs = |id: &&ZoomId| self.zoomed(**id).is_none_or(|z| z.cue.locked != is_locked);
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
        if !self.change_all(fl!("studio-menu-add-zoom"), vec![op.into()], cx) {
            return;
        }
        let document = self.session.read(cx).document();
        if let Some(item) = document.and_then(|doc| Zooms.newest(doc)) {
            self.focus_piece(item, window, cx);
            self.session.update(cx, |s, cx| s.select([item], cx));
            self.enter(item, 0, cx);
        }
        self.redraw(cx);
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
