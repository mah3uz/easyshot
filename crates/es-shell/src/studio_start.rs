use crate::gallery::layout::{self, Layout, Row, Spec};
use crate::gallery::model::{self, GRID_PADDING, GRID_SPACING_X, Item, ViewMode};
use crate::gallery::thumbs::{self, Thumbs};
use crate::gallery::{GalleryFiles, Step, art, empty_note, step_for, title};
use crate::home::{OpenPicker, TAB_BAR_HEIGHT};
use crate::strings::fl;
use es_app::history::History;
use es_store::Paths;
use es_ui::{
    a11y::{Accessible, Role},
    components::{ButtonKind, EditorButton},
    icons::IconName,
    theme::{UI_FONT, tokens},
    tokens::{Tokens, Typeset},
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, ExternalPaths, FocusHandle,
    FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, ScrollHandle,
    SharedString, Size, StatefulInteractiveElement, Styled, Subscription, Task, TitlebarOptions,
    Window, WindowBounds, WindowHandle, WindowOptions, div, prelude::FluentBuilder, px, size,
    transparent_black,
};
use gpui_component::{Icon, Root};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use time::OffsetDateTime;

pub const WINDOW_SIZE: (f32, f32) = (960., 660.);
pub const MIN_SIZE: (f32, f32) = (520., 420.);
const RECENT: usize = 24;
const CARD: u32 = 160;
const CARD_PAD: f32 = 6.;
const PICTURE_ASPECT: f32 = 16. / 9.;
const ROW_SPACING: f32 = 20.;
const DROP_EDGE: f32 = 2.;
/// Where the names under the pictures start, for the words above them to line up with.
const TEXT_LEFT: f32 = DROP_EDGE + GRID_PADDING + CARD_PAD;

pub enum StudioStartEvent {
    Open(PathBuf),
    Record,
}

pub struct StudioStartDeps {
    pub history: Entity<History>,
    pub paths: Paths,
    pub files: Arc<dyn GalleryFiles>,
    pub open_picker: Option<OpenPicker>,
}

