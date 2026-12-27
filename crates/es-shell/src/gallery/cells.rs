use super::edited;
use super::layout::{Group, HEADER_HEIGHT};
use super::menu::item_menu;
use super::model::{self, ART_PAD, Item, MediaKind, Section, TITLE_HEIGHT};
use super::shared;
use super::thumbs::Thumb;
use super::title::{TEXT, title};
use super::view::Gallery;
use crate::strings::fl;
use es_ui::components::{EditorButton, Tip};
use es_ui::{
    a11y::{Accessible, Role, Toggled},
    icons::IconName,
    theme::tokens,
    tokens::Tokens,
};
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, ElementId, ExternalDragPayload,
    FileDragPaths, InteractiveElement, Interactivity, IntoElement, ObjectFit, ParentElement,
    Render, RenderOnce, SharedString, Stateful, StatefulInteractiveElement, StyleRefinement,
    Styled, StyledImage, WeakEntity, Window, div, hsla, img, prelude::FluentBuilder, px,
    transparent_black,
};
use gpui_component::{
    Icon, Selectable,
    menu::{ContextMenuExt, DropdownMenu},
};
use std::ops::Range;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Below this preview size the cloud mark is the glyph alone.
const MARK_TEXT_MIN: f32 = 96.;

const CHECKBOX: f32 = 18.;
const TITLE_PAD: f32 = 4.;

/// A borderless icon button that opens a menu; the menu keeps its open state through `Selectable`.
#[derive(IntoElement)]
pub struct MenuButton {
    base: Stateful<Div>,
    icon: IconName,
    open: bool,
}

impl MenuButton {
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Self {
        let label: SharedString = label.into();
        let tip = label.clone();
        let base = div().id(id).accessible(Role::Button, label).tip(tip);
        Self {
            base,
            icon,
            open: false,
        }
    }
}

impl Styled for MenuButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for MenuButton {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl Selectable for MenuButton {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.open
    }
}

impl DropdownMenu for MenuButton {}

impl RenderOnce for MenuButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let (hover, glyph, hover_glyph) = (t.hover_fill, t.text_secondary, t.text);
        self.base
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded_full()
            .text_color(glyph)
            .aria_expanded(self.open)
            .when(self.open, |d| d.bg(hover).text_color(hover_glyph))
            .hover(move |s| s.bg(hover).text_color(hover_glyph))
            .child(Icon::new(self.icon).size(px(15.)))
    }
}

pub fn kind_title(kind: MediaKind) -> String {
    match kind {
        MediaKind::Screenshot => fl!("gallery-kind-screenshot"),
        MediaKind::Video => fl!("gallery-kind-video"),
    }
}

struct DraggedItems {
    view: WeakEntity<Gallery>,
    id: Uuid,
}

struct DragCount(usize);

impl Render for DragCount {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx);
        div()
            .px(px(10.))
            .py(px(5.))
            .rounded_full()
            .bg(t.accent)
            .text_color(t.on_accent)
            .text_size(px(12.))
            .child(fl!("gallery-status-count", count = self.0))
    }
}

pub(super) fn draggable(
    element: Stateful<Div>,
    view: &WeakEntity<Gallery>,
    id: Uuid,
) -> Stateful<Div> {
    let dragged = DraggedItems {
        view: view.clone(),
        id,
    };
    element
        .on_drag(dragged, |dragged, _, _, cx| {
            let count = dragged
                .view
                .update(cx, |this, cx| this.begin_drag(dragged.id, cx))
                .unwrap_or_default();
            cx.new(|_| DragCount(count))
        })
        .external_drag_payload(|dragged: &DraggedItems, _, cx| {
            let files = dragged.view.upgrade()?.read(cx).dragged_files();
            (!files.is_empty()).then(|| {
                let entries = files.into_iter().map(|file| (file, false));
                ExternalDragPayload::Files(FileDragPaths::new(entries))
            })
        })
}

pub(super) fn checkbox(
    t: &Tokens,
    id: String,
    label: String,
    state: Toggled,
    shown_by: Option<SharedString>,
) -> Stateful<Div> {
    let on = state != Toggled::False;
    div()
        .id(SharedString::from(id))
        .accessible(Role::CheckBox, label)
        .aria_toggled(state)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(CHECKBOX))
        .rounded(px(5.))
        .border_1()
        .border_color(if on { t.on_accent } else { t.text_secondary })
        .bg(if on { t.accent } else { t.window })
        .text_color(t.on_accent)
        .when(on, |d| {
            let icon = match state {
                Toggled::Mixed => IconName::Minus,
                _ => IconName::Check,
            };
            d.child(Icon::new(icon).size(px(12.)))
        })
        .when_some(shown_by, |d, group| {
            d.invisible().group_hover(group, |s| s.visible())
        })
}

