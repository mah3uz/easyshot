mod edit;
mod flags;
mod gesture;
mod incoming;
pub(crate) mod kinds;
mod lanes;
mod layout;
mod marks;
mod media;
mod menu;
mod piece;
mod playhead;
mod points;
mod rows;
mod ruler;
mod scale;
mod slide;

pub use edit::Tool;
pub(crate) use incoming::look_like_sounds;
pub use incoming::{Found, Incoming, Spot};
pub use lanes::Drawn;
pub(crate) use media::later;
pub use points::{Flag, Points};
pub use sounds::Sound;
pub use zooms::Zoomed;

use crate::playback::{Playback, PlaybackEvent};
use crate::strings::fl;
use crate::{Changes, Item, State, StudioEvent, StudioSession};
use es_model::studio::{ClipId, MarkerId};
use es_project::Lost;
use es_studio::TimeMap;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gesture::Gesture;
use gpui::{
    AppContext, Bounds, Context, CursorStyle, Entity, EventEmitter, ExternalPaths, FocusHandle,
    InteractiveElement, IntoElement, Modifiers, MouseMoveEvent, ParentElement, Pixels, Point,
    Render, ScrollEvent, SharedString, StatefulInteractiveElement, StyleRefinement, Styled,
    Subscription, Task, Window, canvas, div, point, prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use incoming::Arriving;
use kinds::{PieceKind, clips, sounds, zooms};
use lanes::Lanes;
use marks::Naming;
use menu::OpenMenu;
use piece::{Nudged, Stop};
use playhead::Playhead;
pub(crate) use rows::{Kind, rows};
use rows::{RULER, Row, TICKS};
use scale::Scale;
use std::collections::HashSet;

pub struct SettingsWanted;

impl EventEmitter<SettingsWanted> for Timeline {}

const NAMES: Pixels = px(124.);
const LINE: Pixels = px(40.);
const WHEEL_ZOOM: f64 = 0.004;
const KEY_ZOOM: f64 = 1.5;

/// The lanes and the playhead over them are views of their own: playing redraws only the second.
pub struct Timeline {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    lanes: Entity<Lanes>,
    playhead: Entity<Playhead>,
    map: TimeMap,
    scale: Scale,
    frame: i64,
    was_playing: bool,
    room: Bounds<Pixels>,
    down: f64,
    tool: Tool,
    snaps: bool,
    pointer: Option<(Pixels, Modifiers)>,
    seeking: bool,
    gesture: Option<Gesture>,
    held: Option<(Pixels, Modifiers)>,
    pulling: Option<Task<()>>,
    menu: Option<OpenMenu>,
    stops: [Stop; PieceKind::ALL.len()],
    nudged: Option<Nudged>,
    zooms: Vec<Zoomed>,
    sounds: Vec<Sound>,
    all_rows: Vec<Row>,
    clips_top: f64,
    points: Points,
    is_range_lost: bool,
    flag_focus: FocusHandle,
    current_flag: Option<(MarkerId, ClipId)>,
    naming: Option<Naming>,
    refused: Option<SharedString>,
    forgetting: Option<Task<()>>,
    missing: HashSet<Lost>,
    why_no_more: Option<SharedString>,
    arriving: Option<Arriving>,
    _subscriptions: [Subscription; 2],
}

impl Timeline {
    pub(crate) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| match event {
                StudioEvent::DocumentChanged(changes) => this.document_changed(*changes, cx),
                StudioEvent::SelectionChanged | StudioEvent::StateChanged => this.redraw(cx),
                StudioEvent::SaveStateChanged | StudioEvent::Problem(_) => {}
            }),
            cx.subscribe(&playback, |this, _, _: &PlaybackEvent, cx| this.moved(cx)),
        ];
        let this = cx.weak_entity();
        let folder = session.read(cx).dir().to_path_buf();
        let lanes = cx.new(|cx| Lanes::new(this.clone(), folder, cx));
        let playhead = cx.new(|_| Playhead::new(this));
        let mut this = Timeline {
            session,
            playback,
            lanes,
            playhead,
            map: TimeMap::new(&Default::default()),
            scale: Scale::default(),
            frame: 0,
            was_playing: false,
            room: Bounds::default(),
            down: 0.,
            tool: Tool::Select,
            snaps: true,
            pointer: None,
            seeking: false,
            gesture: None,
            held: None,
            pulling: None,
            menu: None,
            stops: PieceKind::ALL.map(|_| Stop::new(cx)),
            nudged: None,
            zooms: Vec::new(),
            sounds: Vec::new(),
            all_rows: Vec::new(),
            clips_top: 0.,
            points: Points::default(),
            is_range_lost: false,
            flag_focus: cx.focus_handle().tab_stop(true),
            current_flag: None,
            naming: None,
            refused: None,
            forgetting: None,
            missing: HashSet::new(),
            why_no_more: None,
            arriving: None,
            _subscriptions: subscriptions,
        };
        this.document_changed(Changes::all(), cx);
        this
    }

    pub fn drawn(&self, cx: &gpui::App) -> Drawn {
        self.lanes.read(cx).drawn()
    }

    pub fn can_edit(&self, cx: &gpui::App) -> bool {
        *self.session.read(cx).state() == State::Ready
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_of(PieceKind::Clips).is_focused(window)
    }

    pub fn has_clips(&self) -> bool {
        self.map.frames() > 0
    }

    pub fn is_fitted(&self) -> bool {
        self.scale.is_fitted()
    }

    pub fn zoom_level(&self) -> f64 {
        self.scale.level()
    }

    pub fn snaps(&self) -> bool {
        self.snaps
    }

    pub fn refused(&self) -> Option<&SharedString> {
        self.refused.as_ref()
    }

    pub fn place(&self, frame: i64) -> Point<Pixels> {
        let x = px(self.scale.x(frame as f64) as f32);
        self.room.origin + point(x, px(TICKS as f32 / 2.))
    }

    pub fn clip_place(&self, frame: i64) -> Point<Pixels> {
        self.place(frame) + point(px(0.), px((RULER + self.clips_top) as f32 + 12.))
    }

    pub fn flag_place(&self, frame: i64) -> Point<Pixels> {
        self.place(frame) + point(px(1.), px(RULER as f32 / 2.))
    }

    fn redraw(&mut self, cx: &mut Context<Self>) {
        self.lanes.update(cx, |_, cx| cx.notify());
        self.playhead.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn document_changed(&mut self, changes: Changes, cx: &mut Context<Self>) {
        let shown =
            Changes::CLIPS | Changes::SOURCES | Changes::FPS | Changes::AUDIO | Changes::ZOOM;
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        if changes.intersects(shown) {
            self.map = TimeMap::new(&document);
            self.zooms = zooms::zooms(&document, &self.map);
            self.sounds = sounds::sounds(&document, &self.map);
            for kind in PieceKind::ALL {
                self.stops[kind as usize].pieces = kind.parts().pieces(self);
            }
            let last = self.sounds.iter().map(|s| s.frames.end).max();
            let frames = self.map.frames();
            self.scale.set_frames(frames.max(last.unwrap_or_default()));
            self.all_rows = rows::rows_of(&document, &self.sounds);
            self.clips_top = rows::top_of(Kind::Clips, &self.all_rows);
            let document = document.clone();
            self.lanes.update(cx, |lanes, cx| lanes.show(document, cx));
        }
        if changes.intersects(shown | Changes::MARKERS | Changes::RANGE) {
            self.read_points(&document, cx);
            self.redraw(cx);
        }
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        let playback = self.playback.read(cx);
        let (frame, is_playing) = (playback.frame(), playback.is_playing());
        let before = std::mem::replace(&mut self.frame, frame);
        let started = is_playing && !std::mem::replace(&mut self.was_playing, is_playing);
        if (frame, started) == (before, false) {
            return;
        }
        // A view that was moved away from the playhead stays there until playing starts again.
        let follows = started || !is_playing || self.scale.shows(before);
        let is_held = self.seeking || self.gesture.is_some();
        if follows && !is_held && !self.scale.shows(frame) {
            self.scale.bring(frame);
            self.redraw(cx);
        }
        self.playhead.update(cx, |_, cx| cx.notify());
    }

    fn measured(&mut self, room: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.room.size == room.size {
            self.room = room;
            return;
        }
        self.room = room;
        self.scale.set_width(f64::from(room.size.width));
        self.redraw(cx);
    }

    fn rows(&self, cx: &gpui::App) -> Vec<Row> {
        if self.session.read(cx).document().is_none() {
            return Vec::new();
        }
        let mut rows = self.all_rows.clone();
        rows::fit(&mut rows, f64::from(self.room.size.height) - RULER);
        rows
    }

    fn down(&self, rows: &[Row]) -> f64 {
        let room = f64::from(self.room.size.height) - RULER;
        let hidden = (rows::whole_height(rows) - room).max(0.);
        self.down.clamp(0., hidden)
    }

    fn bring_row_of(&mut self, item: Item, cx: &gpui::App) {
        let kind = match PieceKind::of(item) {
            Some(PieceKind::Clips) => Some(Kind::Clips),
            Some(PieceKind::Zooms) => Some(Kind::Zooms),
            Some(PieceKind::Sounds) => self.sound(item).map(|s| s.row),
            None => None,
        };
        let rows = self.rows(cx);
        if let Some(row) = rows.iter().find(|row| Some(row.kind) == kind) {
            let room = f64::from(self.room.size.height) - RULER;
            let least = row.top + row.height - room;
            self.down = self.down(&rows).max(least).min(row.top);
        }
    }

    fn anchor(&self) -> f64 {
        if self.scale.shows(self.frame) {
            self.scale.x(self.frame as f64)
        } else {
            self.scale.width() / 2.
        }
    }

    pub(crate) fn zoom(&mut self, closer: bool, cx: &mut Context<Self>) {
        let factor = if closer { KEY_ZOOM } else { 1. / KEY_ZOOM };
        self.scale.zoom_by(factor, self.anchor());
        self.redraw(cx);
    }

    pub(crate) fn set_zoom_level(&mut self, level: f64, cx: &mut Context<Self>) {
        self.scale.set_level(level, self.anchor());
        self.redraw(cx);
    }

    pub(crate) fn fit(&mut self, cx: &mut Context<Self>) {
        self.scale.fit();
        self.redraw(cx);
    }

    fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if self.is_dragging() {
            return;
        }
        let by = event.delta.pixel_delta(LINE);
        if event.modifiers.control {
            let x = f64::from(event.position.x - self.room.left());
            let factor = (f64::from(by.y) * WHEEL_ZOOM).exp();
            self.scale.zoom_by(factor, x.clamp(0., self.scale.width()));
        } else {
            let by = if by.x.abs() > by.y.abs() { by.x } else { by.y };
            self.scale.pan(-f64::from(by));
        }
        self.redraw(cx);
        cx.stop_propagation();
    }

    fn wheel_on_names(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        self.down -= f64::from(event.delta.pixel_delta(LINE).y);
        self.down = self.down(&rows);
        self.redraw(cx);
        cx.stop_propagation();
    }

    fn point_at(&mut self, event: Option<&MouseMoveEvent>, cx: &mut Context<Self>) {
        let below_the_ruler = self.room.top() + px(RULER as f32);
        self.pointer = event
            .filter(|e| self.room.contains(&e.position) && e.position.y > below_the_ruler)
            .map(|e| (e.position.x, e.modifiers));
        if self.tool(cx) == Tool::Split {
            self.playhead.update(cx, |_, cx| cx.notify());
        }
    }

    fn names(&self, t: &Tokens, rows: &[Row], down: f64) -> impl IntoElement {
        let names = rows.iter().enumerate().map(|(i, row)| {
            let is_more = matches!(row.kind, Kind::More(..));
            let colour = if row.is_off || is_more {
                t.text_tertiary
            } else {
                t.text_secondary
            };
            div()
                .id(("lane-name", i))
                .absolute()
                .left_0()
                .right_0()
                .top(px((row.top - down) as f32))
                .h(px(row.height as f32))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .text_color(colour)
                .typeset(t.type_scale.label)
                .tip(row.name.clone())
                .child(match is_more {
                    true => div().w(px(14.)).flex_none().into_any_element(),
                    false => Icon::new(row.icon)
                        .size(px(14.))
                        .flex_none()
                        .into_any_element(),
                })
                .child(
                    div()
                        .id("name")
                        .accessible(Role::Label, row.name.clone())
                        .min_w_0()
                        .truncate()
                        .child(row.name.clone()),
                )
        });
        div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .children(names)
    }
}

