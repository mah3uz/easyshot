mod agent;
mod canvas;
mod close;
mod cropping;
mod draw;
mod drawing;
mod panes;
mod parts;
mod pin;
mod placed;
mod placed_frame;
mod shot;
mod states;
mod toolbar;
mod transport;
mod typing;
mod zoom_place;

pub use agent::{AGENT_LINE, AgentRefused};
pub use canvas::{Canvas, CanvasEvent};
pub use close::Answer;
pub use cropping::Cropping;
pub use panes::Place;
pub use pin::Pin;
pub(crate) use shot::{SHORT_SIDE, part_at, part_seen, text_scale};
pub use states::Fix;
pub use toolbar::Toolbar;
pub use transport::{Transport, clock};

use crate::export::Export;
use crate::frame::Frames;
use crate::inspector::Inspector;
use crate::keys::{CONTEXT, Command, Run};
use crate::playback::{Playback, PlaybackEvent};
use crate::sources::Sources;
use crate::strings::fl;
use crate::timeline::{CaptionsWanted, SettingsWanted, Timeline, TypingWanted};
use crate::{StudioEvent, StudioSession};
use close::Asking;
use es_engine::player::Output;
use es_model::studio::MaskEffect;
use es_store::Paths;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{DotGridBackground, focus_ring};
use es_ui::theme::{UI_FONT, tokens};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Render, SharedString, Size, StyleRefinement, Styled,
    Subscription, Task, Window, div, prelude::FluentBuilder, px, size,
};
use panes::Pane;
pub use parts::Part;
use parts::Parts;
use std::path::PathBuf;
use transport::TRANSPORT_HEIGHT;

pub const TITLE_BAR_HEIGHT: Pixels = px(38.);
pub const MIN_SIZE: Size<Pixels> = size(px(1100.), px(720.));