pub struct StudioStart {
    paths: Paths,
    files: Arc<dyn GalleryFiles>,
    open_picker: Option<OpenPicker>,
    recent: Option<Vec<Item>>,
    edited: HashSet<PathBuf>,
    lengths: HashMap<PathBuf, f64>,
    thumbs: Thumbs,
    layout: Layout,
    cursor: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
    choosing: bool,
    opening: bool,
    needs_focus: bool,
    loading: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<StudioStartEvent> for StudioStart {}

fn spec(width: f32) -> Spec {
    Spec {
        view: ViewMode::Icons,
        size: CARD,
        width,
        today: None,
    }
}

fn age(then: OffsetDateTime, now: OffsetDateTime) -> String {
    let past = now - then;
    match (past.whole_days(), past.whole_hours(), past.whole_minutes()) {
        (..=0, ..=0, ..=0) => fl!("studio-start-age-now"),
        (..=0, ..=0, minutes) => fl!("studio-start-age-minutes", minutes = minutes),
        (..=0, hours, _) => fl!("studio-start-age-hours", hours = hours),
        (days @ ..=7, ..) => fl!("studio-start-age-days", days = days),
        _ => es_store::datefmt::format(layout::local(then), &fl!("gallery-date-pattern")),
    }
}

impl StudioStart {
    pub fn new(deps: StudioStartDeps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe(&deps.history, |this, _, cx| this.load(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.load(cx);
                }
            }),
        ];
        let mut this = Self {
            paths: deps.paths,
            files: deps.files,
            open_picker: deps.open_picker,
            recent: None,
            edited: HashSet::new(),
            lengths: HashMap::new(),
            thumbs: Thumbs::default(),
            layout: Layout::new(&[], spec(0.)),
            cursor: 0,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            choosing: false,
            opening: false,
            needs_focus: true,
            loading: Task::ready(()),
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    /// `None` until the first look at the disk is done.
    pub fn recent(&self) -> Option<&[Item]> {
        self.recent.as_deref()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_edited(&self, item: &Item) -> bool {
        let project = item.project.as_ref();
        project.is_some_and(|dir| self.edited.contains(dir))
    }

    pub fn length(&self, item: &Item) -> Option<f64> {
        let known = self.lengths.get(&item.file).copied();
        item.duration_secs.or(known)
    }

    pub fn thumbnails_ready(&self) -> usize {
        self.thumbs.ready()
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let paths = self.paths.clone();
        let looking = cx.background_spawn(async move {
            let recent = model::recent_videos(&paths, RECENT);
            let projects = recent.iter().filter_map(|i| i.project.clone());
            let edited = projects.filter(|dir| es_store::edit::has_edits(dir));
            let edited: HashSet<PathBuf> = edited.collect();
            (recent, edited)
        });
        self.loading = cx.spawn(async move |this, cx| {
            let (recent, edited) = looking.await;
            let _ = this.update(cx, |this, cx| this.loaded(recent, edited, cx));
        });
    }

    fn loaded(&mut self, recent: Vec<Item>, edited: HashSet<PathBuf>, cx: &mut Context<Self>) {
        let chosen = self
            .at(self.cursor)
            .map(|i| i.id)
            .filter(|_| self.cursor > 0);
        let kept = chosen.and_then(|id| recent.iter().position(|i| i.id == id));
        self.cursor = kept.unwrap_or(0);
        self.layout = Layout::new(&recent, self.layout.spec);
        self.edited = edited;
        for item in &recent {
            self.load_picture(item, cx);
        }
        self.recent = Some(recent);
        cx.notify();
    }

    fn load_picture(&mut self, item: &Item, cx: &mut Context<Self>) {
        let pixels = model::thumb_pixels(model::SIZE_MAX);
        if !self.thumbs.claim(&item.file, pixels) {
            return;
        }
        let (paths, files) = (self.paths.clone(), self.files.clone());
        let (file, kind, unmeasured) = (item.file.clone(), item.kind, item.duration_secs.is_none());
        let load = cx.background_spawn({
            let file = file.clone();
            async move {
                let image = thumbs::load(&paths, files.as_ref(), kind, &file, pixels);
                let secs = unmeasured.then(|| files.video_secs(&file)).flatten();
                (image, secs)
            }
        });
        cx.spawn(async move |this, cx| {
            let (image, secs) = load.await;
            let _ = this.update(cx, |this, cx| {
                this.thumbs.finish(&file, pixels, image);
                this.lengths.extend(secs.map(|secs| (file, secs)));
                cx.notify();
            });
        })
        .detach();
    }

    fn at(&self, index: usize) -> Option<&Item> {
        self.recent.as_ref()?.get(index)
    }

    pub fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(file) = self.at(index).map(|i| i.file.clone()) {
            self.cursor = index;
            self.ask_to_open(file, cx);
        }
    }

    fn ask_to_open(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.opening, true) {
            cx.emit(StudioStartEvent::Open(file));
        }
        cx.notify();
    }

    pub fn not_opened(&mut self, cx: &mut Context<Self>) {
        self.opening = false;
        cx.notify();
    }

    pub fn choose_file(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.open_picker.clone().filter(|_| !self.choosing) else {
            return;
        };
        self.choosing = true;
        let picked = picker(cx);
        cx.spawn(async move |this, cx| {
            let file = picked.await;
            let _ = this.update(cx, |this, cx| {
                this.choosing = false;
                if let Some(file) = file {
                    this.ask_to_open(file, cx);
                }
            });
        })
        .detach();
    }

    fn drop_files(&mut self, files: &ExternalPaths, cx: &mut Context<Self>) {
        if let Some(file) = files.paths().first() {
            self.ask_to_open(file.clone(), cx);
        }
    }

