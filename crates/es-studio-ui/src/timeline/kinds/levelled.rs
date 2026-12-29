use super::bars::{self, Facts, GAP, WIDEST_FIGURE};
use super::images::frames;
use super::spanned::Spanned;
use super::{At, Parts, PieceKind, stretch};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::menu::{Asked, Choices};
use crate::timeline::piece::Piece;
use crate::timeline::piece::bar::{Grip, Held};
use crate::timeline::piece::look::{self, Lane};
use crate::timeline::rows::{Kind, Row, free_row};
use crate::window::{clock, part_seen};
use es_model::studio::{EditDocument, FrameRate, MIN_CLIP, SourceSpan, Ticks, UnitRect};
use es_studio::TimeMap;
use es_studio::ops::Op;
use es_ui::components::MenuEntry;
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{App, Context, IntoElement, ParentElement, Styled, Window, px};
use gpui_component::Icon;
use std::marker::PhantomData;
use std::ops::Range;

const LENGTH: Ticks = Ticks(3 * Ticks::PER_SECOND);
/// With less than this left of the video, a new one starts earlier instead of being this short.
const LEAST_NEW: Ticks = Ticks::from_millis(500);
const ICON: f64 = 12.;

#[derive(Debug, Clone, PartialEq)]
pub struct Levelled<T> {
    pub on: Spanned<T>,
    pub level: usize,
}

pub trait OnLevels: Clone + 'static {
    const KIND: PieceKind;

    fn all(document: &EditDocument) -> &[Self];

    fn on(timeline: &Timeline) -> &[Levelled<Self>];

    fn row(level: usize) -> Kind;

    fn item(&self) -> Item;

    fn span(&self) -> SourceSpan;

    fn name(&self) -> String;

    fn own_words(&self) -> Option<String> {
        None
    }

    fn icon(&self) -> IconName;

    fn fade_in(&self) -> Ticks {
        Ticks::ZERO
    }

    fn copy(&self, span: SourceSpan) -> Op;

    fn spanning(&self, span: SourceSpan) -> Op;

    fn removal(item: Item) -> Option<Op>;

    fn removal_label(count: usize) -> String;

    fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices;

    fn adds(timeline: &Timeline, here: Option<i64>, cx: &mut Context<Timeline>) -> Vec<MenuEntry>;
}

pub fn levelled<T: OnLevels>(doc: &EditDocument, map: &TimeMap) -> Vec<Levelled<T>> {
    let all = T::all(doc).iter();
    let all = all.filter_map(|x| Spanned::new((x.item(), x.clone()), x.span(), doc, map));
    let mut all: Vec<Spanned<T>> = all.collect();
    all.sort_by_key(Spanned::first_frame);
    let mut taken = Vec::new();
    let all = all.into_iter().map(|on| Levelled {
        level: free_row(&mut taken, on.places()),
        on,
    });
    let mut all: Vec<Levelled<T>> = all.collect();
    all.sort_by_key(|x| x.level);
    all
}

pub fn levels<T>(all: &[Levelled<T>]) -> usize {
    all.iter().map(|x| x.level + 1).max().unwrap_or_default()
}

fn least(fps: FrameRate) -> i64 {
    frames(fps, MIN_CLIP)
}

fn words<T: OnLevels>(on: &Spanned<T>, fps: FrameRate) -> String {
    let time = |frame| clock(fps.frame_start(frame));
    let first = &on.stretches[0].frames;
    let name = on.what.name();
    let name = match on.what.own_words() {
        Some(own) => format!("{name}, {own}"),
        None => name,
    };
    let (start, end) = (time(first.start), time(first.end));
    let words = fl!("studio-placed-a11y", name = name, start = start, end = end);
    match on.stretches.len() - 1 {
        0 => words,
        more => format!("{words}, {}", fl!("studio-more-places-a11y", places = more)),
    }
}

fn facts<T: OnLevels>(what: &T, room: f64, t: &Tokens) -> Facts {
    let name = what.own_words().unwrap_or_else(|| what.name());
    let icon = (room >= ICON).then(|| {
        Icon::new(what.icon())
            .size(px(ICON as f32))
            .flex_none()
            .text_color(t.text_secondary)
            .into_any_element()
    });
    let room = room - ICON - GAP;
    let is_all = room >= name.chars().count() as f64 * WIDEST_FIGURE;
    let name = bars::name(name, room);
    Facts {
        shown: icon.into_iter().chain(name).collect(),
        is_all,
    }
}