pub struct StudioWindow {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    canvas: Entity<Canvas>,
    pin: Entity<Pin>,
    cropping: Entity<Cropping>,
    toolbar: Entity<Toolbar>,
    transport: Entity<Transport>,
    timeline_view: Entity<Timeline>,
    inspector_view: Entity<Inspector>,
    export: Entity<Export>,
    frames: Entity<Frames>,
    sources: Entity<Sources>,
    focus: FocusHandle,
    inspector: Pane,
    timeline: Pane,
    parts: Parts,
    /// Chosen by dragging the timeline's edge; until then it is a share of the window.
    timeline_height: Option<Pixels>,
    resizing: bool,
    problem: Option<SharedString>,
    made_from: states::MadeFrom,
    agent_line: Option<Task<()>>,
    is_pressed: bool,
    asking: Option<Asking>,
    /// Commands wait while the player ends, so that no edit arrives after the last save.
    closing: bool,
    pub(crate) held: Option<Command>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for StudioWindow {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StudioWindow {
    pub fn open(
        dir: PathBuf,
        paths: Paths,
        output: Output,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let session = cx.new(|cx| StudioSession::open(dir, paths.clone(), cx));
        let canvas = cx.new(|_| Canvas::default());
        let playback = cx.new(|cx| Playback::new(session.clone(), canvas.clone(), output, cx));
        let cropping = cx.new(|cx| {
            let (session, playback) = (session.clone(), playback.clone());
            Cropping::new(session, playback, canvas.clone(), cx)
        });
        let this = cx.weak_entity();
        let timeline = cx.new(|cx| {
            let (session, playback) = (session.clone(), playback.clone());
            Timeline::new(session, playback, paths.clone(), cx)
        });
        let pin = cx.new(|cx| {
            let (session, playback) = (session.clone(), playback.clone());
            let (canvas, timeline) = (canvas.clone(), timeline.clone());
            Pin::new(session, playback, canvas, timeline, window, cx)
        });
        let inspector = cx.new(|cx| {
            let (session, playback) = (session.clone(), playback.clone());
            Inspector::new(
                session,
                playback,
                timeline.clone(),
                cropping.clone(),
                paths.clone(),
                window,
                cx,
            )
        });
        let export = cx.new(|cx| Export::new(this.clone(), session.clone(), paths, cx));
        let toolbar = cx.new(|cx| {
            let (session, playback) = (session.clone(), playback.clone());
            let (timeline, export) = (timeline.clone(), export.clone());
            let cropping = cropping.clone();
            Toolbar::new(
                this.clone(),
                session,
                playback,
                timeline,
                cropping,
                export,
                cx,
            )
        });
        let sources = cx.new(|cx| {
            let (session, playback) = (session.clone(), playback.clone());
            let (timeline, inspector) = (timeline.clone(), inspector.clone());
            let canvas = canvas.clone();
            Sources::new(session, playback, canvas, timeline, inspector, window, cx)
        });
        let focus = cx.focus_handle();
        let frames = cx.new(|cx| Frames::new(session.clone(), playback.clone(), focus.clone(), cx));
        let transport = cx.new(|cx| {
            let (playback, timeline) = (playback.clone(), timeline.clone());
            Transport::new(this.clone(), playback, timeline, frames.clone(), cx)
        });
        window.focus(&focus, cx);
        window.set_window_title(&fl!(
            "studio-window-title",
            name = session.read(cx).name().to_string()
        ));
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.close(window, cx)).is_err()
        });
        let subscriptions = vec![
            cx.subscribe(&session, |this, _, event: &StudioEvent, cx| {
                match event {
                    StudioEvent::Problem(problem) => this.problem = Some(problem.clone()),
                    StudioEvent::SaveStateChanged | StudioEvent::StateChanged => {
                        this.problem = None;
                    }
                    StudioEvent::DocumentChanged(_) => this.made_from.said(),
                    StudioEvent::SelectionChanged => {}
                }
                cx.notify();
            }),
            cx.subscribe(&playback, |_, _, event: &PlaybackEvent, cx| {
                if *event == PlaybackEvent::Changed {
                    cx.notify();
                }
            }),
            cx.observe(&cropping, |this, cropping, cx| {
                let waits = cropping.read(cx).is_cropping();
                this.export
                    .update(cx, |e, cx| e.wait_for_the_crop(waits, cx));
            }),
            cx.observe(&sources, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &timeline,
                window,
                |this, _, wanted: &SettingsWanted, window, cx| {
                    this.open_inspector(window, cx);
                    this.inspector_view
                        .update(cx, |i, cx| i.show_settings(wanted, cx));
                },
            ),
            cx.subscribe(&timeline, |this, _, wanted: &TypingWanted, cx| {
                this.playback.update(cx, |p, cx| p.pause(cx));
                this.pin.update(cx, |pin, cx| pin.type_soon(wanted, cx));
            }),
            cx.subscribe_in(
                &timeline,
                window,
                |this, _, wanted: &CaptionsWanted, window, cx| {
                    this.open_inspector(window, cx);
                    this.inspector_view
                        .update(cx, |i, cx| i.do_for_captions(wanted, window, cx));
                },
            ),
            cx.observe_keystrokes(|this, event, window, cx| this.after_tab(event, window, cx)),
            cx.on_focus_lost(window, |this, window, cx| {
                // The panel and its share popover have the focus a frame before they are drawn.
                let export = this.export.read(cx);
                if !export.has_focus(window) && !export.is_sharing() {
                    window.focus(&this.focus, cx);
                }
            }),
        ];
        let mut this = StudioWindow {
            session,
            playback,
            canvas,
            pin,
            cropping,
            toolbar,
            transport,
            timeline_view: timeline.clone(),
            inspector_view: inspector.clone(),
            export,
            frames,
            sources,
            focus,
            inspector: Pane::new(false, cx),
            timeline: Pane::new(true, cx),
            parts: Parts::new(timeline.read(cx).clips_focus(), cx),
            timeline_height: None,
            resizing: false,
            problem: None,
            made_from: Default::default(),
            agent_line: None,
            is_pressed: false,
            asking: None,
            closing: false,
            held: None,
            _subscriptions: subscriptions,
        };
        this.fill(Place::Timeline, timeline, cx);
        this.fill(Place::Inspector, inspector, cx);
        this
    }

    fn open_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open(Place::Inspector) {
            self.toggle(Place::Inspector, window, cx);
        }
    }

    pub fn session(&self) -> &Entity<StudioSession> {
        &self.session
    }

    pub fn playback(&self) -> &Entity<Playback> {
        &self.playback
    }

    pub fn canvas(&self) -> &Entity<Canvas> {
        &self.canvas
    }

    pub fn pin(&self) -> &Entity<Pin> {
        &self.pin
    }

    pub fn cropping(&self) -> &Entity<Cropping> {
        &self.cropping
    }

    pub fn transport(&self) -> &Entity<Transport> {
        &self.transport
    }

    pub fn timeline(&self) -> &Entity<Timeline> {
        &self.timeline_view
    }

    pub fn inspector(&self) -> &Entity<Inspector> {
        &self.inspector_view
    }

    pub fn export(&self) -> &Entity<Export> {
        &self.export
    }

    pub fn frames(&self) -> &Entity<Frames> {
        &self.frames
    }

    pub fn sources(&self) -> &Entity<Sources> {
        &self.sources
    }

    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        let is_cropping = self.cropping.read(cx).is_cropping();
        if is_cropping && command.waits_for_the_crop() {
            return;
        }
        let playback = self.playback.clone();
        let timeline = self.timeline_view.clone();
        match command {
            Command::PlayOrPause => playback.update(cx, |p, cx| p.play_or_pause(cx)),
            Command::Pause => playback.update(cx, |p, cx| p.pause(cx)),
            Command::PlayFaster => playback.update(cx, |p, cx| p.play_faster(cx)),
            Command::BackFive => playback.update(cx, |p, cx| p.skip(-5, cx)),
            Command::BackOne => playback.update(cx, |p, cx| p.skip(-1, cx)),
            Command::ForwardOne => playback.update(cx, |p, cx| p.skip(1, cx)),
            Command::PreviousFrame => playback.update(cx, |p, cx| p.step(-1, cx)),
            Command::NextFrame => playback.update(cx, |p, cx| p.step(1, cx)),
            Command::Start => playback.update(cx, |p, cx| p.go_to_start(cx)),
            Command::End => playback.update(cx, |p, cx| p.go_to_end(cx)),
            Command::Undo => {
                self.session.update(cx, |s, cx| s.undo(cx));
            }
            Command::Redo => {
                self.session.update(cx, |s, cx| s.redo(cx));
            }
            Command::Save => self.session.update(cx, |s, cx| s.save_now(cx)),
            Command::ToggleInspector => self.toggle(Place::Inspector, window, cx),
            Command::ToggleTimeline => self.toggle(Place::Timeline, window, cx),
            Command::NextStop | Command::PreviousStop => {
                self.go_to_track(command, window, cx);
            }
            Command::NextPart => self.go_to_part(1, window, cx),
            Command::PreviousPart => self.go_to_part(-1, window, cx),
            Command::Close => self.close(window, cx),
            Command::CopyFrame => self.frames.update(cx, |f, cx| f.copy(cx)),
            Command::Export => self.export.update(cx, |e, cx| e.toggle(window, cx)),
            Command::StartExport => self.export.update(cx, |e, cx| e.start(cx)),
            Command::StepBack if self.export.read(cx).is_open() => {
                self.export.update(cx, |e, cx| e.close(cx));
            }
            Command::StepBack if is_cropping => {
                self.cropping.update(cx, |c, cx| c.step_back(cx));
            }
            Command::StepBack if self.pin.update(cx, |pin, cx| pin.step_back(cx)) => {}
            Command::StepBack if timeline.update(cx, |t, cx| t.cancel(window, cx)) => {}
            Command::StepBack if self.leave_review(window, cx) => {}
            Command::StepBack => timeline.update(cx, |t, cx| t.step_back(cx)),
            Command::Split => timeline.update(cx, |t, cx| t.split_here(cx)),
            Command::ToggleSplitTool => timeline.update(cx, |t, cx| t.toggle_split_tool(cx)),
            Command::DeleteClips => timeline.update(cx, |t, cx| t.delete(window, cx)),
            Command::SelectAll => timeline.update(cx, |t, cx| t.select_all(cx)),
            Command::ToggleSnapping => timeline.update(cx, |t, cx| t.toggle_snapping(cx)),
            Command::ZoomIn => timeline.update(cx, |t, cx| t.zoom(true, cx)),
            Command::ZoomOut => timeline.update(cx, |t, cx| t.zoom(false, cx)),
            Command::Fit => timeline.update(cx, |t, cx| t.fit(cx)),
            Command::NextClip => timeline.update(cx, |t, cx| t.go_to_clip(1, window, cx)),
            Command::PreviousClip => timeline.update(cx, |t, cx| t.go_to_clip(-1, window, cx)),
            Command::MoveClipEarlier => timeline.update(cx, |t, cx| t.move_focused(-1, window, cx)),
            Command::MoveClipLater => timeline.update(cx, |t, cx| t.move_focused(1, window, cx)),
            Command::RangeStart => timeline.update(cx, |t, cx| t.set_range_start(t.now(cx), cx)),
            Command::RangeEnd => timeline.update(cx, |t, cx| t.set_range_end(t.now(cx), cx)),
            Command::ClearRange => timeline.update(cx, |t, cx| t.clear_range(cx)),
            Command::Marker => {
                timeline.update(cx, |t, cx| t.add_or_name_marker(t.now(cx), window, cx))
            }
            Command::AddZoom => timeline.update(cx, |t, cx| t.add_zoom_here(window, cx)),
            Command::AddBlur => {
                timeline.update(cx, |t, cx| t.add_mask_here(MaskEffect::BLUR, window, cx))
            }
            Command::AddHighlight => timeline.update(cx, |t, cx| {
                t.add_mask_here(MaskEffect::HIGHLIGHT, window, cx)
            }),
            Command::AddMenu => self.open_add_menu(window, cx),
            Command::Duplicate => timeline.update(cx, |t, cx| t.duplicate_chosen(window, cx)),
            Command::Rename => self.rename(window, cx),
            Command::FindWords if self.is_open(Place::Inspector) => {
                self.inspector_view
                    .update(cx, |i, cx| i.find_words(window, cx));
            }
            Command::FindWords => {}
            Command::Crop => self.crop(window, cx),
            Command::PreviousEdit => timeline.update(cx, |t, cx| t.go_to_edit(false, cx)),
            Command::NextEdit => timeline.update(cx, |t, cx| t.go_to_edit(true, cx)),
            Command::ClipMenu => {
                timeline.update(cx, |t, cx| t.open_menu_with_a_key(window, cx));
            }
        }
    }

    fn open_add_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.read(cx).document().is_none() {
            return;
        }
        if !self.is_open(Place::Timeline) {
            self.toggle(Place::Timeline, window, cx);
        }
        self.timeline_view
            .update(cx, |t, cx| t.open_add_menu(window, cx));
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inspector = self.inspector_view.clone();
        if !inspector.update(cx, |i, cx| i.rename_the_look(window, cx)) {
            self.timeline_view
                .update(cx, |t, cx| t.rename_marker(window, cx));
        }
    }

    fn leave_review(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let has_focus = self.whole(Part::Panel).contains_focused(window, cx);
        self.is_open(Place::Inspector)
            && self
                .inspector_view
                .update(cx, |i, cx| i.step_back(has_focus, window, cx))
    }

    fn crop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cropping.update(cx, |cropping, cx| {
            if cropping.is_cropping() {
                cropping.cancel(cx);
            } else {
                cropping.begin(window, cx);
            }
        });
        if self.cropping.read(cx).is_cropping() && !self.is_open(Place::Inspector) {
            self.toggle(Place::Inspector, window, cx);
        }
    }

    fn enter(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_on_the_video = self.focus.is_focused(window)
            || self.whole(Part::Picture).is_focused(window)
            || self.cropping.read(cx).has_focus(window);
        let is_enter = event.keystroke.key == "enter" && !event.is_held;
        if is_enter && is_on_the_video && self.cropping.read(cx).is_cropping() {
            self.cropping.update(cx, |cropping, cx| cropping.done(cx));
            cx.stop_propagation();
        }
    }

    /// After a click on a segment the arrows belong to the video again.
    pub(crate) fn picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.last_input_was_keyboard() {
            window.focus(&self.focus, cx);
        }
    }
}

