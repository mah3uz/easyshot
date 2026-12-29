use super::canvas::Canvas;
use super::pin::{LINE, follow_a_drag};
use super::placed::{Grip, Lines, SNAP, axes, lines};
use super::placed_frame::{outline, snap_lines};
use crate::keys::PLACED;
use crate::playback::Playback;
use crate::strings::fl;
use crate::{State, StudioEvent, StudioSession};
use es_anno::crop::{AspectPreset, CropDrag, CropState, CropTarget};
use es_engine::player::Shown;
use es_geom::{Point, Rect, Size};
use es_model::studio::{EditDocument, UnitRect};
use es_studio::TimeMap;
use es_studio::ops::{Batch, CropSet, Op};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::crop_frame;
use es_ui::convert::bounds;
use es_ui::theme::tokens;
use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Render,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div,
    prelude::FluentBuilder, px,
};
use std::sync::Arc;

const KEY_STEP: f64 = 1.;
const LONG_KEY_STEP: f64 = 10.;
const RING: Pixels = px(-10.);

struct Drag {
    drag: CropDrag,
    /// Where the pointer alone would have it, so that a snap lets go again.
    free: CropState,
    start: CropState,
}

pub struct Cropping {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    canvas: Entity<Canvas>,
    focus: FocusHandle,
    state: Option<CropState>,
    start: Rect,
    drag: Option<Drag>,
    lines: Lines,
    over: Option<CropTarget>,
    /// The picture from before, over which the frame would be in the wrong place.
    before: Option<Arc<Shown>>,
    _subscriptions: [Subscription; 3],
}

fn size_of(document: &EditDocument) -> Option<Size> {
    let first = document.sources.first()?;
    let has_clips = !document.clips.is_empty();
    has_clips.then(|| Size::new(first.width.into(), first.height.into()))
}

fn in_pixels(part: UnitRect, size: Size) -> Rect {
    let (x, y) = (part.x * size.width, part.y * size.height);
    Rect::new(x, y, x + part.w * size.width, y + part.h * size.height)
}

fn part_of(state: &CropState) -> Option<UnitRect> {
    let (size, kept) = (state.image_size(), state.pixel_region());
    let part = UnitRect {
        x: f64::from(kept.x) / size.width,
        y: f64::from(kept.y) / size.height,
        w: f64::from(kept.width) / size.width,
        h: f64::from(kept.height) / size.height,
    };
    (part != UnitRect::FULL).then_some(part)
}

fn fitted(picture: Rect, ratio: f64) -> Rect {
    let width = picture.width().min(picture.height() * ratio);
    Rect::from_center_size(picture.center(), (width, width / ratio))
}

fn grip(target: CropTarget) -> Grip {
    let CropTarget::Handle(handle) = target else {
        return Grip::INSIDE;
    };
    let at = handle.unit_point();
    let side = |along: f64| (along * 2. - 1.) as i8;
    Grip(side(at.x), side(at.y))
}

fn snapped(free: &CropState, target: CropTarget, within: [f64; 2]) -> (CropState, Lines) {
    let (grip, size) = (grip(target), free.image_size());
    let held = |side: i8| side != 0 || grip == Grip::INSIDE;
    let [x, y] = axes(free.rect(), size, grip);
    let dx = x.snap(within[0]).filter(|_| held(grip.0));
    let dy = y.snap(within[1]).filter(|_| held(grip.1));
    let mut state = free.clone();
    match target {
        CropTarget::Move => state.move_by((dx.unwrap_or(0.), dy.unwrap_or(0.)).into()),
        CropTarget::Handle(handle) => {
            let from = handle.on(free.rect());
            let ratio = free.aspect().ratio(size).filter(|_| handle.is_corner());
            let by = match ratio {
                None => (dx.unwrap_or(0.), dy.unwrap_or(0.)),
                Some(ratio) => {
                    let ratio = ratio * f64::from(grip.0 * grip.1);
                    let far = |by: f64, within: f64| (by / within).abs();
                    match (dx, dy) {
                        (Some(x), Some(y)) if far(y, within[1]) < far(x, within[0]) => {
                            (y * ratio, y)
                        }
                        (Some(x), _) => (x, x / ratio),
                        (None, Some(y)) => (y * ratio, y),
                        (None, None) => (0., 0.),
                    }
                }
            };
            state.resize(handle, Point::new(from.x + by.0, from.y + by.1), false);
        }
    }
    let lines = lines(&axes(state.rect(), size, grip), grip);
    (state, lines)
}