    fn on_window_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "escape" if !held.modified() => window.remove_window(),
            "w" if held.control => window.remove_window(),
            "o" if held.control => self.choose_file(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn on_card_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() || self.at(0).is_none() {
            return;
        }
        let key = event.keystroke.key.as_str();
        if let Some(step) = step_for(key) {
            self.step(step, cx);
        } else if key == "enter" {
            self.open(self.cursor, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        let page = self.scroll.bounds().size.height.as_f32();
        self.cursor = self.layout.step(self.cursor, step, page);
        match self.layout.row_of(self.cursor) {
            Some(row) if row + 1 == self.layout.rows.len() => self.scroll.scroll_to_bottom(),
            Some(row) => self.scroll.scroll_to_item(row),
            None => {}
        }
        cx.notify();
    }

    fn actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let record = EditorButton::new("studio-start-record")
            .icon(IconName::Video)
            .label(fl!("studio-start-record"))
            .tip(fl!("studio-start-record-tip"))
            .kind(ButtonKind::Bordered)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StudioStartEvent::Record)));
        let open = self.open_picker.is_some().then(|| {
            EditorButton::new("studio-start-open")
                .icon(IconName::FolderOpen)
                .label(fl!("studio-start-open"))
                .tip(fl!("studio-start-open-tip"))
                .kind(ButtonKind::Prominent)
                .on_click(cx.listener(|this, _, _, cx| this.choose_file(cx)))
        });
        div()
            .flex()
            .flex_none()
            .gap(px(8.))
            .child(record)
            .children(open)
            .into_any_element()
    }

    fn bar(&self, t: &Tokens, is_empty: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(TAB_BAR_HEIGHT))
            .pl(px(TEXT_LEFT))
            .pr(px(12.))
            .bg(t.inspector)
            .border_b_1()
            .border_color(t.border)
            .child(
                Icon::new(IconName::Film)
                    .size(px(16.))
                    .flex_none()
                    .text_color(t.accent),
            )
            .child(
                div()
                    .id("studio-start-name")
                    .accessible(Role::Heading, fl!("studio-start-title"))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .typeset(t.type_scale.title)
                    .child(fl!("studio-start-title")),
            )
            .when(!is_empty, |d| d.child(self.actions(cx)))
            .into_any_element()
    }

    fn card(
        &self,
        t: &Tokens,
        index: usize,
        item: &Item,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut item = item.clone();
        item.duration_secs = self.length(&item);
        let width = self.layout.cell_width() - 2. * CARD_PAD;
        let area = Size::new(width, width / PICTURE_ASPECT);
        let on = self.cursor == index;
        let ring = on && self.focus.is_focused(window);
        let is_edited = self.is_edited(&item);
        let age = age(item.created_at, OffsetDateTime::now_utc());
        let said = [
            Some(item.name.clone()),
            item.duration_secs.map(model::duration_text),
            Some(age.clone()),
            is_edited.then(|| fl!("gallery-mark-edited")),
        ];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let group = SharedString::from(format!("recent-{}", item.id));
        let hover = t.hover_fill;
        div()
            .id(group.clone())
            .group(group.clone())
            .accessible(Role::GridCell, said)
            .aria_selected(on)
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .p(px(CARD_PAD) - t.metrics.focus_ring)
                    .rounded(px(8.))
                    .border(t.metrics.focus_ring)
                    .border_color(if ring { t.accent } else { transparent_black() })
                    .bg(t.bordered_fill)
                    .group_hover(group, move |s| s.bg(hover))
                    .child(art(
                        t,
                        &item,
                        self.thumbs.get(&item.file),
                        area,
                        false,
                        is_edited,
                    )),
            )
            .child(
                div()
                    .px(px(CARD_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(13.)).line_height(px(17.)).child(title(
                        &item.name,
                        &item.extension_suffix(),
                        (t.text, t.text_secondary),
                        width - 1.,
                        window,
                    )))
                    .child(
                        div()
                            .typeset(t.type_scale.label)
                            .text_color(t.text_secondary)
                            .child(age),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus.focus(window, cx);
                this.open(index, cx);
            }))
            .into_any_element()
    }

    fn cards(&self, t: &Tokens, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let recent = self.recent().unwrap_or_default();
        let rows: Vec<AnyElement> = self
            .layout
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Items(items) => Some(items.clone()),
                Row::Header(_) => None,
            })
            .map(|items| {
                let spacers = self.layout.columns.saturating_sub(items.len());
                let cards: Vec<AnyElement> = items
                    .filter_map(|index| Some((index, recent.get(index)?)))
                    .map(|(index, item)| self.card(t, index, item, window, cx))
                    .collect();
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap(px(GRID_SPACING_X))
                    .children(cards)
                    .children((0..spacers).map(|_| div().flex_1().min_w_0()))
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex_none()
                    .px(px(TEXT_LEFT - DROP_EDGE))
                    .pt(px(16.))
                    .pb(px(10.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_secondary)
                    .child(fl!("studio-start-recent")),
            )
            .child(
                div()
                    .id("studio-start-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .gap(px(ROW_SPACING))
                    .px(px(GRID_PADDING))
                    .pb(px(GRID_PADDING))
                    .children(rows),
            )
            .into_any_element()
    }

    fn empty(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let body = if self.open_picker.is_some() {
            fl!("studio-start-empty-body")
        } else {
            fl!("studio-start-empty-body-no-chooser")
        };
        empty_note(t, IconName::Film, fl!("studio-start-empty-title"), body)
            .child(div().pt(px(10.)).child(self.actions(cx)))
            .into_any_element()
    }
}

impl Render for StudioStart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.needs_focus) {
            self.focus.focus(window, cx);
        }
        let t = tokens(cx).clone();
        let spec = spec(window.viewport_size().width.as_f32());
        if self.layout.spec != spec {
            self.layout = Layout::new(self.recent.as_deref().unwrap_or_default(), spec);
        }
        let is_empty = self.recent().is_some_and(<[Item]>::is_empty);
        let content = match self.recent() {
            None => div().into_any_element(),
            Some([]) => self.empty(&t, cx),
            Some(_) => self.cards(&t, window, cx),
        };
        let (over, over_edge) = (t.accent.opacity(0.08), t.accent);
        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(UI_FONT)
            .bg(t.window)
            .text_color(t.text)
            .on_key_down(cx.listener(Self::on_window_key))
            .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| this.drop_files(files, cx)))
            .child(self.bar(&t, is_empty, cx))
            .child(
                div()
                    .id("studio-start-content")
                    .accessible(Role::Grid, fl!("studio-start-recent"))
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::on_card_key))
                    .flex_1()
                    .min_h_0()
                    .border(px(DROP_EDGE))
                    .border_color(transparent_black())
                    .drag_over::<ExternalPaths>(move |s, _, _, _| {
                        s.bg(over).border_color(over_edge)
                    })
                    .child(content),
            )
    }
}

