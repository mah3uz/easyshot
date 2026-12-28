use super::canvas::Canvas;
use crate::keys::CHOICE;
use crate::playback::{Playback, PlaybackEvent};
use crate::strings::fl;
use crate::{Item, State, StudioEvent, StudioSession};
use es_engine::player::Records;
use es_geom::Rect;
use es_model::studio::{EditDocument, SourceId, UnitRect, ZoomFocus, ZoomId};
use es_studio::ops::{Batch, ZoomSet};
use es_studio::{Planner, frame_size};
use es_ui::a11y::{Accessible, Role};
use es_ui::theme::tokens;
use gpui::{
    AppContext, Bounds, Context, CursorStyle, DispatchPhase, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Render, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, canvas, div, point, prelude::FluentBuilder, px,
};
use std::path::Path;
use std::sync::Arc;

const SHORT_SIDE: u32 = 1080;
const HANDLE: Pixels = px(28.);
const DOT: Pixels = px(8.);
const LINE: Pixels = px(2.);
const DRAG_FROM: f64 = 3.;
const KEY_STEP: f64 = 0.01;
const OUT_OF_VIEW: f32 = 0.5;

struct Pinned {
    zoom: ZoomId,
    source: SourceId,
    at: [f64; 2],
    crop: UnitRect,
}

struct Held {
    from: Point<Pixels>,
    to: Point<Pixels>,
    on_handle: bool,
    is_moved: bool,
}

struct Planned {
    document: Arc<EditDocument>,
    planner: Planner,
    size: (u32, u32),
}

#[derive(Debug, Clone, Copy)]
struct Shot {
    clip: Bounds<Pixels>,
    part: UnitRect,
}

impl Planned {
    fn new(document: Arc<EditDocument>, records: &Records, folder: &Path) -> Self {
        let size = frame_size(&document, SHORT_SIDE);
        Planned {
            planner: Planner::new(&document, &records.borrowed(), size, folder),
            document,
            size,
        }
    }

    fn shot(&self, frame: i64, source: SourceId, picture: Bounds<Pixels>) -> Option<Shot> {
        let plan = self.planner.plan(frame);
        let layer = plan.screen.first().filter(|l| l.source == source)?;
        let Rect { x0, y0, x1, y1 } = layer.place;
        let corner = |x: f64, y: f64| {
            let across = (x / f64::from(self.size.0)) as f32;
            let down = (y / f64::from(self.size.1)) as f32;
            picture.origin + point(picture.size.width * across, picture.size.height * down)
        };
        Some(Shot {
            clip: Bounds::from_corners(corner(x0, y0), corner(x1, y1)),
            part: layer.crop,
        })
    }
}

impl Shot {
    fn on_screen(&self, [x, y]: [f64; 2]) -> Point<Pixels> {
        let across = (x - self.part.x) / self.part.w;
        let down = (y - self.part.y) / self.part.h;
        let size = self.clip.size;
        self.clip.origin + point(size.width * across as f32, size.height * down as f32)
    }

    fn in_clip(&self, at: Point<Pixels>) -> [f64; 2] {
        let from = at - self.clip.origin;
        let across = f64::from(from.x / self.clip.size.width).clamp(0., 1.);
        let down = f64::from(from.y / self.clip.size.height).clamp(0., 1.);
        [
            self.part.x + across * self.part.w,
            self.part.y + down * self.part.h,
        ]
    }

    fn shows(&self, [x, y]: [f64; 2]) -> bool {
        let part = self.part;
        (part.x..=part.x + part.w).contains(&x) && (part.y..=part.y + part.h).contains(&y)
    }
}

pub struct Pin {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    canvas: Entity<Canvas>,
    focus: FocusHandle,
    planned: Option<Planned>,
    planning: Option<Task<()>>,
    held: Option<Held>,
    was_on_handle: bool,
    is_moved_by_keys: bool,
    nudged: Option<(ZoomId, u64)>,
    _subscriptions: [Subscription; 5],
}

