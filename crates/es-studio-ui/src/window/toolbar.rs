use super::{StudioWindow, TITLE_BAR_HEIGHT};
use crate::export::Export;
use crate::keys::{CHOICE, Command};
use crate::playback::{Playback, PlaybackEvent, Quality};
use crate::strings::fl;
use crate::timeline::{Timeline, Tool};
use crate::{SaveState, State, StudioSession};
use es_studio::ops::StepInfo;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{Capsule, IconButton, Segment, Segmented};
use es_ui::icons::IconName;
use es_ui::theme::{UI_FONT, tokens};
use es_ui::tokens::Typeset;
use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Render, SharedString, Stateful, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_component::TitleBar;

const BUTTON: Pixels = px(28.);
/// In a narrower window the words before the preview's choices go, to leave the name some room.
const ROOMY: Pixels = px(1440.);
const BESIDE_THE_NAME: Pixels = px(1130.);
const BESIDE_THE_NAME_CLOSE: Pixels = px(980.);

pub struct Toolbar {
    studio: WeakEntity<StudioWindow>,
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    timeline: Entity<Timeline>,
    export: Entity<Export>,
    inspector_open: bool,
    _subscriptions: [Subscription; 3],
}

impl Toolbar {
    pub(super) fn new(
        studio: WeakEntity<StudioWindow>,
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        timeline: Entity<Timeline>,
        export: Entity<Export>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&timeline, |_, _, cx| cx.notify()),
            cx.subscribe(&playback, |_, _, event: &PlaybackEvent, cx| {
                if *event == PlaybackEvent::Changed {
                    cx.notify();
                }
            }),
        ];
        Toolbar {
            studio,
            session,
            playback,
            timeline,
            export,
            inspector_open: true,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn set_inspector_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.inspector_open = open;
        cx.notify();
    }

    fn button(
        &self,
        id: &'static str,
        icon: IconName,
        label: String,
        command: Command,
    ) -> IconButton {
        let studio = self.studio.clone();
        IconButton::new(id, icon, label)
            .size(BUTTON, px(16.))
            .on_click(move |_, window, cx| {
                let _ = studio.update(cx, |studio, cx| studio.run(command, window, cx));
            })
    }

    fn tools(&self, cx: &Context<Self>) -> impl IntoElement {
        let timeline = self.timeline.read(cx);
        let can_edit = timeline.can_edit(cx) && timeline.has_clips();
        let chosen = timeline.tool(cx);
        let segments = Tool::ALL.map(|tool| {
            let (icon, label) = match tool {
                Tool::Select => (IconName::MousePointer2, fl!("studio-tool-select")),
                Tool::Split => (IconName::Scissors, fl!("studio-tool-split")),
            };
            Segment::icon(icon, label.clone()).help(label)
        });
        let (timeline, studio) = (self.timeline.clone(), self.studio.clone());
        let choice = Segmented::new("tools", fl!("studio-tools-a11y"), segments)
            .height(BUTTON)
            .disabled(!can_edit)
            .selected(Tool::ALL.iter().position(|t| *t == chosen).unwrap_or(0))
            .on_select(move |i, window, cx| {
                timeline.update(cx, |t, cx| t.set_tool(Tool::ALL[i], cx));
                let _ = studio.update(cx, |studio, cx| studio.picked(window, cx));
            });
        div().w(px(72.)).key_context(CHOICE).child(choice)
    }

    fn save_state(&self, cx: &Context<Self>) -> Option<(SharedString, bool)> {
        let session = self.session.read(cx);
        if let State::ReadOnly(_) = session.state() {
            return Some((fl!("studio-read-only").into(), false));
        }
        let (words, is_wrong) = match session.save_state()? {
            SaveState::Saved => (fl!("studio-saved"), false),
            SaveState::Unsaved => (fl!("studio-edited"), false),
            SaveState::Saving => (fl!("studio-saving"), false),
            SaveState::Failed(_) | SaveState::Conflict => (fl!("studio-not-saved"), true),
        };
        Some((words.into(), is_wrong))
    }

    fn title(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        let state = self.save_state(cx).map(|(words, is_wrong)| {
            div()
                .id("save-state")
                .accessible(Role::Status, words.clone())
                .absolute()
                .left_full()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .pl(px(10.))
                .whitespace_nowrap()
                .typeset(t.type_scale.footer)
                .text_color(if is_wrong {
                    t.destructive
                } else {
                    t.text_secondary
                })
                .child(words)
        });
        let width = window.viewport_size().width;
        let beside = if width < ROOMY {
            BESIDE_THE_NAME_CLOSE
        } else {
            BESIDE_THE_NAME
        };
        div()
            .relative()
            .flex_none()
            .max_w(width - beside)
            .child(
                div()
                    .truncate()
                    .typeset(t.type_scale.title)
                    .text_color(t.text)
                    .child(self.session.read(cx).name()),
            )
            .children(state)
            .into_any_element()
    }

    fn quality(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let playback = self.playback.clone();
        let studio = self.studio.clone();
        let chosen = self.playback.read(cx).quality();
        let is_roomy = window.viewport_size().width >= ROOMY;
        let segments = Quality::ALL.map(|quality| {
            let (label, help) = match quality {
                Quality::Auto => (fl!("studio-quality-auto"), fl!("studio-quality-auto-help")),
                Quality::Full => (fl!("studio-quality-full"), fl!("studio-quality-full-help")),
                Quality::Half => (fl!("studio-quality-half"), fl!("studio-quality-half-help")),
                Quality::Quarter => (
                    fl!("studio-quality-quarter"),
                    fl!("studio-quality-quarter-help"),
                ),
            };
            Segment::text(label).help(help)
        });
        let choice = Segmented::new("quality", fl!("studio-quality-a11y"), segments)
            .height(BUTTON)
            .disabled(self.session.read(cx).document().is_none())
            .selected(Quality::ALL.iter().position(|q| *q == chosen).unwrap_or(0))
            .on_select(move |i, window, cx| {
                playback.update(cx, |p, cx| p.set_quality(Quality::ALL[i], cx));
                let _ = studio.update(cx, |studio, cx| studio.picked(window, cx));
            });
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .key_context(CHOICE)
            .when(is_roomy, |d| {
                d.child(
                    div()
                        .typeset(t.type_scale.footer)
                        .text_color(t.text_secondary)
                        .child(fl!("studio-quality")),
                )
            })
            .child(
                div()
                    .w(px(if is_roomy { 220. } else { 208. }))
                    .child(choice),
            )
    }
}