impl Cropping {
    pub(super) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        canvas: Entity<Canvas>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| match event {
                StudioEvent::DocumentChanged(_) | StudioEvent::StateChanged => this.follow(cx),
                _ => {}
            }),
            cx.observe(&playback, |this, _, cx| this.redraw(cx)),
            cx.observe(&canvas, |this, _, cx| this.redraw(cx)),
        ];
        Cropping {
            session,
            playback,
            canvas,
            focus: cx.focus_handle().tab_stop(true),
            state: None,
            start: Rect::ZERO,
            drag: None,
            lines: Lines::default(),
            over: None,
            before: None,
            _subscriptions: subscriptions,
        }
    }

    fn redraw(&self, cx: &mut Context<Self>) {
        if self.is_cropping() {
            cx.notify();
        }
    }

    pub fn is_cropping(&self) -> bool {
        self.state.is_some()
    }

    pub fn state(&self) -> Option<&CropState> {
        self.state.as_ref()
    }

    pub fn snapped_to(&self) -> Lines {
        self.lines
    }

    pub(super) fn has_focus(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    pub(super) fn can_begin(&self, cx: &App) -> bool {
        let session = self.session.read(cx);
        let document = session.document();
        *session.state() == State::Ready && document.is_some_and(|doc| size_of(doc).is_some())
    }

    pub(super) fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_cropping() || !self.can_begin(cx) {
            return;
        }
        let Some(document) = self.session.read(cx).document().cloned() else {
            return;
        };
        let Some(size) = size_of(&document) else {
            return;
        };
        let part = document.crop.unwrap_or(UnitRect::FULL);
        let state = CropState::kept(size, in_pixels(part, size));
        self.start = state.rect();
        self.state = Some(state);
        self.before = self.playback.read(cx).shown().cloned();
        self.playback.update(cx, |p, cx| p.show_uncropped(true, cx));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.state = None;
        self.drag = None;
        self.lines = Lines::default();
        self.over = None;
        self.before = None;
        self.playback
            .update(cx, |p, cx| p.show_uncropped(false, cx));
        cx.notify();
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.is_cropping() {
            self.leave(cx);
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some(drag) => {
                self.state = Some(drag.start);
                self.lines = Lines::default();
                cx.notify();
            }
            None => self.cancel(cx),
        }
    }

    pub fn done(&mut self, cx: &mut Context<Self>) {
        let Some(state) = &self.state else {
            return;
        };
        if state.rect() != self.start {
            let rect = part_of(state);
            let label = match rect {
                Some(_) => fl!("studio-step-crop"),
                None => fl!("studio-step-no-crop"),
            };
            let batch = Batch {
                label: Some(label),
                ..Batch::new([Op::from(CropSet { rect })])
            };
            if let Err(error) = self.session.update(cx, |s, cx| s.apply(&batch, cx)) {
                tracing::warn!(%error, "the video was not cropped");
                return;
            }
        }
        self.leave(cx);
    }

    pub(crate) fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut CropState)) {
        if let Some(state) = &mut self.state {
            change(state);
            self.drag = None;
            self.lines = Lines::default();
            cx.notify();
        }
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.change(cx, CropState::reset);
    }

    pub fn set_aspect(&mut self, aspect: AspectPreset, cx: &mut Context<Self>) {
        self.change(cx, |state| state.set_aspect(aspect));
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(state) = &mut self.state else {
            return;
        };
        let session = self.session.read(cx);
        let size = session.document().and_then(|doc| size_of(doc));
        let Some(size) = size.filter(|_| *session.state() == State::Ready) else {
            return self.leave(cx);
        };
        let old = state.image_size();
        if size != old {
            let (x, y) = (size.width / old.width, size.height / old.height);
            let scaled = |r: Rect| Rect::new(r.x0 * x, r.y0 * y, r.x1 * x, r.y1 * y);
            let aspect = state.aspect();
            self.start = scaled(self.start);
            *state = CropState::kept(size, scaled(state.rect()));
            if aspect.locks_aspect() {
                state.set_aspect(aspect);
            }
            self.drag = None;
            cx.notify();
        }
    }

    fn video(&self, cx: &App) -> Option<Rect> {
        let shown = self.playback.read(cx).shown()?;
        if self.before.as_ref().is_some_and(|b| Arc::ptr_eq(b, shown)) {
            return None;
        }
        let at = self.canvas.read(cx).place()?;
        let end = at.bottom_right();
        let picture = Rect::new(
            at.origin.x.into(),
            at.origin.y.into(),
            end.x.into(),
            end.y.into(),
        );
        let document = self.session.read(cx).document()?;
        let (_, now) = TimeMap::new(document).source_at(shown.frame)?;
        let source = document.source(now.source)?;
        let ratio = f64::from(source.width) / f64::from(source.height);
        Some(fitted(picture, ratio))
    }

    fn on_screen(&self, video: Rect) -> Option<Rect> {
        let state = self.state.as_ref()?;
        let (size, r) = (state.image_size(), state.rect());
        let x = |x: f64| video.x0 + x / size.width * video.width();
        let y = |y: f64| video.y0 + y / size.height * video.height();
        Some(Rect::new(x(r.x0), y(r.y0), x(r.x1), y(r.y1)))
    }

    pub fn frame(&self, cx: &App) -> Option<Bounds<Pixels>> {
        self.on_screen(self.video(cx)?).map(bounds)
    }

    fn target_at(&self, at: gpui::Point<Pixels>, cx: &App) -> Option<CropTarget> {
        let crop = self.on_screen(self.video(cx)?)?;
        let at = Point::new(at.x.into(), at.y.into());
        crop_frame::hit(crop, self.state.as_ref()?.aspect(), at)
    }

    fn in_video(&self, at: gpui::Point<Pixels>, video: Rect, size: Size) -> Point {
        Point::new(
            (f64::from(at.x) - video.x0) / video.width() * size.width,
            (f64::from(at.y) - video.y0) / video.height() * size.height,
        )
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        let target = self.target_at(event.position, cx);
        if let (Some(state), Some(video), Some(target)) = (&self.state, self.video(cx), target) {
            let at = self.in_video(event.position, video, state.image_size());
            self.drag = Some(Drag {
                drag: CropDrag::new(state, target, at),
                free: state.clone(),
                start: state.clone(),
            });
            cx.notify();
        }
    }

    fn hover(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let over = self.target_at(at, cx);
        if self.over != over {
            self.over = over;
            cx.notify();
        }
    }

    fn dragged(&mut self, to: gpui::Point<Pixels>, keys: Modifiers, cx: &mut Context<Self>) {
        let Some(video) = self.video(cx) else {
            return;
        };
        let Some(size) = self.state.as_ref().map(CropState::image_size) else {
            return;
        };
        let to = self.in_video(to, video, size);
        let Some(Drag { drag, free, .. }) = &mut self.drag else {
            return;
        };
        let from_center = keys.alt || (keys.control && keys.shift);
        drag.drag_to(free, to, from_center);
        let within = [
            SNAP / video.width() * size.width,
            SNAP / video.height() * size.height,
        ];
        let (state, lines) = match from_center {
            true => (free.clone(), Lines::default()),
            false => snapped(free, drag.target(), within),
        };
        (self.state, self.lines) = (Some(state), lines);
        cx.notify();
    }

    fn released(&mut self, _: Modifiers, cx: &mut Context<Self>) {
        self.drag = None;
        self.lines = Lines::default();
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let by = match event.keystroke.key.as_str() {
            "left" => (-1., 0.),
            "right" => (1., 0.),
            "up" => (0., -1.),
            "down" => (0., 1.),
            _ => return,
        };
        let step = match event.keystroke.modifiers.shift {
            true => LONG_KEY_STEP,
            false => KEY_STEP,
        };
        self.change(cx, |state| {
            state.move_by((by.0 * step, by.1 * step).into());
        });
        cx.stop_propagation();
    }
}