impl Render for Timeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let rows = self.rows(cx);
        let down = self.down(&rows);
        let over = StyleRefinement::default().absolute().inset_0();
        let this = cx.weak_entity();
        let measure = canvas(
            move |room, _, cx| {
                cx.defer(move |cx| {
                    let _ = this.update(cx, |this, cx| this.measured(room, cx));
                });
            },
            |_, (), _, _| {},
        );
        let cursor = match self.tool(cx) {
            Tool::Select => CursorStyle::Arrow,
            Tool::Split => CursorStyle::Crosshair,
        };
        let names = div()
            .id("lane-names")
            .flex()
            .flex_col()
            .flex_none()
            .w(NAMES)
            .h_full()
            .border_r(t.metrics.hairline)
            .border_color(t.border)
            .on_scroll(cx.listener(|this, e, _, cx| this.wheel_on_names(e, cx)))
            .child(
                div()
                    .flex_none()
                    .h(px(RULER as f32))
                    .flex()
                    .items_center()
                    .px(px(6.))
                    .border_b(t.metrics.hairline)
                    .border_color(t.border)
                    .child(self.add_button(cx)),
            )
            .child(self.names(&t, &rows, down));
        let lanes = div()
            .id("lanes")
            .accessible(Role::Group, fl!("studio-lanes-a11y"))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .cursor(cursor)
            .on_scroll(cx.listener(|this, e, _, cx| this.wheel(e, cx)))
            .on_mouse_move(cx.listener(|this, e, _, cx| this.point_at(Some(e), cx)))
            .on_hover(cx.listener(|this, is_over: &bool, _, cx| {
                if !is_over {
                    this.point_at(None, cx);
                }
            }))
            .child(measure.absolute().size_full())
            .child(self.lanes.clone().cached(over.clone()))
            .child(self.playhead.clone().cached(over))
            .children(self.name_field(&t));
        div()
            .id("timeline-files")
            .size_full()
            .flex()
            .on_drag_move(cx.listener(|this, e, _, cx| this.files_over(e, cx)))
            .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| this.drop_files(files, cx)))
            .when(!rows.is_empty(), |d| d.child(names))
            .child(lanes)
            .children(self.menu())
    }
}
