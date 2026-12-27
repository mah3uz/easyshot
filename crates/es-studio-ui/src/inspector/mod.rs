mod background;
mod cursor;
mod knobs;
mod rows;
mod thumbs;
mod watermark;

pub use background::Library;
pub use knobs::Knob;

use crate::keys::CHOICE;
use crate::strings::fl;
use crate::{Changes, State, StudioEvent, StudioSession};
use background::Fills;
use es_model::PointerLevel;
use es_model::studio::VideoStyle;
use es_render::beautify::wallpaper::decode_wallpaper;
use es_store::{Paths, wallpapers};
use es_studio::ops::{Batch, Op};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{InspectorSlider, SliderEvent};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, App, AppContext, Context, DispatchPhase, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, MouseDownEvent, ParentElement, PathPromptOptions, Pixels, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window,
    canvas, div, point, prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use std::array::from_fn;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use thumbs::Thumbs;

const TABS_HEIGHT: Pixels = px(54.);
const MOST_ROWS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Background,
    Cursor,
}

impl Tab {
    pub const ALL: [Tab; 2] = [Tab::Background, Tab::Cursor];

    fn label(self) -> String {
        match self {
            Tab::Background => fl!("studio-tab-background"),
            Tab::Cursor => fl!("studio-tab-cursor"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Tab::Background => IconName::Image,
            Tab::Cursor => IconName::MousePointer2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Wallpaper,
    Watermark,
}

pub type Chooser = Rc<dyn Fn(Wanted, &mut App) -> Task<Option<PathBuf>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Knob(Knob),
    Fill,
    Ring,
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
    paths: Paths,
    tab: Tab,
    tabs: [FocusHandle; Tab::ALL.len()],
    rows: [FocusHandle; MOST_ROWS],
    row_in_view: Option<usize>,
    scroll: ScrollHandle,
    sliders: [Entity<InspectorSlider>; Knob::ALL.len()],
    run: Option<Run>,
    fills: Fills,
    thumbs: Thumbs,
    chooser: Chooser,
    refused: Option<(Wanted, SharedString)>,
    draws: usize,
    _subscriptions: Vec<Subscription>,
}

fn ask_for_a_file(wanted: Wanted, cx: &mut App) -> Task<Option<PathBuf>> {
    let prompt = match wanted {
        Wanted::Wallpaper => fl!("studio-choose-wallpaper"),
        Wanted::Watermark => fl!("studio-choose-watermark"),
    };
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(prompt.into()),
    });
    cx.background_spawn(async move { chosen.await.ok()?.ok()??.into_iter().next() })
}

/// Wallpapers are never read through a link, and a watermark that cannot be read stops the picture.
fn usable(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    decode_wallpaper(&wallpapers::read(&path)?).map(|_| path)
}

impl Inspector {
    pub(crate) fn new(
        session: Entity<StudioSession>,
        paths: Paths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let plain = VideoStyle::default();
        let sliders = Knob::ALL.map(|knob| {
            let value = knob.read(&plain);
            cx.new(|cx| {
                InspectorSlider::new(knob.label(), value, knob.range(), knob.format(), window, cx)
                    .with_default(value)
            })
        });
        let mut subscriptions = vec![cx.subscribe_in(
            &session,
            window,
            |this, _, event: &StudioEvent, window, cx| match event {
                StudioEvent::DocumentChanged(changes) if changes.contains(Changes::STYLE) => {
                    this.follow(window, cx);
                }
                StudioEvent::StateChanged => this.follow(window, cx),
                _ => {}
            },
        )];
        for (knob, slider) in Knob::ALL.into_iter().zip(&sliders) {
            subscriptions.push(
                cx.subscribe(slider, move |this, _, event: &SliderEvent, cx| {
                    this.slid(knob, event, cx);
                }),
            );
        }
        let (fills, picker) = Fills::new(&paths, window, cx);
        subscriptions.push(picker);
        let mut this = Inspector {
            session,
            paths,
            tab: Tab::Background,
            tabs: from_fn(|_| cx.focus_handle().tab_stop(true)),
            rows: from_fn(|_| cx.focus_handle()),
            row_in_view: None,
            scroll: ScrollHandle::new(),
            sliders,
            run: None,
            fills,
            thumbs: Thumbs::default(),
            chooser: Rc::new(ask_for_a_file),
            refused: None,
            draws: 0,
            _subscriptions: subscriptions,
        };
        this.follow(window, cx);
        this
    }