impl Cropping {
    /// Drawn from the start, before there is a picture for the frame, or it would lose the focus.
    fn keys(&self, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("crop-frame")
            .absolute()
            .key_context(PLACED)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e, _, cx| this.on_key(e, cx)))
    }
}

impl Render for Cropping {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = div().id("cropping").absolute().inset_0();
        if !self.is_cropping() {
            return all;
        }
        let Some((video, crop)) = self.video(cx).and_then(|v| Some((v, self.on_screen(v)?))) else {
            return all.child(self.keys(cx));
        };
        let Some(state) = &self.state else {
            return all;
        };
        self.before = None;
        let t = tokens(cx).clone();
        let shapes = crop_frame::shapes(video, crop, state.aspect());
        let painted = canvas(
            |_, _, _| {},
            move |_, (), window, _| crop_frame::paint(&shapes, Default::default(), window),
        );
        let kept = state.pixel_region();
        let value = fl!(
            "studio-crop-value",
            width = kept.width,
            height = kept.height,
            across = kept.x,
            down = kept.y
        );
        let pane = self.canvas.read(cx);
        let (frame, picture) = (pane.in_pane(bounds(crop)), pane.in_pane(bounds(video)));
        let ring = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let held = self.drag.as_ref().map(|drag| drag.drag.target());
        let frame = self
            .keys(cx)
            .left(frame.origin.x)
            .top(frame.origin.y)
            .w(frame.size.width)
            .h(frame.size.height)
            .accessible(Role::Slider, fl!("studio-crop-frame-a11y"))
            .aria_value(value)
            .aria_description(fl!("studio-placed-keys"))
            .when(ring, |d| d.child(outline(RING, LINE, &t)));
        let drags = held.map(|_| follow_a_drag(cx.entity(), Self::dragged, Self::released));
        all.cursor(crop_frame::cursor(held.or(self.over), held.is_some()))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                this.hover(e.position, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e, window, cx| this.press(e, window, cx)),
            )
            .child(painted.absolute().inset_0())
            .children(snap_lines(picture, state.image_size(), self.lines, &t))
            .child(frame)
            .children(drags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_anno::crop::CropHandle;

    const HD: Size = Size::new(1920., 1080.);

    fn kept(rect: [f64; 4], aspect: AspectPreset) -> CropState {
        let [x0, y0, x1, y1] = rect;
        let mut state = CropState::kept(HD, Rect::new(x0, y0, x1, y1));
        state.set_aspect(aspect);
        state
    }

    fn whole(state: &CropState) -> [i64; 4] {
        let r = state.rect();
        [r.x0, r.y0, r.x1, r.y1].map(|v| v.round() as i64)
    }

    #[test]
    fn a_crop_snaps_to_the_middle_and_the_edges() {
        let near = kept([565., 6., 1365., 506.], AspectPreset::Freeform);
        let (state, lines) = snapped(&near, CropTarget::Move, [10.; 2]);
        assert_eq!(whole(&state), [560, 0, 1360, 500]);
        assert_eq!(lines, [Some(960.), Some(0.)]);
        let right = CropTarget::Handle(CropHandle::Right);
        let (state, lines) = snapped(&near, right, [10.; 2]);
        assert_eq!(whole(&state), [565, 6, 1365, 506], "only its own edge");
        assert_eq!(lines, [None, None]);
    }

    #[test]
    fn a_crop_corner_that_snaps_keeps_the_chosen_shape() {
        for (handle, rect, wanted, line) in [
            (
                CropHandle::BottomRight,
                [100., 100., 955., 580.9375],
                [100, 100, 960, 584],
                [Some(960.), None],
            ),
            (
                CropHandle::TopRight,
                [100., 545., 960. - 200., 916.25],
                [100, 540, 769, 916],
                [None, Some(540.)],
            ),
        ] {
            let near = kept(rect, AspectPreset::Landscape16x9);
            let (state, lines) = snapped(&near, CropTarget::Handle(handle), [10.; 2]);
            assert_eq!((whole(&state), lines), (wanted, line), "{handle:?}");
            let r = state.rect();
            assert!((r.width() / r.height() - 16. / 9.).abs() < 1e-9);
        }
    }

    #[test]
    fn all_of_the_video_is_no_crop() {
        assert_eq!(part_of(&CropState::new(HD)), None);
        let half = kept([0., 0., 960., 1080.], AspectPreset::Freeform);
        let half = part_of(&half).map(|part| [part.x, part.y, part.w, part.h]);
        assert_eq!(half, Some([0., 0., 0.5, 1.]));
    }
}