fn step_name(
    step: Option<&StepInfo>,
    plain: String,
    named: impl Fn(String) -> String,
) -> (bool, String) {
    let label = step.and_then(|step| step.label.clone());
    (step.is_some(), label.map_or(plain, named))
}

impl Render for Toolbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        let (can_undo, undo) = step_name(session.undo_step(), fl!("studio-undo"), |step| {
            fl!("studio-undo-step", step = step)
        });
        let (can_redo, redo) = step_name(session.redo_step(), fl!("studio-redo"), |step| {
            fl!("studio-redo-step", step = step)
        });
        let has_document = session.document().is_some();
        let inspector = if self.inspector_open {
            fl!("studio-inspector-hide")
        } else {
            fl!("studio-inspector-show")
        };
        let history = Capsule::new("history", fl!("studio-history-a11y"))
            .child(
                self.button("undo", IconName::Undo2, undo, Command::Undo)
                    .disabled(!can_undo),
            )
            .child(
                self.button("redo", IconName::Redo2, redo, Command::Redo)
                    .disabled(!can_redo),
            );
        let studio = self.studio.clone();
        TitleBar::new()
            .h(TITLE_BAR_HEIGHT)
            .font_family(UI_FONT)
            .on_close_window(move |_, window, cx| {
                let _ = studio.update(cx, |studio, cx| studio.close(window, cx));
            })
            .child(
                side().child(
                    hold("left-hold")
                        .gap(px(6.))
                        .child(
                            self.button(
                                "inspector-toggle",
                                IconName::PanelLeft,
                                inspector,
                                Command::ToggleInspector,
                            )
                            .disabled(!has_document),
                        )
                        .child(history)
                        .child(self.tools(cx)),
                ),
            )
            .child(self.title(window, cx))
            .child(side().justify_end().pr(px(12.)).when(has_document, |d| {
                let quality = self.quality(window, cx);
                let hold = hold("right-hold").gap(px(12.));
                d.child(hold.child(quality).child(self.export.clone()))
            }))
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

/// A pressed button must not start a window move, which the title bar begins on any press.
fn hold(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