impl Pin {
    pub(super) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        canvas: Entity<Canvas>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = [
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| match event {
                StudioEvent::SelectionChanged | StudioEvent::StateChanged => this.let_go(cx),
                StudioEvent::DocumentChanged(_) => this.plan(cx),
                StudioEvent::SaveStateChanged | StudioEvent::Problem(_) => {}
            }),
            cx.subscribe(&playback, |this, playback, event: &PlaybackEvent, cx| {
                if *event == PlaybackEvent::Changed {
                    if playback.read(cx).is_playing() {
                        this.let_go(cx);
                    }
                    cx.notify();
                }
            }),
            cx.observe(&playback, |this, _, cx| this.plan(cx)),
            cx.observe(&canvas, |this, _, cx| {
                if this.planned.is_some() {
                    cx.notify();
                }
            }),
            cx.on_blur(&focus, window, |this, _, cx| {
                this.is_moved_by_keys = false;
                this.show_whole_or_not(cx);
            }),
        ];
        Pin {
            session,
            playback,
            canvas,
            focus,
            planned: None,
            planning: None,
            held: None,
            was_on_handle: false,
            is_moved_by_keys: false,
            nudged: None,
            _subscriptions: subscriptions,
        }
    }

    fn pinned(&self, cx: &gpui::App) -> Option<Pinned> {
        let session = self.session.read(cx);
        let document = session.document().filter(|doc| doc.zoom.enabled)?;
        let mut zooms = session.selection().iter().filter_map(|item| match item {
            Item::Zoom(id) => Some(*id),
            _ => None,
        });
        let zoom = zooms.next().filter(|_| zooms.next().is_none())?;
        let cue = document.zoom.cues.iter().find(|cue| cue.id == zoom)?;
        match cue.focus {
            ZoomFocus::Pinned { x, y } => Some(Pinned {
                zoom,
                source: cue.span.source,
                at: [x, y],
                crop: document.crop.unwrap_or(UnitRect::FULL),
            }),
            ZoomFocus::Smart | ZoomFocus::Pointer => None,
        }
    }

    fn can_edit(&self, cx: &gpui::App) -> bool {
        *self.session.read(cx).state() == State::Ready
    }

    fn plan(&mut self, cx: &mut Context<Self>) {
        if self.pinned(cx).is_none() {
            self.planned = None;
            self.planning = None;
            cx.notify();
            return;
        }
        let Some((document, records)) = self.playback.read(cx).in_the_player() else {
            return;
        };
        let is_planned = |p: &Planned| Arc::ptr_eq(&p.document, &document);
        if self.planning.is_some() || self.planned.as_ref().is_some_and(is_planned) {
            cx.notify();
            return;
        }
        let folder = self.session.read(cx).dir().to_path_buf();
        let made = cx.background_spawn(async move { Planned::new(document, &records, &folder) });
        self.planning = Some(cx.spawn(async move |this, cx| {
            let planned = made.await;
            let _ = this.update(cx, |this, cx| {
                this.planning = None;
                this.planned = Some(planned);
                // One that came while this one was made is next; those between are skipped.
                this.plan(cx);
            });
        }));
    }

    fn shot(&self, pinned: &Pinned, cx: &gpui::App) -> Option<Shot> {
        let playback = self.playback.read(cx);
        let frame = playback.shown().filter(|_| !playback.is_playing())?.frame;
        let picture = self.canvas.read(cx).place()?;
        self.planned.as_ref()?.shot(frame, pinned.source, picture)
    }

    pub fn handle(&self, cx: &gpui::App) -> Option<Point<Pixels>> {
        let pinned = self.pinned(cx)?;
        let shot = self.shot(&pinned, cx)?;
        let held = self.held.as_ref().filter(|held| held.is_moved);
        let at = held.map_or(pinned.at, |held| shot.in_clip(held.to));
        let clip = shot.clip;
        let at = shot.on_screen(at);
        Some(at.max(&clip.origin).min(&clip.bottom_right()))
    }

    fn show_whole_or_not(&mut self, cx: &mut Context<Self>) {
        let is_dragged = self.held.as_ref().is_some_and(|held| held.is_moved);
        let whole = is_dragged || self.is_moved_by_keys;
        self.playback.update(cx, |p, cx| p.show_whole(whole, cx));
        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.held = None;
        self.is_moved_by_keys = false;
        self.show_whole_or_not(cx);
        self.plan(cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) -> bool {
        let was_setting = self.held.is_some() || self.is_moved_by_keys;
        if was_setting {
            self.let_go(cx);
        }
        was_setting
    }

    fn put(&mut self, zoom: ZoomId, [x, y]: [f64; 2], by_a_key: bool, cx: &mut Context<Self>) {
        let set = ZoomSet {
            focus: Some(ZoomFocus::Pinned { x, y }),
            ..ZoomSet::new(zoom)
        };
        let batch = Batch {
            label: Some(fl!("studio-step-zoom-place")),
            ..Batch::new([set.into()])
        };
        let nudged = self.nudged.take();
        let done = self.session.update(cx, |session, cx| {
            if !by_a_key {
                return session.apply(&batch, cx).map(|_| None);
            }
            let rev = session.document().map(|doc| doc.rev);
            if nudged != rev.map(|rev| (zoom, rev)) {
                session.end_drag();
            }
            session.drag(&batch, cx).map(|answer| Some(answer.rev))
        });
        match done {
            Ok(rev) => self.nudged = rev.map(|rev| (zoom, rev)),
            Err(error) => tracing::warn!(%error, "the place of the zoom was not changed"),
        }
    }

    fn pressed(
        &mut self,
        event: &MouseDownEvent,
        on_handle: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        let was_on_handle = std::mem::replace(&mut self.was_on_handle, on_handle);
        if event.click_count == 2 && on_handle && was_on_handle {
            if let Some(Pinned { zoom, crop, .. }) = self.pinned(cx) {
                let middle = [crop.x + crop.w / 2., crop.y + crop.h / 2.];
                self.put(zoom, middle, false, cx);
            }
            return;
        }
        self.held = Some(Held {
            from: event.position,
            to: event.position,
            on_handle,
            is_moved: false,
        });
        cx.notify();
    }

    fn dragged(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(held) = &mut self.held else {
            return;
        };
        held.to = to;
        if !held.is_moved && (to - held.from).magnitude() >= DRAG_FROM {
            held.is_moved = true;
            self.show_whole_or_not(cx);
        }
        cx.notify();
    }

    fn released(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.held.take() else {
            return;
        };
        if (held.is_moved || !held.on_handle)
            && let Some(pinned) = self.pinned(cx)
            && let Some(shot) = self.shot(&pinned, cx)
        {
            self.put(pinned.zoom, shot.in_clip(held.to), false, cx);
        }
        self.show_whole_or_not(cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let (across, down) = match event.keystroke.key.as_str() {
            "left" => (-1., 0.),
            "right" => (1., 0.),
            "up" => (0., -1.),
            "down" => (0., 1.),
            "enter" if self.step_back(cx) => return cx.stop_propagation(),
            _ => return,
        };
        let Some(Pinned { zoom, at, crop, .. }) = self.pinned(cx) else {
            return;
        };
        cx.stop_propagation();
        let x = at[0] + across * KEY_STEP * crop.w;
        let y = at[1] + down * KEY_STEP * crop.h;
        let to = [
            x.clamp(crop.x, crop.x + crop.w),
            y.clamp(crop.y, crop.y + crop.h),
        ];
        self.is_moved_by_keys = true;
        self.show_whole_or_not(cx);
        if to != at {
            self.put(zoom, to, true, cx);
        }
    }
}

impl Render for Pin {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let over = div().absolute().inset_0();
        let shown = self.pinned(cx).and_then(|pinned| {
            let shot = self.shot(&pinned, cx)?;
            Some((shot, self.handle(cx)?, pinned))
        });
        let Some((shot, handle, pinned)) = shown else {
            return over;
        };
        let can_edit = self.can_edit(cx);
        let is_moved = self.held.as_ref().is_some_and(|held| held.is_moved);
        let is_out_of_view = !is_moved && !shot.shows(pinned.at);
        let ring = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let corner = self.canvas.read(cx).corner();
        let clip = shot.clip;
        let at = handle - clip.origin - point(HANDLE / 2., HANDLE / 2.);
        let percent = |v: f64, from: f64, size: f64| ((v - from) / size * 100.).round();
        let crop = pinned.crop;
        let value = fl!(
            "studio-zoom-place-value",
            across = percent(pinned.at[0], crop.x, crop.w),
            down = percent(pinned.at[1], crop.y, crop.h)
        );
        let grip = div()
            .id("zoom-place")
            .accessible(Role::Slider, fl!("studio-zoom-place-a11y"))
            .aria_value(value)
            .aria_description(fl!("studio-zoom-place-keys"))
            .key_context(CHOICE)
            .absolute()
            .left(at.x)
            .top(at.y)
            .size(HANDLE)
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border(LINE)
            .border_color(t.on_accent)
            .bg(t.accent.opacity(0.7))
            .shadow_md()
            .when(is_out_of_view || !can_edit, |d| d.opacity(OUT_OF_VIEW))
            .when(ring, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset(-LINE * 3.)
                        .rounded_full()
                        .border(LINE)
                        .border_color(t.accent),
                )
            })
            .child(div().size(DOT).rounded_full().bg(t.on_accent))
            .when(can_edit, |d| {
                d.track_focus(&self.focus)
                    .cursor(if is_moved {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    })
                    .hover(|s| s.bg(t.accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e, window, cx| this.pressed(e, true, window, cx)),
                    )
                    .on_key_down(cx.listener(|this, e, _, cx| this.on_key(e, cx)))
            });
        let this = cx.entity();
        let is_held = self.held.is_some();
        let drags = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                if !is_held {
                    return;
                }
                let moving = this.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moving.update(cx, |this, cx| this.dragged(e.position, cx));
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                        this.update(cx, |this, cx| this.released(cx));
                    }
                });
            },
        );
        let from = clip.origin - corner;
        let picture = div()
            .id("zoom-place-picture")
            .absolute()
            .left(from.x)
            .top(from.y)
            .w(clip.size.width)
            .h(clip.size.height)
            .when(can_edit, |d| {
                d.cursor(if is_moved {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::Crosshair
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e, window, cx| this.pressed(e, false, window, cx)),
                )
            })
            .child(grip);
        over.child(picture).child(drags.absolute().size_0())
    }
}
