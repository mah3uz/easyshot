use super::StudioWindow;
use crate::frame::Frames;
use crate::keys::{CHOICE, Command, Run};
use crate::playback::{Playback, PlaybackEvent, SPEEDS, SoundState};
use crate::strings::fl;
use crate::timeline::Timeline;
use es_model::studio::Ticks;
use es_ui::a11y::{Accessible, Range, Role};
use es_ui::components::tooltip::with_key;
use es_ui::components::{BarSlider, EditorButton, IconButton, Segment, Segmented};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::Typeset;
use gpui::{
    Bounds, Context, CursorStyle, DispatchPhase, Div, Entity, FocusHandle, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Render, Styled, Subscription, WeakEntity, Window, canvas, div, prelude::FluentBuilder, px,
    relative,
};

const ROW: Pixels = px(44.);
const BAR: Pixels = px(20.);
pub const TRANSPORT_HEIGHT: Pixels = px(64.);
const TRACK: Pixels = px(4.);
const KNOB: Pixels = px(12.);
const PADDING: Pixels = px(16.);

pub struct Transport {
    studio: WeakEntity<StudioWindow>,
    playback: Entity<Playback>,
    timeline: Entity<Timeline>,
    frames: Entity<Frames>,
    timeline_open: bool,
    track: Bounds<Pixels>,
    is_dragged: bool,
    bar_focus: FocusHandle,
    _subscriptions: [Subscription; 3],
}

pub fn clock(time: Ticks) -> String {
    let hundredths = time.0.max(0) * 100 / Ticks::PER_SECOND;
    let (seconds, rest) = (hundredths / 100, hundredths % 100);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}.{rest:02}")
    } else {
        format!("{minutes:02}:{seconds:02}.{rest:02}")
    }
}

impl Transport {
    pub(super) fn new(
        studio: WeakEntity<StudioWindow>,
        playback: Entity<Playback>,
        timeline: Entity<Timeline>,
        frames: Entity<Frames>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.subscribe(&playback, |_, _, _: &PlaybackEvent, cx| cx.notify()),
            cx.observe(&timeline, |_, _, cx| cx.notify()),
            cx.observe(&frames, |_, _, cx| cx.notify()),
        ];
        Transport {
            studio,
            playback,
            timeline,
            frames,
            timeline_open: true,
            track: Bounds::default(),
            is_dragged: false,
            bar_focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn set_timeline_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.timeline_open = open;
        cx.notify();
    }

    pub fn track(&self) -> Bounds<Pixels> {
        self.track
    }

    fn frame_at(&self, x: Pixels, cx: &Context<Self>) -> i64 {
        let along = f64::from((x - self.track.left()) / self.track.size.width.max(px(1.)));
        let last = (self.playback.read(cx).frames() - 1).max(0);
        (along.clamp(0., 1.) * last as f64).round() as i64
    }

    fn drag_to(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let frame = self.frame_at(x, cx);
        self.is_dragged = true;
        self.playback.update(cx, |p, cx| p.drag_to(frame, cx));
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.is_dragged = false;
        self.playback.update(cx, |p, cx| p.end_drag(cx));
    }

    fn button(
        &self,
        id: &'static str,
        icon: IconName,
        label: String,
        command: Command,
        cx: &Context<Self>,
    ) -> IconButton {
        let studio = self.studio.clone();
        let help = with_key(label.clone(), &Run(command), cx);
        IconButton::new(id, icon, label)
            .help(help)
            .size(px(32.), px(18.))
            .disabled(!self.playback.read(cx).has_video())
            .on_click(move |_, window, cx| {
                let _ = studio.update(cx, |studio, cx| studio.run(command, window, cx));
            })
    }