    pub fn set_chooser(&mut self, chooser: Chooser) {
        self.chooser = chooser;
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.row_in_view = None;
            self.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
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

    pub fn refused(&self, wanted: Wanted) -> Option<&SharedString> {
        let (what, why) = self.refused.as_ref()?;
        (*what == wanted).then_some(why)
    }

    fn style<'a>(&self, cx: &'a App) -> Option<&'a VideoStyle> {
        Some(&self.session.read(cx).document()?.style)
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
            Tab::Background => None,
            Tab::Cursor if session.cursor_in_video() => Some(fl!("studio-cursor-in-video").into()),
            Tab::Cursor if session.pointer() == PointerLevel::None => {
                Some(fl!("studio-no-pointer").into())
            }
            Tab::Cursor => None,
        }
    }

    fn has_cursor(&self, cx: &App) -> bool {
        let session = self.session.read(cx);
        self.can_edit(cx) && !session.cursor_in_video() && session.pointer() != PointerLevel::None
    }

    fn has_keys(&self, cx: &App) -> bool {
        self.has_cursor(cx) && self.session.read(cx).has_keys()
    }

    fn is_on(&self, knob: Knob, style: &VideoStyle, cx: &App) -> bool {
        match knob {
            Knob::Padding | Knob::Corners | Knob::Shadow => self.can_edit(cx),
            Knob::MarkSize | Knob::MarkOpacity => self.can_edit(cx) && style.watermark.is_some(),
            Knob::CursorSize | Knob::Blur | Knob::Shrink => {
                self.has_cursor(cx) && style.cursor.show
            }
            Knob::Delay => self.has_cursor(cx) && style.cursor.show && style.cursor.hide_idle,
            Knob::KeysSize => self.has_keys(cx) && style.keys.show,
        }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(style) = self.style(cx).cloned() else {
            return;
        };
        for (knob, slider) in Knob::ALL.into_iter().zip(&self.sliders) {
            let is_off = !self.is_on(knob, &style, cx);
            slider.update(cx, |slider, cx| {
                slider.set_value(knob.read(&style), window, cx);
                if slider.is_disabled() != is_off {
                    slider.set_disabled(is_off, window, cx);
                }
            });
        }
        self.follow_fill(&style.background);
    }

    fn slid(&mut self, knob: Knob, event: &SliderEvent, cx: &mut Context<Self>) {
        let what = What::Knob(knob);
        match *event {
            SliderEvent::DragStarted => self.end_run(cx),
            SliderEvent::Changed(value) => {
                self.keep_changing(what, knob.step(), knob.op(value), cx)
            }
            SliderEvent::DragEnded => self.finish_run(),
            SliderEvent::Reset(value) => {
                if let Some(run) = &mut self.run {
                    run.is_over = false;
                }
                self.keep_changing(what, knob.step(), knob.op(value), cx);
                self.finish_run();
            }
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

    fn keep_changing(&mut self, what: What, step: String, op: Op, cx: &mut Context<Self>) {
        let batch = Batch {
            label: Some(step),
            ..Batch::new([op])
        };
        let run = self.run.take();
        let changed = self.session.update(cx, |session, cx| {
            let rev = session.document().map(|doc| doc.rev);
            let goes_on = |run: Run| run.what == what && Some(run.rev) == rev && !run.is_over;
            if !run.is_some_and(goes_on) {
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
        self.run = None;
        let batch = Batch {
            label: Some(step),
            ..Batch::new([op.into()])
        };
        let changed = self.session.update(cx, |s, cx| s.apply(&batch, cx));
        if let Err(error) = changed {
            tracing::warn!(%error, "the look was not changed");
        }
    }

    pub fn choose(&mut self, wanted: Wanted, cx: &mut Context<Self>) {
        let choosing = (self.chooser)(wanted, cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = choosing.await else {
                return;
            };
            let name = path.file_name().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            let usable = cx.background_spawn(async move { usable(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                this.refused = None;
                match (usable, wanted) {
                    (Some(path), Wanted::Wallpaper) => this.add_wallpaper(path, cx),
                    (Some(path), Wanted::Watermark) => this.set_watermark(path, cx),
                    (None, _) => {
                        let why = fl!("studio-not-a-picture", name = name);
                        this.refused = Some((wanted, why.into()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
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
        let style = self.style(cx).cloned();
        let rows: Vec<AnyElement> = style.map_or_else(Vec::new, |style| {
            let why = self.why_not(cx).map(|why| rows::reason(why, &t));
            let rows = match self.tab {
                Tab::Background => self.background_rows(&style, &t, window, cx),
                Tab::Cursor => self.cursor_rows(&style, &t, cx),
            };
            why.into_iter().chain(rows).collect()
        });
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