pub(super) fn item_checkbox(
    gallery: &Gallery,
    t: &Tokens,
    item: &Item,
    group: &SharedString,
    cx: &mut Context<Gallery>,
) -> Stateful<Div> {
    let id = item.id;
    let state = match gallery.selection.contains(id) {
        true => Toggled::True,
        false => Toggled::False,
    };
    checkbox(
        t,
        format!("check-{id}"),
        fl!("gallery-select-a11y", title = item.name.clone()),
        state,
        gallery.selection.is_empty().then(|| group.clone()),
    )
    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
        cx.stop_propagation();
        this.focus.focus(window, cx);
        if event.modifiers().shift {
            this.select_to(id, true, cx);
        } else {
            this.toggle(id, cx);
        }
    }))
}

pub(super) fn click(
    view: &WeakEntity<Gallery>,
    id: Uuid,
    event: &ClickEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let _ = view.update(cx, |this, cx| {
        this.focus.focus(window, cx);
        let keys = event.modifiers();
        if keys.shift {
            this.select_to(id, keys.control, cx);
        } else if keys.control {
            this.toggle(id, cx);
        } else {
            this.select(Some(id), cx);
            if event.click_count() >= 2 {
                this.activate(id, cx);
            }
        }
    });
}

pub(super) fn art(
    t: &Tokens,
    item: &Item,
    thumb: Option<&Thumb>,
    size: f32,
    busy: bool,
    is_edited: bool,
) -> AnyElement {
    let grid = size >= model::SIZE_MIN as f32;
    let badge = if grid {
        (size * 0.16).clamp(18., 28.)
    } else {
        12.
    };
    let label = if size >= 160. { 12. } else { 10. };
    let placeholder = || {
        let icon = match item.kind {
            MediaKind::Screenshot => IconName::Image,
            MediaKind::Video => IconName::Video,
        };
        Icon::new(icon)
            .size(px((size * 0.6).min(72.)))
            .text_color(t.text_tertiary)
            .into_any_element()
    };
    let picture = match thumb {
        Some(Thumb::Ready(image)) => img(image.clone())
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        _ => placeholder(),
    };
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .child(picture)
        .when(item.kind == MediaKind::Video, |d| {
            d.child(
                div()
                    .absolute()
                    .right(px(2.))
                    .bottom(px(2.))
                    .rounded_full()
                    .bg(hsla(0., 0., 0., 0.7))
                    .text_color(hsla(0., 0., 1., 1.))
                    .child(Icon::new(IconName::CirclePlay).size(px(badge))),
            )
        })
        .when_some(item.duration_secs.filter(|_| grid), |d, secs| {
            d.child(
                div()
                    .absolute()
                    .left(px(2.))
                    .bottom(px(2.))
                    .px(px(4.))
                    .rounded(px(4.))
                    .text_size(px(label))
                    .bg(hsla(0., 0., 0., 0.7))
                    .text_color(hsla(0., 0., 1., 1.))
                    .child(model::duration_text(secs)),
            )
        })
        .when(is_edited && grid, |d| {
            let with_text = size >= MARK_TEXT_MIN;
            d.child(
                edited::mark(item.id, hsla(0., 0., 1., 1.), with_text)
                    .absolute()
                    .left(px(2.))
                    .bottom(px(label + 12.))
                    .px(px(4.))
                    .py(px(1.))
                    .rounded(px(4.))
                    .bg(hsla(0., 0., 0., 0.7))
                    .text_size(px(label)),
            )
        })
        .when_some(item.share.as_ref().filter(|_| grid), |d, record| {
            let now = OffsetDateTime::now_utc();
            d.child(shared::mark(
                item.id,
                record,
                busy,
                size >= MARK_TEXT_MIN,
                now,
            ))
        })
        .into_any_element()
}