pub fn root(
    deps: StudioStartDeps,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<Root>, Entity<StudioStart>) {
    let start = cx.new(|cx| StudioStart::new(deps, window, cx));
    let root = cx.new(|cx| Root::new(start.clone(), window, cx));
    (root, start)
}

pub fn open(deps: StudioStartDeps, cx: &mut App) -> gpui::Result<WindowHandle<Root>> {
    let (w, h) = WINDOW_SIZE;
    let (min_w, min_h) = MIN_SIZE;
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(fl!("studio-start-title").into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::centered(size(px(w), px(h)), cx)),
        window_min_size: Some(size(px(min_w), px(min_h))),
        app_id: Some(es_protocol::STUDIO_APP_ID.into()),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| root(deps, window, cx).0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Duration;

    #[test]
    fn an_age_is_said_in_its_largest_whole_unit_and_an_old_one_as_a_date() {
        let now = OffsetDateTime::from_unix_timestamp(1_793_793_600).unwrap();
        for (past, said) in [
            (Duration::seconds(-90), "Just now"),
            (Duration::seconds(59), "Just now"),
            (Duration::minutes(1), "1 minute ago"),
            (Duration::minutes(59), "59 minutes ago"),
            (Duration::hours(1), "1 hour ago"),
            (Duration::hours(23), "23 hours ago"),
            (Duration::days(1), "1 day ago"),
            (Duration::days(7), "7 days ago"),
        ] {
            assert_eq!(age(now - past, now), said);
        }
        assert!(age(now - Duration::days(40), now).ends_with("2026"));
    }
}
