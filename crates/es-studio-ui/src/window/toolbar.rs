use super::{Cropping, StudioWindow, TITLE_BAR_HEIGHT};
use crate::export::Export;
use crate::keys::{CHOICE, Command, Run};
use crate::playback::{Playback, PlaybackEvent, Quality};
use crate::session::is_agents;
use crate::strings::fl;
use crate::timeline::kinds::drawings::{TOOLS, name};
use crate::timeline::{Timeline, Tool};
use crate::{SaveState, State, StudioSession};
use es_studio::ops::StepInfo;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::choice_menu::{choice_menu, menu_trigger};
use es_ui::components::drawing::tool_icon;
use es_ui::components::tooltip::with_key;
use es_ui::components::{ButtonKind, Capsule, EditorButton, IconButton, Segment, Segmented};
use es_ui::icons::IconName;
use es_ui::theme::{UI_FONT, tokens};
use es_ui::tokens::Typeset;
use gpui::{
    AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Render, SharedString, Stateful, Styled, Subscription, WeakEntity,
    Window, div, prelude::FluentBuilder, px,
};
use gpui_component::TitleBar;
use std::rc::Rc;

const CHOICES: [Tool; 2] = [Tool::Select, Tool::Split];
const BUTTON: Pixels = px(28.);
const SAVE_WIDTH: Pixels = px(88.);
/// In a narrower window the words before the preview's choices go, to leave the name some room.
const ROOMY: Pixels = px(1440.);
const BESIDE_THE_NAME: Pixels = px(1130.);
const BESIDE_THE_NAME_CLOSE: Pixels = px(980.);

pub struct Toolbar {
    studio: WeakEntity<StudioWindow>,
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    timeline: Entity<Timeline>,
    cropping: Entity<Cropping>,
    export: Entity<Export>,
    inspector_open: bool,
    _subscriptions: [Subscription; 4],
}