fn cell(
    gallery: &Gallery,
    item: &Item,
    size: f32,
    window: &Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = tokens(cx).clone();
    let id = item.id;
    let on = gallery.selection.contains(id);
    let ring = gallery.shows_cursor(id, window);
    let group = SharedString::from(format!("cell-{id}"));
    let checkbox = item_checkbox(gallery, &t, item, &group, cx);
    let view = cx.entity().downgrade();
    let menu_view = view.clone();
    let button_view = view.clone();
    let help = if item.local {
        fl!("gallery-item-help", title = item.name.clone())
    } else {
        fl!("gallery-item-help-unavailable", title = item.name.clone())
    };
    let busy = gallery.is_deleting(id);
    let going = gallery.trashing.contains(&id);
    let actions = MenuButton::new(
        SharedString::from(format!("actions-{id}")),
        IconName::CircleEllipsis,
        fl!("gallery-menu-a11y", title = item.name.clone()),
    )
    .size(px(20.))
    .dropdown_menu(move |menu, _, cx| item_menu(menu, &button_view, id, cx));
    div()
        .id(group.clone())
        .group(group)
        .accessible(Role::GridCell, item.name.clone())
        .aria_selected(on)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .when(going, |d| d.opacity(0.4))
        .tip(help)
        .child(draggable(
            div()
                .id(SharedString::from(format!("art-{id}")))
                .relative()
                .p(px(ART_PAD) - t.metrics.focus_ring)
                .rounded(px(8.))
                .border(t.metrics.focus_ring)
                .border_color(if ring { t.accent } else { transparent_black() })
                .when(on, |d| d.bg(t.hover_fill))
                .when(!on, |d| d.hover(|s| s.bg(t.bordered_fill)))
                .child(art(
                    &t,
                    item,
                    gallery.thumbs.get(&item.file),
                    size,
                    busy,
                    gallery.is_edited(id),
                ))
                .child(div().absolute().top_0().left_0().child(checkbox))
                .when(on && gallery.selection.len() == 1, |d| {
                    d.child(div().absolute().top(px(3.)).right(px(3.)).child(actions))
                }),
            &view,
            id,
        ))
        .child(
            div()
                .h(px(TITLE_HEIGHT))
                .w_full()
                .flex()
                .justify_center()
                .child(draggable(
                    div()
                        .id(SharedString::from(format!("title-{id}")))
                        .max_w_full()
                        .px(px(TITLE_PAD))
                        .rounded(px(4.))
                        .text_size(px(TEXT))
                        .line_height(px(17.))
                        .text_center()
                        .when(on, |d| d.bg(t.accent))
                        .child(title(
                            &item.name,
                            &item.extension_suffix(),
                            if on {
                                (t.on_accent, t.on_accent)
                            } else {
                                (t.text, t.text_secondary)
                            },
                            gallery.layout.cell_width() - 2. * TITLE_PAD - 1.,
                            window,
                        )),
                    &view,
                    id,
                )),
        )
        .on_click(move |event, window, cx| click(&view, id, event, window, cx))
        .context_menu(move |menu, _, cx| {
            let _ = menu_view.update(cx, |this, cx| this.pick_for_menu(id, cx));
            item_menu(menu, &menu_view, id, cx)
        })
        .into_any_element()
}

pub fn grid_row(
    gallery: &Gallery,
    items: Range<usize>,
    window: &Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let size = gallery.item_size(cx);
    let spacers = gallery.layout.columns.saturating_sub(items.len());
    let cells: Vec<AnyElement> = gallery.shown[items]
        .iter()
        .map(|item| cell(gallery, item, size as f32, window, cx))
        .collect();
    div()
        .flex()
        .items_start()
        .gap(px(model::GRID_SPACING_X))
        .w_full()
        .h(px(model::row_height(size)))
        .children(cells)
        .children((0..spacers).map(|_| div().flex_1().min_w_0()))
        .into_any_element()
}

fn group_title(group: Group) -> String {
    match group {
        Group::Today => fl!("gallery-group-today"),
        Group::Yesterday => fl!("gallery-group-yesterday"),
        Group::PastWeek => fl!("gallery-group-week"),
        Group::Month(year, month) => Date::from_calendar_date(year, month, 15)
            .map(|day| {
                es_store::datefmt::format(
                    day.midnight().assume_utc(),
                    &fl!("gallery-group-month-pattern"),
                )
            })
            .unwrap_or_default(),
    }
}

pub fn group_header(t: &Tokens, group: Group) -> AnyElement {
    let title = group_title(group);
    div()
        .id(SharedString::from(format!("group-{group:?}")))
        .accessible(Role::Heading, title.clone())
        .flex()
        .items_center()
        .w_full()
        .h(px(HEADER_HEIGHT))
        .px(px(6.))
        .text_size(px(12.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
        .child(title)
        .into_any_element()
}

pub fn empty_state(
    t: &Tokens,
    no_search: bool,
    section: Section,
    cx: &mut Context<Gallery>,
) -> impl IntoElement {
    let (title, body, icon) = match (no_search, section) {
        (true, Section::Local) => (
            fl!("gallery-empty-local-title"),
            fl!("gallery-empty-local-body"),
            IconName::Images,
        ),
        (true, Section::Cloud) => (
            fl!("gallery-empty-cloud-title"),
            fl!("gallery-empty-cloud-body"),
            IconName::Cloud,
        ),
        (false, _) => (
            fl!("gallery-empty-search-title"),
            fl!("gallery-empty-search-body"),
            IconName::Images,
        ),
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .child(Icon::new(icon).size(px(40.)).text_color(t.text_tertiary))
        .child(
            div()
                .pt(px(6.))
                .text_size(px(15.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(t.text_secondary)
                .child(body),
        )
        .when(!no_search, |d| {
            d.child(
                div().pt(px(8.)).child(
                    EditorButton::new("clear-search")
                        .label(fl!("gallery-clear-search"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_query("", window, cx);
                            this.focus.focus(window, cx);
                        })),
                ),
            )
        })
}
