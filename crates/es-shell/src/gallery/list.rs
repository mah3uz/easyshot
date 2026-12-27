use super::cells::{art, checkbox, click, draggable, item_checkbox, kind_title};
use super::edited;
use super::layout::{LIST_PADDING, LIST_ROW};
use super::menu::item_menu;
use super::model::{self, SortOrder};
use super::shared;
use super::view::Gallery;
use crate::strings::fl;
use es_ui::{
    a11y::{Accessible, Role, Toggled},
    components::Tip,
    icons::IconName,
    theme::tokens,
    tokens::Tokens,
};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window, div, percentage, prelude::FluentBuilder,
    px, transparent_black,
};
use gpui_component::{Icon, menu::ContextMenuExt};
use time::OffsetDateTime;

const ART: f32 = 24.;
const DATE_COLUMN: f32 = 130.;
const SIZE_COLUMN: f32 = 70.;
const DIMENSIONS_COLUMN: f32 = 92.;
const KIND_COLUMN: f32 = 96.;
const NAME_MIN: f32 = 140.;
/// Below this width the names need the room more than the dimensions do.
const DIMENSIONS_FROM: f32 = 700.;

fn shows_dimensions(gallery: &Gallery) -> bool {
    gallery.layout.spec.width >= DIMENSIONS_FROM
}

fn column(id: &'static str, label: &str) -> Stateful<Div> {
    div()
        .id(id)
        .accessible(Role::ColumnHeader, label.to_owned())
        .px(px(6.))
        .truncate()
}

fn sort_column(
    gallery: &Gallery,
    t: &Tokens,
    id: &'static str,
    label: String,
    first: SortOrder,
    cx: &mut Context<Gallery>,
) -> Stateful<Div> {
    let on = gallery.sort == first || gallery.sort == first.reversed();
    let next = if gallery.sort == first {
        first.reversed()
    } else {
        first
    };
    let rising = matches!(
        gallery.sort,
        SortOrder::Name | SortOrder::Kind | SortOrder::OldestFirst | SortOrder::SmallestFirst
    );
    column(id, &label)
        .flex()
        .items_center()
        .gap(px(3.))
        .when(on, |d| d.text_color(t.text))
        .hover(|s| s.text_color(t.text))
        .child(label)
        .when(on, |d| {
            d.child(
                Icon::new(IconName::ChevronDown)
                    .size(px(10.))
                    .when(rising, |i| i.rotate(percentage(0.5))),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| this.set_sort(next, cx)))
}

pub fn header(gallery: &Gallery, t: &Tokens, cx: &mut Context<Gallery>) -> impl IntoElement {
    let picked = gallery.selection.len();
    let state = match picked {
        0 => Toggled::False,
        n if n == gallery.shown.len() => Toggled::True,
        _ => Toggled::Mixed,
    };
    let everything = checkbox(
        t,
        "check-all".into(),
        fl!("gallery-more-select-all"),
        state,
        None,
    )
    .on_click(cx.listener(|this, _, window, cx| {
        this.focus.focus(window, cx);
        if this.selection.len() == this.shown.len() {
            this.clear_selection(cx);
        } else {
            this.select_all(cx);
        }
    }));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(28.))
        .mx(px(LIST_PADDING))
        .px(px(6.))
        .border_b_1()
        .border_color(t.border)
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(t.text_secondary)
        .child(everything)
        .child(div().flex_none().w(px(ART)))
        .child(
            sort_column(
                gallery,
                t,
                "column-name",
                fl!("gallery-column-name"),
                SortOrder::Name,
                cx,
            )
            .flex_1()
            .min_w(px(NAME_MIN)),
        )
        .child(
            sort_column(
                gallery,
                t,
                "column-date",
                fl!("gallery-column-date"),
                SortOrder::NewestFirst,
                cx,
            )
            .flex_none()
            .w(px(DATE_COLUMN)),
        )
        .child(
            sort_column(
                gallery,
                t,
                "column-size",
                fl!("gallery-column-size"),
                SortOrder::LargestFirst,
                cx,
            )
            .flex_none()
            .w(px(SIZE_COLUMN)),
        )
        .when(shows_dimensions(gallery), |d| {
            let label = fl!("gallery-column-dimensions");
            d.child(
                column("column-dimensions", &label)
                    .flex_none()
                    .w(px(DIMENSIONS_COLUMN))
                    .child(label),
            )
        })
        .child(
            sort_column(
                gallery,
                t,
                "column-kind",
                fl!("gallery-column-kind"),
                SortOrder::Kind,
                cx,
            )
            .flex_none()
            .w(px(KIND_COLUMN)),
        )
}