impl Toolbar {
    pub(super) fn new(
        studio: WeakEntity<StudioWindow>,
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        timeline: Entity<Timeline>,
        cropping: Entity<Cropping>,
        export: Entity<Export>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&timeline, |_, _, cx| cx.notify()),
            cx.observe(&cropping, |_, _, cx| cx.notify()),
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
            cropping,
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
        cx: &Context<Self>,
    ) -> IconButton {
        let studio = self.studio.clone();
        let help = with_key(label.clone(), &Run(command), cx);
        IconButton::new(id, icon, label)
            .help(help)
            .size(BUTTON, px(16.))
            .on_click(move |_, window, cx| {
                let _ = studio.update(cx, |studio, cx| studio.run(command, window, cx));
            })
    }

    fn tools(&self, cx: &Context<Self>) -> impl IntoElement {
        let timeline = self.timeline.read(cx);
        let can_edit = timeline.can_edit(cx) && timeline.has_clips();
        let chosen = timeline.tool(cx);
        let (select, split) = (fl!("studio-tool-select"), fl!("studio-tool-split"));
        let split_help = with_key(split.clone(), &Run(Command::ToggleSplitTool), cx);
        let segments = [
            Segment::icon(IconName::MousePointer2, select),
            Segment::icon(IconName::Scissors, split).help(split_help),
        ];
        let (timeline, studio) = (self.timeline.clone(), self.studio.clone());
        let choice = Segmented::new("tools", fl!("studio-tools-a11y"), segments)
            .height(BUTTON)
            .disabled(!can_edit)
            .selected_or_none(CHOICES.iter().position(|t| *t == chosen))
            .on_select(move |i, window, cx| {
                timeline.update(cx, |t, cx| t.set_tool(CHOICES[i], cx));
                let _ = studio.update(cx, |studio, cx| studio.picked(window, cx));
            });
        div().w(px(72.)).key_context(CHOICE).child(choice)
    }

    fn crop(&self, cx: &Context<Self>) -> impl IntoElement {
        let cropping = self.cropping.read(cx);
        self.button(
            "crop",
            IconName::Crop,
            fl!("studio-crop"),
            Command::Crop,
            cx,
        )
        .switch(cropping.is_cropping())
        .disabled(!cropping.can_begin(cx))
    }

    fn draw_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let timeline = self.timeline.read(cx);
        let is_off =
            !timeline.can_edit(cx) || !timeline.has_clips() || self.cropping.read(cx).is_cropping();
        let chosen = match timeline.tool(cx) {
            Tool::Draw(tool) => Some(tool),
            _ => None,
        };
        let icon = chosen.map_or(IconName::Shapes, tool_icon);
        let accent = tokens(cx).accent;
        let trigger = menu_trigger(
            "draw",
            fl!("studio-tool-draw"),
            Some(icon),
            None,
            is_off,
            cx,
        )
        .h(BUTTON)
        .toggled(chosen.is_some())
        .when(chosen.is_some(), |d| d.text_color(accent));
        if is_off {
            return trigger.into_any_element();
        }
        let choices = TOOLS.map(|tool| (tool, name(tool), Some(tool_icon(tool))));
        let (timeline, studio) = (self.timeline.clone(), self.studio.clone());
        let on_pick = Rc::new(move |tool, window: &mut Window, cx: &mut App| {
            timeline.update(cx, |t, cx| t.set_tool(Tool::Draw(tool), cx));
            let _ = studio.update(cx, |studio, cx| studio.picked(window, cx));
        });
        choice_menu(trigger, choices.into(), chosen, on_pick).into_any_element()
    }

    fn save_control(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let session = self.session.read(cx);
        if let State::ReadOnly(_) = session.state() {
            return Some(self.save_words(fl!("studio-read-only").into(), false, cx));
        }
        let state = session.save_state()?;
        let Some(face) = face(state) else {
            return Some(self.save_words(fl!("studio-not-saved").into(), true, cx));
        };
        let can_save = face.can_save;
        let studio = self.studio.clone();
        let button = EditorButton::new("save")
            .label(face.words)
            .tip(with_key(face.help, &Run(Command::Save), cx))
            .height(BUTTON)
            .disabled(!can_save)
            .when(can_save, |b| b.kind(ButtonKind::Bordered))
            .when(face.is_done, |b| b.icon(IconName::Check))
            .on_click(move |_, window, cx| {
                let _ = studio.update(cx, |studio, cx| studio.run(Command::Save, window, cx));
            });
        let held = hold("save-hold")
            .flex_col()
            .items_stretch()
            .w(SAVE_WIDTH)
            .child(button);
        Some(held.into_any_element())
    }

    fn save_words(&self, words: SharedString, is_wrong: bool, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        div()
            .id("save-state")
            .accessible(Role::Status, words.clone())
            .whitespace_nowrap()
            .typeset(t.type_scale.footer)
            .text_color(if is_wrong {
                t.destructive
            } else {
                t.text_secondary
            })
            .child(words)
            .into_any_element()
    }

    fn title(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        let state = self.save_control(cx).map(|control| {
            div()
                .absolute()
                .left_full()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .pl(px(10.))
                .child(control)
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

struct Face {
    words: String,
    help: String,
    is_done: bool,
    can_save: bool,
}

fn face(state: &SaveState) -> Option<Face> {
    let (words, help) = match state {
        SaveState::Unsaved => (fl!("studio-save"), fl!("studio-save-help")),
        SaveState::Saving => (fl!("studio-saving"), fl!("studio-save-help")),
        SaveState::Saved => (fl!("studio-saved"), fl!("studio-saved-help")),
        SaveState::Failed(_) | SaveState::Conflict => return None,
    };
    Some(Face {
        words,
        help,
        is_done: *state == SaveState::Saved,
        can_save: *state == SaveState::Unsaved,
    })
}

const MOST_OF_A_NAME: usize = 60;

fn step_name(
    step: Option<&StepInfo>,
    plain: String,
    named: impl Fn(String) -> String,
) -> (bool, String) {
    let label = step.and_then(|step| match step.label.clone() {
        label if is_agents(step) => {
            let label = label.unwrap_or_else(|| fl!("studio-step-change"));
            let label: String = label.chars().take(MOST_OF_A_NAME).collect();
            Some(fl!("studio-step-by-agent", step = label))
        }
        label => label,
    });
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
        let is_cropping = self.cropping.read(cx).is_cropping();
        let inspector = if self.inspector_open {
            fl!("studio-inspector-hide")
        } else {
            fl!("studio-inspector-show")
        };
        let history = Capsule::new("history", fl!("studio-history-a11y"))
            .child(
                self.button("undo", IconName::Undo2, undo, Command::Undo, cx)
                    .disabled(!can_undo || is_cropping),
            )
            .child(
                self.button("redo", IconName::Redo2, redo, Command::Redo, cx)
                    .disabled(!can_redo || is_cropping),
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
                                cx,
                            )
                            .disabled(!has_document),
                        )
                        .child(history)
                        .child(self.tools(cx))
                        .child(self.draw_button(cx))
                        .child(self.crop(cx)),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_is_pressable_only_while_edits_are_not_written() {
        let unsaved = face(&SaveState::Unsaved).unwrap();
        assert!(unsaved.can_save && !unsaved.is_done);
        let saving = face(&SaveState::Saving).unwrap();
        assert!(!saving.can_save && !saving.is_done);
        let saved = face(&SaveState::Saved).unwrap();
        assert!(!saved.can_save && saved.is_done);
        assert!(saved.help.contains("save automatically"));
        assert!(face(&SaveState::Conflict).is_none());
    }
}