pub struct Levels<T>(PhantomData<T>);

impl<T> Levels<T> {
    pub const PARTS: Self = Levels(PhantomData);
}

impl<T: OnLevels> Parts for Levels<T> {
    fn pieces(&self, timeline: &Timeline) -> Vec<Piece> {
        T::on(timeline).iter().map(|x| x.on.piece()).collect()
    }

    fn lane(&self, lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane {
        let timeline = view.timeline.read(cx);
        let mine = T::on(timeline).iter();
        let mine = mine.filter(|x| T::row(x.level) == row.kind);
        let mut mine: Vec<Spanned<T>> = mine.map(|x| x.on.clone()).collect();
        let dragging = timeline.dragging();
        if let Some(dragging) = dragging
            && let Some(on) = mine.iter_mut().find(|on| on.item == dragging.item)
        {
            on.follow(dragging, &timeline.map, &[]);
        }
        let bars = bars::draw(
            &mine,
            dragging.map(|d| d.item),
            (row, view),
            |on| words(on, lanes.map.fps()),
            |on, room| facts(&on.what, room, &view.t),
        );
        look::lane(row, format!("{:?}", row.kind), row.name.clone()).children(bars)
    }

    fn choices(&self, timeline: &Timeline, _: &Asked, cx: &mut Context<Timeline>) -> Choices {
        T::choices(timeline, cx)
    }

    fn adds(
        &self,
        timeline: &Timeline,
        here: Option<i64>,
        cx: &mut Context<Timeline>,
    ) -> Vec<MenuEntry> {
        T::adds(timeline, here, cx)
    }

    fn copy(&self, timeline: &Timeline, (item, place): At, _: &App) -> Option<(String, Vec<Op>)> {
        let (on, map) = (timeline.levelled::<T>(item)?, &timeline.map);
        let first = &on.stretches.get(place)?.frames;
        let run = stretch::run(map, first.start);
        let after = first.end..run.end.min(first.end + first.end - first.start);
        let after = Some(after).filter(|a| a.end - a.start >= least(map.fps()));
        let after = after.and_then(|after| stretch::span_of(map, &after));
        let own = [on.span];
        let after = after.and_then(|span| stretch::apart(span, span.end, &own, Ticks::MAX));
        let label = fl!("studio-step-placed-duplicate", name = on.what.name());
        Some((label, vec![on.what.copy(after.unwrap_or(on.span))]))
    }

    fn newest(&self, document: &EditDocument) -> Option<Item> {
        T::all(document).last().map(T::item)
    }

    fn removal(&self, item: Item) -> Option<Op> {
        T::removal(item)
    }

    fn removal_label(&self, count: usize) -> String {
        T::removal_label(count)
    }

    fn split(
        &self,
        timeline: &mut Timeline,
        items: &[Item],
        frame: i64,
        cx: &mut Context<Timeline>,
    ) {
        timeline.split_levelled::<T>(items, frame, cx);
    }

    fn brings_the_playhead(&self) -> bool {
        true
    }

    fn best_seen(&self, timeline: &Timeline, (item, place): At) -> Option<i64> {
        let on = timeline.levelled::<T>(item)?;
        let frames_of = &on.stretches.get(place)?.frames;
        let faded_in = frames_of.start + frames(timeline.map.fps(), on.what.fade_in());
        Some(faded_in.min(frames_of.end - 1))
    }

    fn hold(
        &self,
        timeline: &mut Timeline,
        (item, place): At,
        grip: Grip,
        _: &mut Context<Timeline>,
    ) -> Option<Held> {
        let map = &timeline.map;
        let on = timeline.levelled::<T>(item)?;
        on.held(map, (place, grip), &[], least(map.fps()))
    }

    fn moved(
        &self,
        timeline: &Timeline,
        (item, _): (Item, Item),
        held: &Held,
        to: &Range<i64>,
    ) -> Option<(String, Vec<Op>)> {
        let on = timeline.levelled::<T>(item)?;
        let span = on.moved(&timeline.map, held, to, &[]);
        let span = span.filter(|span| *span != on.span)?;
        let name = on.what.name();
        let label = match held.grip {
            Grip::Body => fl!("studio-step-placed-move", name = name),
            Grip::Edge(_) => fl!("studio-step-placed-length", name = name),
        };
        Some((label, vec![on.what.spanning(span)]))
    }
}

impl Timeline {
    pub(super) fn levelled<T: OnLevels>(&self, item: Item) -> Option<&Spanned<T>> {
        let mut all = T::on(self).iter().map(|x| &x.on);
        all.find(|on| on.item == item)
    }

