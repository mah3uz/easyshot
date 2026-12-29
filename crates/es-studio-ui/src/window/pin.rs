use super::canvas::Canvas;
use super::placed::{self, Grip, Hold, Lines, Placed};
use super::shot::{On, Planned, Shot};
use super::typing::Typing;
use crate::playback::{Playback, PlaybackEvent};
use crate::timeline::kinds::drawings::Draft;
use crate::timeline::{self, Timeline};
use crate::{Item, State, StudioEvent, StudioSession};
use es_anno::BundledText;
use es_model::Tool;
use es_studio::ops::{Batch, Op};
use es_ui::text_edit::EditsText;
use gpui::{
    App, AppContext, Bounds, Context, DispatchPhase, Entity, FocusHandle, IntoElement,
    KeyDownEvent, Modifiers, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Point, Render, Styled, Subscription, Task, Window, canvas, div, px,
};
use std::sync::Arc;

pub(super) const LINE: Pixels = px(2.);
const DRAG_FROM: f64 = 3.;

pub(super) enum Holding {
    ZoomPlace { on_handle: bool },
    Placed { hold: Hold, start: Box<Placed> },
    Draft(Box<Draft>),
}

pub(super) struct Held {
    pub from: Point<Pixels>,
    pub to: Point<Pixels>,
    pub what: Holding,
    pub is_moved: bool,
    pub lines: Lines,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum How {
    AtOnce,
    WithTheDrag,
    ByAKey,
}

pub struct Pin {
    pub(super) session: Entity<StudioSession>,
    pub(super) playback: Entity<Playback>,
    pub(super) canvas: Entity<Canvas>,
    pub(super) timeline: Entity<Timeline>,
    pub(super) focus: FocusHandle,
    planned: Option<Planned>,
    planning: Option<Task<()>>,
    pub(super) drawing: Option<Tool>,
    pub(super) held: Option<Held>,
    pub(super) typing: Option<Typing>,
    pub(super) typing_soon: Option<(Item, bool)>,
    pub(super) over: Option<Item>,
    pub(super) was_on_handle: bool,
    pub(super) is_zoom_moved_by_keys: bool,
    nudged: Option<(Item, u64)>,
    _subscriptions: [Subscription; 6],
}

pub(super) fn follow_a_drag<V: 'static>(
    this: Entity<V>,
    dragged: fn(&mut V, Point<Pixels>, Modifiers, &mut Context<V>),
    released: fn(&mut V, Modifiers, &mut Context<V>),
) -> impl IntoElement {
    let drags = canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            let moving = this.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    moving.update(cx, |this, cx| dragged(this, e.position, e.modifiers, cx));
                }
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                    this.update(cx, |this, cx| released(this, e.modifiers, cx));
                }
            });
        },
    );
    drags.absolute().size_0()
}