    fn buttons(&self, cx: &Context<Self>) -> impl IntoElement {
        let (icon, label) = if self.playback.read(cx).is_playing() {
            (IconName::CirclePause, fl!("studio-pause"))
        } else {
            (IconName::CirclePlay, fl!("studio-play"))
        };
        let play = self.button("play", icon, label, Command::PlayOrPause, cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .child(self.button(
                "start",
                IconName::SkipBack,
                fl!("studio-start"),
                Command::Start,
                cx,
            ))
            .child(self.button(
                "previous-frame",
                IconName::ChevronLeft,
                fl!("studio-previous-frame"),
                Command::PreviousFrame,
                cx,
            ))
            .child(play.size(px(36.), px(26.)))
            .child(self.button(
                "next-frame",
                IconName::ChevronRight,
                fl!("studio-next-frame"),
                Command::NextFrame,
                cx,
            ))
            .child(self.button(
                "end",
                IconName::SkipForward,
                fl!("studio-end"),
                Command::End,
                cx,
            ))
    }

    fn time(&self, cx: &Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let playback = self.playback.read(cx);
        let (at, length) = (clock(playback.time(cx)), clock(playback.length(cx)));
        let sound = match playback.sound() {
            _ if !playback.has_video() => None,
            SoundState::Preparing(0) => Some(fl!("studio-sound-preparing")),
            SoundState::Preparing(percent) => {
                Some(fl!("studio-sound-percent", percent = (*percent)))
            }
            SoundState::Ready | SoundState::Failed(_) => None,
        };
        let refused = self.timeline.read(cx).refused().cloned();
        let is_refused = refused.is_some();
        let frames = self.frames.read(cx);
        let said = frames.said().filter(|_| !is_refused).cloned();
        let is_saying = said.is_some();
        let cover = frames.on_cover(cx).then(|| fl!("studio-cover-mark"));
        let label = fl!("studio-time-a11y", at = at.clone(), length = length.clone());
        div()
            .flex()
            .items_center()
            .gap(px(14.))
            .typeset(t.type_scale.value)
            .child(
                div()
                    .id("time")
                    .accessible(Role::Label, label)
                    .flex()
                    .flex_none()
                    .gap(px(4.))
                    .child(div().text_color(t.text).child(at))
                    .child(
                        div()
                            .text_color(t.text_secondary)
                            .child(fl!("studio-time-length", length = length)),
                    ),
            )
            .children(cover.map(|words| {
                div()
                    .id("cover-mark")
                    .accessible(Role::Status, words.clone())
                    .flex_none()
                    .text_color(t.accent)
                    .child(words)
            }))
            .children(said.map(|words| {
                div()
                    .id("frame-said")
                    .accessible(Role::Status, words.clone())
                    .truncate()
                    .text_color(t.text)
                    .child(words)
            }))
            .children(refused.map(|words| {
                div()
                    .id("refused")
                    .accessible(Role::Alert, words.clone())
                    .truncate()
                    .text_color(t.text)
                    .child(words)
            }))
            .children(sound.filter(|_| !is_refused && !is_saying).map(|words| {
                div()
                    .id("sound-state")
                    .accessible(Role::Status, words.clone())
                    .truncate()
                    .text_color(t.text_secondary)
                    .child(words)
            }))
    }

    fn speed(&self, cx: &Context<Self>) -> impl IntoElement {
        let chosen = self.playback.read(cx).speed();
        let playback = self.playback.clone();
        let studio = self.studio.clone();
        let segments = SPEEDS.map(|speed| Segment::text(fl!("studio-speed", times = speed)));
        let choice = Segmented::new("speed", fl!("studio-speed-a11y"), segments)
            .height(px(28.))
            .disabled(!self.playback.read(cx).has_video())
            .selected(SPEEDS.iter().position(|s| *s == chosen).unwrap_or(0))
            .on_select(move |i, window, cx| {
                playback.update(cx, |p, cx| p.set_speed(SPEEDS[i], cx));
                let _ = studio.update(cx, |studio, cx| studio.picked(window, cx));
            });
        div().w(px(120.)).key_context(CHOICE).child(choice)
    }

    fn zoom(&self, cx: &Context<Self>) -> impl IntoElement {
        let timeline = self.timeline.read(cx);
        let has_clips = timeline.has_clips();
        let snapping = self
            .button(
                "snapping",
                IconName::Magnet,
                fl!("studio-snapping"),
                Command::ToggleSnapping,
                cx,
            )
            .size(px(28.), px(16.))
            .switch(timeline.snaps())
            .disabled(!has_clips);
        let (level, is_fitted) = (timeline.zoom_level(), timeline.is_fitted());
        let timeline = self.timeline.clone();
        let slider = BarSlider::new("timeline-zoom", fl!("studio-timeline-zoom"), level)
            .disabled(!has_clips)
            .on_change(move |level, _, cx| {
                timeline.update(cx, |t, cx| t.set_zoom_level(level, cx));
            });
        let studio = self.studio.clone();
        let fit = EditorButton::new("timeline-fit")
            .label(fl!("studio-timeline-fit"))
            .accessible_label(fl!("studio-timeline-fit-a11y"))
            .tip(with_key(
                fl!("studio-timeline-fit-a11y"),
                &Run(Command::Fit),
                cx,
            ))
            .disabled(!has_clips || is_fitted)
            .on_click(move |_, window, cx| {
                let _ = studio.update(cx, |s, cx| s.run(Command::Fit, window, cx));
            });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .child(snapping)
            .child(div().w(px(88.)).key_context(CHOICE).child(slider))
            .child(fit)
    }

    fn timeline_toggle(&self, cx: &Context<Self>) -> IconButton {
        let studio = self.studio.clone();
        let label = if self.timeline_open {
            fl!("studio-timeline-hide")
        } else {
            fl!("studio-timeline-show")
        };
        let help = with_key(label.clone(), &Run(Command::ToggleTimeline), cx);
        IconButton::new("timeline-toggle", IconName::PanelBottom, label)
            .help(help)
            .size(px(28.), px(16.))
            .on_click(move |_, window, cx| {
                let _ = studio.update(cx, |s, cx| s.run(Command::ToggleTimeline, window, cx));
            })
    }

    fn position_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let playback = self.playback.read(cx);
        let (frame, last) = (playback.frame(), (playback.frames() - 1).max(0));
        let is_live = playback.has_video();
        let dragging = self.is_dragged;
        let along = if last > 0 {
            (frame as f64 / last as f64).clamp(0., 1.) as f32
        } else {
            0.
        };
        let range = Range {
            value: playback.time(cx).to_seconds(),
            min: 0.,
            max: playback.length(cx).to_seconds(),
            step: 1.,
        };
        let ring = self.bar_focus.is_focused(window) && window.last_input_was_keyboard();
        let this = cx.entity();
        let measured = this.clone();
        let drags = canvas(
            move |bounds, _, cx| measured.update(cx, |this, _| this.track = bounds),
            move |_, (), window, _| {
                if !dragging {
                    return;
                }
                let moving = this.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moving.update(cx, |this, cx| {
                            if e.pressed_button == Some(MouseButton::Left) {
                                this.drag_to(e.position.x, cx);
                            } else {
                                this.end_drag(cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                        this.update(cx, |this, cx| {
                            this.drag_to(e.position.x, cx);
                            this.end_drag(cx);
                        });
                    }
                });
            },
        );
        div()
            .id("position")
            .accessible(Role::Slider, fl!("studio-position-a11y"))
            .range(range)
            .h(BAR)
            .mx(PADDING)
            .flex()
            .items_center()
            .when(is_live, |d| {
                d.track_focus(&self.bar_focus)
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            this.drag_to(e.position.x, cx);
                        }),
                    )
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(TRACK)
                    .rounded_full()
                    .bg(t.track)
                    .child(drags.absolute().size_full())
                    .when(is_live, |d| {
                        d.child(
                            div()
                                .h_full()
                                .w(relative(along))
                                .rounded_full()
                                .bg(t.accent),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(relative(along))
                                .top((TRACK - KNOB) / 2.)
                                .ml(-KNOB / 2.)
                                .size(KNOB)
                                .rounded_full()
                                .bg(t.accent)
                                .when(ring, |d| {
                                    d.border(t.metrics.focus_ring).border_color(t.text)
                                }),
                        )
                    }),
            )
    }
}

fn side() -> Div {
    div()
        .flex()
        .flex_1()
        .flex_basis(px(0.))
        .min_w_0()
        .items_center()
}

impl Render for Transport {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        div()
            .id("transport")
            .accessible(Role::Toolbar, fl!("studio-transport-a11y"))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.window)
            .border_t(t.metrics.hairline)
            .border_color(t.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(ROW)
                    .px(PADDING)
                    .child(side().child(self.time(cx)))
                    .child(self.buttons(cx))
                    .child(
                        side()
                            .justify_end()
                            .gap(px(8.))
                            .when(self.timeline_open, |d| d.child(self.zoom(cx)))
                            .child(self.speed(cx))
                            .child(self.frames.clone())
                            .child(self.timeline_toggle(cx)),
                    ),
            )
            .child(self.position_bar(window, cx))
    }
}