pub fn row(
    gallery: &Gallery,
    index: usize,
    window: &Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = tokens(cx).clone();
    let Some(item) = gallery.shown.get(index) else {
        return div().into_any_element();
    };
    let id = item.id;
    let on = gallery.selection.contains(id);
    let ring = gallery.shows_cursor(id, window);
    let group = SharedString::from(format!("row-{id}"));
    let checkbox = item_checkbox(gallery, &t, item, &group, cx);
    let view = cx.entity().downgrade();
    let menu_view = view.clone();
    let kind = item.kind;
    let date = es_store::datefmt::format(item.created_at, &fl!("gallery-date-pattern"));
    let full = es_store::datefmt::format(item.created_at, &fl!("gallery-date-full-pattern"));
    let (text, secondary) = if on {
        (t.on_accent, t.on_accent)
    } else {
        (t.text, t.text_secondary)
    };
    let ring_colour = match (ring, on) {
        (false, _) => transparent_black(),
        (true, true) => t.on_accent,
        (true, false) => t.accent,
    };
    let cell = |width: f32| {
        div()
            .flex_none()
            .w(px(width))
            .px(px(6.))
            .truncate()
            .text_color(secondary)
    };
    let name = div()
        .id(SharedString::from(format!("name-{id}")))
        .flex_1()
        .min_w(px(NAME_MIN))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(art(
            &t,
            item,
            gallery.thumbs.get(&item.file),
            ART,
            false,
            false,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(6.))
                .flex()
                .text_color(text)
                .child(div().min_w_0().truncate().child(item.name.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_color(secondary)
                        .child(item.extension_suffix()),
                )
                .when(gallery.is_edited(id), |d| {
                    let mark = edited::mark(id, secondary, true);
                    d.child(mark.pl(px(10.)).text_size(px(11.)))
                })
                .when_some(item.share.as_ref(), |d, record| {
                    d.child(shared::list_mark(
                        record,
                        secondary,
                        OffsetDateTime::now_utc(),
                    ))
                }),
        );
    div()
        .id(group.clone())
        .group(group)
        .accessible(Role::Row, item.name.clone())
        .aria_selected(on)
        .flex()
        .items_center()
        .gap(px(8.))
        .w_full()
        .h(px(LIST_ROW))
        .px(px(4.))
        .border(t.metrics.focus_ring)
        .border_color(ring_colour)
        .rounded(px(5.))
        .text_size(px(13.))
        .when(gallery.trashing.contains(&id), |d| d.opacity(0.4))
        .when(on, |d| d.bg(t.accent))
        .when(!on && index % 2 == 1, |d| d.bg(t.bordered_fill))
        .when(!on, |d| d.hover(|s| s.bg(t.hover_fill)))
        .child(checkbox)
        .child(draggable(name, &view, id))
        .child(
            cell(DATE_COLUMN)
                .id(SharedString::from(format!("date-{id}")))
                .tip(full)
                .child(date),
        )
        .child(cell(SIZE_COLUMN).children((item.bytes > 0).then(|| model::bytes_text(item.bytes))))
        .when(shows_dimensions(gallery), |d| {
            d.child(cell(DIMENSIONS_COLUMN).children(item.dimensions()))
        })
        .child(cell(KIND_COLUMN).child(match item.duration_secs {
            Some(secs) => format!("{} · {}", kind_title(kind), model::duration_text(secs)),
            None => kind_title(kind),
        }))
        .on_click(move |event, window, cx| click(&view, id, event, window, cx))
        .context_menu(move |menu, _, cx| {
            let _ = menu_view.update(cx, |this, cx| this.pick_for_menu(id, cx));
            item_menu(menu, &menu_view, id, cx)
        })
        .into_any_element()
}
