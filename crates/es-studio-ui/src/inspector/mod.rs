mod audio;
mod background;
mod cursor;
mod files;
mod knobs;
mod looks;
mod picked;
mod rows;
mod thumbs;
mod watermark;
mod zoom;

pub use background::Library;
pub use files::{Chooser, Wanted};
pub use knobs::Knob;
pub use picked::PickedKnob;

use crate::keys::CHOICE;
use crate::playback::Playback;
use crate::strings::fl;
use crate::{Changes, State, StudioEvent, StudioSession};
use audio::{Fader, Sound};
use background::Fills;
use es_model::PointerLevel;
use es_model::studio::EditDocument;
use es_store::Paths;
use es_studio::ops::{Batch, Op};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{InspectorSlider, SliderEvent, ValueFormat};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use files::ask_for_a_file;
use gpui::{
    AnyElement, App, AppContext, Context, DispatchPhase, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, MouseDownEvent, ParentElement, Pixels, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, point,
    prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use looks::Looks;
use picked::Picked;
use std::array::from_fn;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::Arc;
use thumbs::Thumbs;
use zoom::Zooms;

const TABS_HEIGHT: Pixels = px(54.);
const SHOWN: Changes = Changes::STYLE
    .union(Changes::ZOOM)
    .union(Changes::AUDIO)
    .union(Changes::SOURCES)
    .union(Changes::CAMERA)
    .union(Changes::CLIPS);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Background,
    Cursor,
    Zoom,
    Audio,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Background, Tab::Cursor, Tab::Zoom, Tab::Audio];

    fn label(self) -> String {
        match self {
            Tab::Background => fl!("studio-tab-background"),
            Tab::Cursor => fl!("studio-tab-cursor"),
            Tab::Zoom => fl!("studio-tab-zoom"),
            Tab::Audio => fl!("studio-tab-audio"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Tab::Background => IconName::Image,
            Tab::Cursor => IconName::MousePointer2,
            Tab::Zoom => IconName::ZoomIn,
            Tab::Audio => IconName::AudioLines,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Knob(Knob),
    Picked(PickedKnob),
    Volume(Sound),
    Offset(Sound),
    Fill,
    Ring,
}

impl What {
    fn change(self, value: f64) -> Option<(String, Op)> {
        match self {
            What::Knob(Knob::ZoomAmount) | What::Picked(_) | What::Fill | What::Ring => None,
            What::Knob(knob) => Some((knob.step(), knob.op(value))),
            What::Volume(sound) => Some(sound.volume(value)),
            What::Offset(sound) => sound.offset(value),
        }
    }
}

/// Changes of one thing that are one undo step; `rev` is what the last of them made.
struct Run {
    what: What,
    rev: u64,
    is_over: bool,
}

/// Follows the session and never the playback, so playing leaves it as it is drawn.
pub struct Inspector {
    session: Entity<StudioSession>,
    playback: Entity<Playback>,
    paths: Paths,
    tab: Tab,
    tabs: [FocusHandle; Tab::ALL.len()],
    rows: Vec<FocusHandle>,
    row_in_view: Option<usize>,
    scroll: ScrollHandle,
    sliders: [Entity<InspectorSlider>; Knob::ALL.len()],
    faders: Vec<Fader>,
    zooms: Zooms,
    picked: Picked,
    run: Option<Run>,
    fills: Fills,
    looks: Looks,
    thumbs: Thumbs,
    chooser: Chooser,
    refused: Option<(Wanted, SharedString)>,
    draws: usize,
    _subscriptions: Vec<Subscription>,
}

fn follow(
    slider: &Entity<InspectorSlider>,
    values: &[f64],
    is_on: bool,
    window: &mut Window,
    cx: &mut App,
) {
    slider.update(cx, |slider, cx| {
        slider.set_values(values, window, cx);
        if slider.is_disabled() == is_on {
            slider.set_disabled(!is_on, window, cx);
        }
    });
}

impl Inspector {
    pub(crate) fn new(
        session: Entity<StudioSession>,
        playback: Entity<Playback>,
        paths: Paths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let plain = EditDocument::default();
        let mut subscriptions = vec![cx.subscribe_in(
            &session,
            window,
            |this, _, event: &StudioEvent, window, cx| match event {
                StudioEvent::DocumentChanged(changes) if changes.intersects(SHOWN) => {
                    this.follow(*changes, window, cx);
                }
                StudioEvent::SelectionChanged => this.selection_changed(window, cx),
                StudioEvent::StateChanged => this.follow(Changes::empty(), window, cx),
                _ => {}
            },
        )];
        let sliders = Knob::ALL.map(|knob| {
            let (slider, slid) = Self::slider_for(
                What::Knob(knob),
                knob.label(),
                knob.read(&plain),
                knob.range(),
                knob.format(),
                window,
                cx,
            );
            subscriptions.push(slid);
            slider
        });
        let (fills, picker) = Fills::new(&paths, window, cx);
        subscriptions.push(picker);
        let mut this = Inspector {
            looks: Looks::new(&paths, cx),
            session,
            playback,
            paths,
            tab: Tab::Background,
            tabs: from_fn(|_| cx.focus_handle().tab_stop(true)),
            rows: Vec::new(),
            row_in_view: None,
            scroll: ScrollHandle::new(),
            sliders,
            faders: Vec::new(),
            zooms: Zooms::default(),
            picked: Picked::new(window, cx),
            run: None,
            fills,
            thumbs: Thumbs::default(),
            chooser: Rc::new(ask_for_a_file),
            refused: None,
            draws: 0,
            _subscriptions: subscriptions,
        };
        this.follow(Changes::all(), window, cx);
        this
    }

    fn slider_for(
        what: What,
        label: String,
        default: f64,
        range: RangeInclusive<f64>,
        format: ValueFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InspectorSlider>, Subscription) {
        let slider = cx.new(|cx| {
            InspectorSlider::new(label, default, range, format, window, cx).with_default(default)
        });
        let slid = cx.subscribe(&slider, move |this, _, event: &SliderEvent, cx| {
            this.slid(what, event, cx);
        });
        (slider, slid)
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.looks.stop_naming();
            self.row_in_view = None;
            self.scroll_to_top();
            cx.notify();
        }
    }

    fn scroll_to_top(&self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub fn slider(&self, knob: Knob) -> &Entity<InspectorSlider> {
        &self.sliders[knob as usize]
    }

    pub fn draws(&self) -> usize {
        self.draws
    }

    fn document(&self, cx: &App) -> Option<Arc<EditDocument>> {
        self.session.read(cx).document().cloned()
    }

    fn can_edit(&self, cx: &App) -> bool {
        *self.session.read(cx).state() == State::Ready
    }

    pub fn why_not(&self, cx: &App) -> Option<SharedString> {
        let session = self.session.read(cx);
        if let State::ReadOnly(why) = session.state() {
            return Some(why.message());
        }
        match self.tab {
            Tab::Background | Tab::Audio => None,
            Tab::Cursor if session.cursor_in_video() => Some(fl!("studio-cursor-in-video").into()),
            Tab::Cursor if session.pointer() == PointerLevel::None => {
                Some(fl!("studio-no-pointer").into())
            }
            Tab::Zoom if !self.has_pointer(cx) => Some(fl!("studio-no-pointer-zoom").into()),
            Tab::Cursor | Tab::Zoom => None,
        }
    }

    fn has_cursor(&self, cx: &App) -> bool {
        let session = self.session.read(cx);
        self.can_edit(cx) && !session.cursor_in_video() && session.pointer() != PointerLevel::None
    }

    fn has_keys(&self, cx: &App) -> bool {
        self.has_cursor(cx) && self.session.read(cx).has_keys()
    }

    fn is_on(&self, knob: Knob, document: &EditDocument, cx: &App) -> bool {
        let (style, zoom) = (&document.style, &document.zoom);
        let music = document.audio.music.as_ref();
        match knob {
            Knob::Padding | Knob::Corners | Knob::Shadow => self.can_edit(cx),
            Knob::MarkSize | Knob::MarkOpacity => self.can_edit(cx) && style.watermark.is_some(),
            Knob::CursorSize | Knob::Blur | Knob::Shrink => {
                self.has_cursor(cx) && style.cursor.show
            }
            Knob::Delay => self.has_cursor(cx) && style.cursor.show && style.cursor.hide_idle,
            Knob::KeysSize => self.has_keys(cx) && style.keys.show,
            Knob::ZoomAmount => {
                let has_zooms = zoom.enabled && !zoom.cues.is_empty();
                self.can_edit(cx) && self.has_pointer(cx) && has_zooms
            }
            Knob::Loudness => self.can_edit(cx) && document.audio.loudness.enabled,
            Knob::MusicVolume => self.can_edit(cx) && music.is_some(),
            Knob::Ducking => {
                let is_quieter = music.is_some_and(|m| m.ducking.enabled);
                self.can_edit(cx) && is_quieter && audio::has_sound(document)
            }
        }
    }

    fn follow(&mut self, changes: Changes, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(document) = self.document(cx) else {
            return;
        };
        for (knob, slider) in Knob::ALL.into_iter().zip(&self.sliders) {
            let is_on = self.is_on(knob, &document, cx);
            // The amount is the document's only once it is applied.
            let is_kept = knob == Knob::ZoomAmount && !changes.contains(Changes::ZOOM);
            let value = match is_kept {
                true => slider.read(cx).value(),
                false => knob.read(&document),
            };
            follow(slider, &[value], is_on, window, cx);
        }
        if changes.contains(Changes::CLIPS) {
            self.clips_changed();
        }
        self.follow_picked(&document, window, cx);
        self.follow_sounds(&document, window, cx);
        self.follow_fill(&document.style.background);
    }

    fn slid(&mut self, what: What, event: &SliderEvent, cx: &mut Context<Self>) {
        match *event {
            SliderEvent::DragStarted => {
                self.end_run(cx);
                self.playback.update(cx, |p, _| p.hold_sound());
            }
            SliderEvent::Changed(value) => self.slid_to(what, value, cx),
            SliderEvent::DragEnded => {
                self.finish_run();
                self.playback.update(cx, |p, cx| p.release_sound(cx));
            }
            SliderEvent::Reset(value) => {
                if let Some(run) = &mut self.run {
                    run.is_over = false;
                }
                self.slid_to(what, value, cx);
                self.finish_run();
            }
        }
    }

    fn slid_to(&mut self, what: What, value: f64, cx: &mut Context<Self>) {
        if let What::Picked(knob) = what {
            self.slide_picked(knob, value, cx);
        } else if let Some((step, op)) = what.change(value) {
            self.keep_changing(what, step, [op], cx);
        } else {
            cx.notify();
        }
    }

    fn finish_run(&mut self) {
        if let Some(run) = &mut self.run {
            run.is_over = true;
        }
    }

    /// Before anyone else drags, who would otherwise go on with this step.
    pub(crate) fn end_run(&mut self, cx: &mut Context<Self>) {
        if self.run.take().is_some() {
            self.session.update(cx, |session, _| session.end_drag());
        }
    }

    fn goes_on(&self, what: What, cx: &App) -> bool {
        let rev = self.session.read(cx).document().map(|doc| doc.rev);
        let run = self.run.as_ref();
        run.is_some_and(|run| run.what == what && Some(run.rev) == rev && !run.is_over)
    }

    fn keep_changing(
        &mut self,
        what: What,
        step: String,
        ops: impl IntoIterator<Item = Op>,
        cx: &mut Context<Self>,
    ) {
        let batch = Batch {
            label: Some(step),
            ..Batch::new(ops)
        };
        let goes_on = self.goes_on(what, cx);
        self.run = None;
        let changed = self.session.update(cx, |session, cx| {
            if !goes_on {
                session.end_drag();
            }
            session.drag(&batch, cx).map(|answer| answer.rev)
        });
        match changed {
            Ok(rev) => {
                let is_over = false;
                self.run = Some(Run { what, rev, is_over });
            }
            Err(error) => tracing::warn!(%error, ?what, "the look was not changed"),
        }
    }

    fn change(&mut self, step: String, op: impl Into<Op>, cx: &mut Context<Self>) {
        self.change_all(step, [op.into()], cx);
    }

    fn change_all(
        &mut self,
        step: String,
        ops: impl IntoIterator<Item = Op>,
        cx: &mut Context<Self>,
    ) {
        self.run = None;
        let batch = Batch {
            label: Some(step),
            ..Batch::new(ops)
        };
        let changed = self.session.update(cx, |s, cx| s.apply(&batch, cx));
        if let Err(error) = changed {
            tracing::warn!(%error, "the look was not changed");
        }
    }

    fn tab_row(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = Tab::ALL.into_iter().enumerate().map(|(i, tab)| {
            let is_open = tab == self.tab;
            let (accent, hover) = (t.accent, t.hover_fill);
            let colour = if is_open { t.text } else { t.text_secondary };
            div()
                .id(i)
                .accessible(Role::Tab, tab.label())
                .aria_selected(is_open)
                .track_focus(&self.tabs[i])
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .px(px(5.))
                .py(px(5.))
                .rounded(t.metrics.button_radius)
                .border(t.metrics.focus_ring)
                .border_color(accent.opacity(0.))
                .typeset(t.type_scale.segmented)
                .text_color(colour)
                .when(!is_open, |d| d.hover(move |s| s.bg(hover)))
                .focus_visible(move |s| s.border_color(accent.opacity(0.72)))
                .child(Icon::new(tab.icon()).size(px(16.)).text_color(if is_open {
                    accent
                } else {
                    colour
                }))
                .child(tab.label())
                .on_click(cx.listener(move |this, _, _, cx| this.show(tab, cx)))
        });
        div()
            .id("inspector-tabs")
            .accessible(Role::TabList, fl!("studio-tabs-a11y"))
            .key_context(CHOICE)
            .flex()
            .flex_none()
            .items_center()
            .h(TABS_HEIGHT)
            .px(px(6.))
            .border_b(t.metrics.hairline)
            .border_color(t.border)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let at = this.tab as usize;
                let next = match event.keystroke.key.as_str() {
                    "left" => at.saturating_sub(1),
                    "right" => (at + 1).min(Tab::ALL.len() - 1),
                    _ => return,
                };
                cx.stop_propagation();
                this.show(Tab::ALL[next], cx);
                window.focus(&this.tabs[next], cx);
            }))
            .children(tabs)
    }

    fn keep_focus_in_view(&mut self, window: &Window, cx: &App) {
        let row = self
            .rows
            .iter()
            .position(|row| row.contains_focused(window, cx));
        if row != self.row_in_view {
            self.row_in_view = row;
            if let Some(row) = row.filter(|_| window.last_input_was_keyboard()) {
                self.scroll.scroll_to_item(row);
            }
        }
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        self.keep_focus_in_view(window, cx);
        let t = tokens(cx).clone();
        let document = self.document(cx);
        let rows: Vec<AnyElement> = document.map_or_else(Vec::new, |document| {
            let why = self.why_not(cx).map(|why| rows::reason(why, &t));
            let style = &document.style;
            let rows = match self.tab {
                Tab::Background => self.background_rows(&document, &t, window, cx),
                Tab::Cursor => self.cursor_rows(style, &t, cx),
                Tab::Zoom => self.zoom_rows(&document, &t, cx),
                Tab::Audio => self.audio_rows(&document, &t, cx),
            };
            why.into_iter().chain(rows).collect()
        });
        while self.rows.len() < rows.len() {
            self.rows.push(cx.focus_handle());
        }
        let rows = rows.into_iter().zip(&self.rows).map(|(row, focus)| {
            div()
                .flex_none()
                .track_focus(focus)
                .child(div().key_context(CHOICE).child(row))
        });
        let this = cx.weak_entity();
        let presses = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |press: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && press.click_count < 2 {
                        let _ = this.update(cx, |this, cx| this.end_run(cx));
                    }
                });
            },
        );
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.tab_row(&t, cx))
            .child(
                div()
                    .id("inspector-body")
                    .accessible(Role::TabPanel, self.tab.label())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(rows::GAP)
                    .p(t.metrics.inspector_padding)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows),
            )
            .child(presses.absolute().size_0())
    }
}