    pub(in crate::timeline) fn row_of_levelled<T: OnLevels>(&self, item: Item) -> Option<Kind> {
        let found = T::on(self).iter().find(|x| x.on.item == item)?;
        Some(T::row(found.level))
    }

    pub(super) fn chosen_levelled<T: OnLevels>(&self, cx: &App) -> Vec<&T> {
        let chosen = self.selected(T::KIND, cx).into_iter();
        let chosen = chosen.filter_map(|item| self.levelled::<T>(item));
        chosen.map(|on| &on.what).collect()
    }

    pub(super) fn add_levelled<T: OnLevels>(
        &mut self,
        (frame, label): (i64, String),
        add: impl FnOnce(SourceSpan) -> Op,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Item> {
        if !self.can_edit(cx) {
            return None;
        }
        let Some(span) = self.span_of_a_new_one(frame) else {
            self.refuse(fl!("studio-placed-outside").into(), cx);
            return None;
        };
        self.add_faded(T::KIND, label, add(span), window, cx)
    }

    pub(super) fn add_faded(
        &mut self,
        kind: PieceKind,
        label: String,
        op: Op,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Item> {
        let item = self.add_piece(kind, label, op, window, cx)?;
        self.go_past_the_fade(item, cx);
        Some(item)
    }

    /// On the frame where it starts it has not faded in yet.
    pub(super) fn go_past_the_fade(&self, item: Item, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = this.update(cx, |this, cx| {
                let is_playing = this.playback.read(cx).is_playing();
                let to = this.best_seen((item, 0)).filter(|to| *to > this.now(cx));
                if let Some(to) = to.filter(|_| !is_playing) {
                    this.seek(to, cx);
                }
            });
        });
    }

    pub(super) fn seen_at(&self, frame: i64, cx: &App) -> UnitRect {
        let session = self.session.read(cx);
        let document = session.document();
        let player = self.playback.read(cx).in_the_player();
        let seen = document.zip(player).and_then(|(document, (_, records))| {
            part_seen(document, &records, session.dir(), frame)
        });
        seen.or_else(|| document?.crop).unwrap_or(UnitRect::FULL)
    }

    pub(super) fn span_of_a_new_one(&self, frame: i64) -> Option<SourceSpan> {
        let (fps, run) = (self.map.fps(), stretch::run(&self.map, frame));
        let length = frames(fps, LENGTH);
        let is_near_the_end = run.end - frame < frames(fps, LEAST_NEW);
        let start = if is_near_the_end {
            run.start.max(run.end - length)
        } else {
            frame
        };
        stretch::span_of(&self.map, &(start..run.end.min(start + length)))
    }

    fn split_levelled<T: OnLevels>(&mut self, items: &[Item], frame: i64, cx: &mut Context<Self>) {
        let all = items.iter().filter_map(|item| self.levelled::<T>(*item));
        let there = all.filter_map(|on| {
            let place = on.places().into_iter().find(|p| p.contains(&frame))?;
            Some((on, place))
        });
        let there: Vec<_> = there.collect();
        if there.is_empty() {
            return self.refuse(fl!("studio-placed-split-outside").into(), cx);
        }
        let least = least(self.map.fps());
        if (there.iter()).any(|(_, p)| (frame - p.start).min(p.end - frame) < least) {
            let seconds = MIN_CLIP.to_seconds();
            let why = fl!("studio-placed-split-too-short", seconds = seconds);
            return self.refuse(why.into(), cx);
        }
        let mut ops: Vec<Op> = Vec::new();
        for (on, place) in &there {
            let Some(second) = stretch::span_of(&self.map, &(frame..place.end)) else {
                continue;
            };
            let (first, second) = (
                SourceSpan {
                    end: second.start,
                    ..on.span
                },
                SourceSpan {
                    start: second.start,
                    ..on.span
                },
            );
            ops.extend([on.what.spanning(first), on.what.copy(second)]);
        }
        let label = match &there[..] {
            [(on, _)] => fl!("studio-step-placed-split", name = on.what.name()),
            _ => fl!("studio-step-split"),
        };
        self.change_all(label, ops, cx);
    }
}