impl Pin {
    pub(super) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        canvas: Entity<Canvas>,
        timeline: Entity<Timeline>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = [
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| match event {
                // The press that selects a placed thing holds it too.
                StudioEvent::SelectionChanged if this.is_at_the_selected(cx) => cx.notify(),
                StudioEvent::SelectionChanged | StudioEvent::StateChanged => this.let_go(cx),
                StudioEvent::DocumentChanged(_) => {
                    this.keep_typing_only_in_its_own_text(cx);
                    this.plan(cx);
                }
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
            cx.observe(&timeline, |this, timeline, cx| {
                let drawing = match timeline.read(cx).tool(cx) {
                    timeline::Tool::Draw(tool) => Some(tool),
                    _ => None,
                };
                if this.drawing != drawing {
                    this.drawing = drawing;
                    this.let_go(cx);
                }
            }),
            cx.on_blur(&focus, window, |this, window, cx| {
                if window.is_window_active() {
                    this.end_text(cx);
                }
                this.is_zoom_moved_by_keys = false;
                this.show_whole_or_not(cx);
            }),
        ];
        Pin {
            session,
            playback,
            canvas,
            timeline,
            focus,
            planned: None,
            planning: None,
            drawing: None,
            held: None,
            typing: None,
            typing_soon: None,
            over: None,
            was_on_handle: false,
            is_zoom_moved_by_keys: false,
            nudged: None,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn selected(&self, cx: &App) -> Option<Item> {
        let mut selection = self.session.read(cx).selection().iter();
        selection
            .next()
            .copied()
            .filter(|_| selection.next().is_none())
    }

    fn is_at_the_selected(&self, cx: &App) -> bool {
        let item = match (&self.typing, &self.held) {
            (Some(typing), _) => typing.item,
            (None, Some(held)) => match &held.what {
                Holding::Placed { start, .. } => start.item,
                Holding::ZoomPlace { .. } | Holding::Draft(_) => return false,
            },
            (None, None) => return false,
        };
        self.selected(cx) == Some(item)
    }

    pub(super) fn can_edit(&self, cx: &App) -> bool {
        *self.session.read(cx).state() == State::Ready
    }

    pub(super) fn placed(&self, cx: &App) -> Vec<Placed> {
        let document = self.session.read(cx).document();
        let shown = self.playback.read(cx).shown();
        match (document, &self.planned, shown) {
            (Some(document), Some(planned), Some(shown)) => {
                placed::placed(document, planned, shown.frame)
            }
            _ => Vec::new(),
        }
    }

    fn plan(&mut self, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document();
        let is_needed = self.drawing.is_some()
            || document.is_some_and(|doc| placed::has_any(doc))
            || self.pinned(cx).is_some();
        if !is_needed {
            self.planned = None;
            self.planning = None;
            cx.notify();
            return;
        }
        let Some((document, records)) = self.playback.read(cx).in_the_player() else {
            return;
        };
        let reads_words = self.drawing.is_some();
        let is_planned = |p: &Planned| {
            Arc::ptr_eq(&p.document, &document) && (p.words.is_some() || !reads_words)
        };
        if self.planning.is_some() || self.planned.as_ref().is_some_and(is_planned) {
            cx.notify();
            return;
        }
        let folder = self.session.read(cx).dir().to_path_buf();
        let words = self.words();
        let made = cx.background_spawn(async move {
            Planned::new(document, &records, &folder, words, reads_words)
        });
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

    pub(super) fn words(&self) -> Option<Arc<BundledText>> {
        self.planned.as_ref()?.words.clone()
    }

    pub(super) fn shot(&self, on: On, cx: &App) -> Option<Shot> {
        let playback = self.playback.read(cx);
        let frame = playback.shown().filter(|_| !playback.is_playing())?.frame;
        let picture = self.canvas.read(cx).place()?;
        self.planned.as_ref()?.shot(frame, on, picture)
    }

    pub(super) fn show_whole_or_not(&mut self, cx: &mut Context<Self>) {
        let is_dragged = self
            .held
            .as_ref()
            .is_some_and(|held| held.is_moved && matches!(held.what, Holding::ZoomPlace { .. }));
        let whole = is_dragged || self.is_zoom_moved_by_keys;
        self.playback.update(cx, |p, cx| p.show_whole(whole, cx));
        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.end_text(cx);
        let selected = self.selected(cx);
        self.typing_soon
            .take_if(|(item, _)| Some(*item) != selected);
        let held = self.held.take().map(|held| held.what);
        if let Some(Holding::Draft(_)) = held {
            self.session.update(cx, |s, cx| s.cancel_drag(cx));
        }
        self.is_zoom_moved_by_keys = false;
        self.show_whole_or_not(cx);
        self.plan(cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.typing.is_some() {
            self.end_text(cx);
            return true;
        }
        let is_dragged = |held: &Held| held.is_moved && matches!(held.what, Holding::Placed { .. });
        if self.held.as_ref().is_some_and(is_dragged) {
            self.session
                .update(cx, |session, cx| session.cancel_drag(cx));
        }
        let was_setting = self.held.is_some() || self.is_zoom_moved_by_keys;
        if was_setting {
            self.let_go(cx);
        }
        was_setting
    }

    pub(super) fn put(
        &mut self,
        (item, op): (Item, Op),
        label: String,
        how: How,
        cx: &mut Context<Self>,
    ) {
        let batch = Batch {
            label: Some(label),
            ..Batch::new([op])
        };
        let nudged = self.nudged.take();
        let done = self.session.update(cx, |session, cx| {
            if how == How::AtOnce {
                return session.apply(&batch, cx).map(|_| None);
            }
            let rev = session.document().map(|doc| doc.rev);
            if how == How::ByAKey && nudged != rev.map(|rev| (item, rev)) {
                session.end_drag();
            }
            let answer = session.drag(&batch, cx)?;
            Ok((how == How::ByAKey).then_some(answer.rev))
        });
        match done {
            Ok(rev) => self.nudged = rev.map(|rev| (item, rev)),
            Err(error) => tracing::warn!(%error, "nothing was moved on the picture"),
        }
    }

    pub(super) fn hold(&mut self, what: Holding, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.nudged = None;
        self.session.update(cx, |session, _| session.end_drag());
        self.held = Some(Held {
            from: at,
            to: at,
            what,
            is_moved: false,
            lines: Lines::default(),
        });
        cx.notify();
    }

    fn dragged(&mut self, to: Point<Pixels>, keys: Modifiers, cx: &mut Context<Self>) {
        let Some(held) = &mut self.held else {
            return;
        };
        if let Holding::Draft(_) = held.what {
            return self.draw_to(to, keys, cx);
        }
        held.to = to;
        if !held.is_moved && (to - held.from).magnitude() >= DRAG_FROM {
            held.is_moved = true;
            self.show_whole_or_not(cx);
        }
        self.drag_placed(keys, cx);
        cx.notify();
    }

    fn released(&mut self, keys: Modifiers, cx: &mut Context<Self>) {
        let Some(held) = self.held.take() else {
            return;
        };
        match held.what {
            Holding::ZoomPlace { on_handle } => {
                if held.is_moved || !on_handle {
                    self.put_zoom_place(held.to, cx);
                }
            }
            Holding::Draft(draft) => self.end_drawing(*draft, held.to, keys, cx),
            Holding::Placed { hold, .. } => {
                self.session.update(cx, |session, _| session.end_drag());
                if !held.is_moved && hold == Hold::By(Grip::INSIDE) {
                    self.select_at(held.to, cx);
                }
            }
        }
        self.show_whole_or_not(cx);
    }

    pub(super) fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.typing.is_some() {
            if es_ui::text_edit::key_down(self, event, cx) {
                cx.stop_propagation();
            }
            return;
        }
        let by = match event.keystroke.key.as_str() {
            "left" => [-1., 0.],
            "right" => [1., 0.],
            "up" => [0., -1.],
            "down" => [0., 1.],
            "enter" if self.step_back(cx) || self.start_typing(cx) => {
                return cx.stop_propagation();
            }
            _ => return,
        };
        if let Some(pinned) = self.pinned(cx) {
            self.nudge_zoom_place(&pinned, by, cx);
        } else if let Some(placed) = self.selected_placed(cx).filter(|p| !p.is_card()) {
            self.nudge_placed(&placed, by, event.keystroke.modifiers, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    pub(super) fn in_view(&self, bounds: Bounds<Pixels>, cx: &App) -> Bounds<Pixels> {
        self.canvas.read(cx).in_pane(bounds)
    }
}

impl Render for Pin {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let over = div().absolute().inset_0();
        if self.playback.read(cx).is_uncropped() {
            return over;
        }
        self.type_if_shown(window, cx);
        let parts = match (self.drawing, self.pinned(cx)) {
            (Some(tool), _) => self.paper(tool, cx),
            (None, Some(pinned)) => Vec::from_iter(self.zoom_place(&pinned, window, cx)),
            (None, None) => self.placed_parts(window, cx),
        };
        if self.held.is_none() {
            return over.children(parts);
        }
        let drags = follow_a_drag(cx.entity(), Self::dragged, Self::released);
        over.children(parts).child(drags)
    }
}