impl Render for StudioWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.remember_focus(window, cx);
        let t = tokens(cx).clone();
        let full_width = StyleRefinement::default().w_full().flex_none();
        let message = self.message(cx);
        let picture = self.whole(Part::Picture);
        let picture_ring = picture.is_focused(window) && window.last_input_was_keyboard();
        let workspace = self
            .part(Part::Picture, cx)
            .id("workspace")
            .accessible(Role::Group, fl!("studio-picture-a11y"))
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(t.workspace)
            .when(message.is_none(), |d| {
                d.child(DotGridBackground::new().size_full())
            })
            .child(self.canvas.clone())
            .child(self.pin.clone())
            .child(self.cropping.clone())
            .children(message)
            .child(self.sources.clone())
            .when(picture_ring, |d| d.child(focus_ring(&t, px(0.))));
        let stage = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(self.notice(cx))
            .child(workspace);
        let has_failed = self.has_failed(cx);
        let inspector = (!has_failed).then(|| self.inspector_pane(window, cx));
        let timeline = (!has_failed).then(|| self.timeline_pane(window, cx));
        let transport = (!has_failed).then(|| {
            let size = full_width.clone().h(TRANSPORT_HEIGHT);
            self.part(Part::Controls, cx)
                .child(self.transport.clone().cached(size))
        });
        div()
            .id("studio-window")
            .accessible(Role::Application, fl!("studio-window-a11y"))
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, run: &Run, window, cx| {
                if !this.on_key(run.0, window, cx) {
                    cx.propagate();
                }
            }))
            .on_key_down(cx.listener(|this, e, window, cx| this.enter(e, window, cx)))
            .on_key_up(cx.listener(|this, _, _, _| this.held = None))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(t.window)
            .text_color(t.text)
            .font_family(UI_FONT)
            .child(self.watch_button(cx))
            .child(
                self.part(Part::Toolbar, cx)
                    .child(self.toolbar.clone().cached(full_width.h(TITLE_BAR_HEIGHT))),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(inspector.flatten())
                    .child(stage),
            )
            .children(transport)
            .children(timeline.flatten())
            .children(self.question(window, cx))
    }
}
