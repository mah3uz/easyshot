use super::cells;
use super::layout::{LIST_PADDING, Row};
use super::list;
use super::model::{self, Category, Section, ViewMode};
use super::shared;
use super::view::Gallery;
use crate::strings::fl;
use es_ui::{
    a11y::{Accessible, Role},
    icons::IconName,
    theme::{UI_FONT, tokens},
    tokens::{Tokens, Typeset},
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{Icon, v_virtual_list};
use std::ops::Range;
use time::OffsetDateTime;

pub const SIDEBAR_WIDTH: f32 = 210.;
const SIDEBAR_ROW: f32 = 28.;

fn section_title(section: Section) -> String {
    match section {
        Section::Local => fl!("gallery-section-local"),
        Section::Cloud => fl!("gallery-section-cloud"),
    }
}

fn section_icon(section: Section) -> IconName {
    match section {
        Section::Local => IconName::HardDrive,
        Section::Cloud => IconName::Cloud,
    }
}

pub fn category_title(category: Category) -> String {
    match category {
        Category::All => fl!("gallery-all-media"),
        Category::Screenshots => fl!("gallery-screenshots"),
        Category::Videos => fl!("gallery-videos"),
    }
}

fn category_icon(section: Section, category: Category) -> IconName {
    match category {
        Category::All if section == Section::Cloud => IconName::Cloud,
        Category::All => IconName::Folder,
        Category::Screenshots => IconName::Image,
        Category::Videos => IconName::Film,
    }
}

impl Gallery {
    fn sidebar_rows(
        &self,
        section: Section,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> impl Iterator<Item = AnyElement> {
        let header = div()
            .px(px(8.))
            .pb(px(6.))
            .when(section == Section::Cloud, |d| d.pt(px(16.)))
            .typeset(t.type_scale.section_header)
            .text_color(t.text_secondary)
            .child(section_title(section))
            .into_any_element();
        let rows = Category::ALL.into_iter().map(move |category| {
            let title = category_title(category);
            let on = self.section == section && self.category == category;
            let (a11y, key) = match section {
                Section::Local => (
                    fl!("gallery-sidebar-a11y-local", title = title.clone()),
                    "category",
                ),
                Section::Cloud => (
                    fl!("gallery-sidebar-a11y-cloud", title = title.clone()),
                    "cloud",
                ),
            };
            div()
                .id(SharedString::from(format!("{key}-{category:?}")))
                .accessible(Role::Tab, a11y)
                .aria_selected(on)
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(SIDEBAR_ROW))
                .px(px(8.))
                .rounded(t.metrics.button_radius)
                .text_size(px(13.))
                .text_color(t.text)
                .when(on, |d| d.bg(t.hover_fill))
                .when(!on, |d| d.hover(|s| s.bg(t.bordered_fill)))
                .child(
                    Icon::new(category_icon(section, category))
                        .size(px(15.))
                        .text_color(t.accent),
                )
                .child(div().flex_1().truncate().child(title))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(t.text_secondary)
                        .child(self.count_in(section, category).to_string()),
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.set_section(section, category, cx)),
                )
                .into_any_element()
        });
        std::iter::once(header).chain(rows.collect::<Vec<_>>())
    }

    fn sidebar(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let local: Vec<AnyElement> = self.sidebar_rows(Section::Local, t, cx).collect();
        let cloud: Vec<AnyElement> = self.sidebar_rows(Section::Cloud, t, cx).collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .bg(t.inspector)
            .border_r_1()
            .border_color(t.border)
            .px(px(10.))
            .pt(px(16.))
            .gap(px(2.))
            .children(local)
            .children(cloud)
            .into_any_element()
    }

    fn status(&self, t: &Tokens) -> impl IntoElement {
        let picked = self.selection.len();
        let selected = self
            .selected_ids()
            .first()
            .filter(|_| picked == 1)
            .and_then(|id| self.item(*id));
        let bytes: u64 = self.shown.iter().map(|i| i.bytes).sum();
        let count = fl!("gallery-status-count", count = self.shown.len());
        let count = if bytes > 0 {
            format!("{count} · {}", model::bytes_text(bytes))
        } else {
            count
        };
        let share = selected
            .and_then(|i| i.share.as_ref())
            .map(|r| shared::label(r, OffsetDateTime::now_utc(), false));
        let selected = match picked {
            0 | 1 => selected.map(|i| i.name.clone()),
            n => Some(fl!("gallery-status-selected", count = n)),
        };
        let crumb = |text: String| div().truncate().child(text);
        let chevron = || {
            Icon::new(IconName::ChevronRight)
                .size(px(10.))
                .text_color(t.text_tertiary)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(16.))
            .py(px(9.))
            .border_t_1()
            .border_color(t.border)
            .bg(t.inspector)
            .text_size(px(11.))
            .text_color(t.text_secondary)
            .child(Icon::new(section_icon(self.section)).size(px(12.)))
            .child(crumb(section_title(self.section)))
            .child(chevron())
            .child(crumb(category_title(self.category)))
            .when_some(selected, |d, name| d.child(chevron()).child(crumb(name)))
            .when_some(share, |d, label| {
                d.child(Icon::new(IconName::Cloud).size(px(12.)).ml(px(6.)))
                    .child(div().flex_none().child(label))
            })
            .child(div().flex_1())
            .child(count)
    }

    fn banner(&self, t: &Tokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let message = self.error.clone()?;
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .mx(px(16.))
                .mt(px(12.))
                .px(px(12.))
                .py(px(8.))
                .rounded(t.metrics.tile_radius)
                .bg(t.destructive.opacity(0.12))
                .border_1()
                .border_color(t.destructive.opacity(0.4))
                .text_size(px(12.))
                .text_color(t.text)
                .child(
                    Icon::new(IconName::CircleAlert)
                        .size(px(14.))
                        .text_color(t.destructive),
                )
                .child(div().flex_1().child(message))
                .child(
                    div()
                        .id("dismiss-error")
                        .accessible(Role::Button, fl!("gallery-banner-dismiss"))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(t.metrics.button_radius)
                        .bg(t.bordered_fill)
                        .hover(|s| s.bg(t.hover_fill))
                        .child(fl!("gallery-banner-dismiss"))
                        .on_click(cx.listener(|this, _, _, cx| this.dismiss_error(cx))),
                )
                .into_any_element(),
        )
    }

    fn content(&mut self, t: &Tokens, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.shown.is_empty() {
            return cells::empty_state(t, self.query.trim().is_empty(), self.section, cx)
                .into_any_element();
        }
        self.fit(window.viewport_size().width.as_f32() - SIDEBAR_WIDTH, cx);
        let list = v_virtual_list(
            cx.entity(),
            "gallery-items",
            self.layout.sizes.clone(),
            |this, rows: Range<usize>, window, cx| {
                let t = tokens(cx).clone();
                this.request_thumbs(this.layout.items_in(rows.clone()), cx);
                this.layout
                    .rows
                    .get(rows)
                    .unwrap_or_default()
                    .iter()
                    .map(|row| match (row, this.view) {
                        (Row::Header(group), _) => cells::group_header(&t, *group),
                        (Row::Items(items), ViewMode::Icons) => {
                            cells::grid_row(this, items.clone(), window, cx)
                        }
                        (Row::Items(items), ViewMode::List) => {
                            list::row(this, items.start, window, cx)
                        }
                    })
                    .collect::<Vec<_>>()
            },
        )
        .track_scroll(&self.scroll);
        let list = match self.view {
            ViewMode::Icons => list.p(px(model::GRID_PADDING)),
            ViewMode::List => list.px(px(LIST_PADDING)),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .when(self.view == ViewMode::List, |d| {
                d.child(list::header(self, t, cx))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .child(self.marquee_layer(t, cx)),
            )
            .into_any_element()
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let banner = self.banner(&t, cx);
        let content = self.content(&t, window, cx);
        let sidebar = self.sidebar(&t, cx);
        let toolbar = self.toolbar(&t, window, cx);
        let wheel = self.wheel_zoom(cx);
        let preview = self.preview_layer(&t, cx);
        div()
            .size_full()
            .flex()
            .font_family(UI_FONT)
            .bg(t.window)
            .text_color(t.text)
            .child(sidebar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(toolbar)
                    .children(banner)
                    .child(
                        div()
                            .id("gallery-content")
                            .accessible(Role::Grid, category_title(self.category))
                            .track_focus(&self.focus)
                            .on_key_down(cx.listener(Self::on_key))
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(content)
                            .when(self.view == ViewMode::Icons, |d| d.child(wheel))
                            .children(preview)
                            .children(self.toast_layer()),
                    )
                    .child(self.status(&t)),
            )
    }
}
