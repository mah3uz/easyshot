use super::cells::menu_button;
use super::menu::from_view;
use super::model::{self, Section, SortOrder, ViewMode};
use super::render::category_title;
use super::view::Gallery;
use crate::strings::fl;
use es_ui::{
    components::{HasMenu, IconButton, Menu, MenuEntry, Segment, Segmented},
    icons::IconName,
    tokens::{Tokens, Typeset},
};
use gpui::{
    Anchor, AnyElement, Context, IntoElement, ParentElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_component::{Sizable, input::Input};

const TOOLBAR_HEIGHT: f32 = 52.;
const SEARCH_WIDTH: f32 = 200.;

fn sort_title(sort: SortOrder) -> String {
    match sort {
        SortOrder::Name => fl!("gallery-sort-name"),
        SortOrder::NameReversed => fl!("gallery-sort-name-reversed"),
        SortOrder::Kind => fl!("gallery-sort-kind"),
        SortOrder::KindReversed => fl!("gallery-sort-kind-reversed"),
        SortOrder::NewestFirst => fl!("gallery-sort-newest"),
        SortOrder::OldestFirst => fl!("gallery-sort-oldest"),
        SortOrder::LargestFirst => fl!("gallery-sort-largest"),
        SortOrder::SmallestFirst => fl!("gallery-sort-smallest"),
    }
}

impl Gallery {
    fn sort_menu(&mut self, cx: &mut Context<Self>) -> Menu {
        Menu::new().items(SortOrder::ALL.into_iter().map(|order| {
            MenuEntry::new(sort_title(order))
                .checked(order == self.sort)
                .on_click(cx.listener(move |g, _, _, cx| g.set_sort(order, cx)))
        }))
    }

    fn more_menu(&mut self, cx: &mut Context<Self>) -> Menu {
        let nothing = self.shown.is_empty();
        let all = MenuEntry::new(fl!("gallery-more-select-all"))
            .icon(IconName::CircleCheck)
            .disabled(nothing)
            .on_click(cx.listener(|g, _, window, cx| {
                g.focus.focus(window, cx);
                g.select_all(cx);
            }));
        let expired = (self.section == Section::Cloud).then(|| {
            MenuEntry::new(fl!("gallery-more-remove-expired"))
                .icon(IconName::X)
                .disabled(self.expired_shares().is_empty())
                .on_click(cx.listener(|g, _, window, cx| g.ask_remove_expired(window, cx)))
        });
        let delete = MenuEntry::removing(fl!("gallery-more-delete-all"))
            .disabled(nothing)
            .on_click(cx.listener(|g, _, window, cx| g.ask_delete_all(window, cx)));
        Menu::new()
            .item(all)
            .separator()
            .items(expired)
            .item(delete)
    }

    fn selection_summary(&self) -> String {
        let count = fl!("gallery-status-selected", count = self.selection.len());
        match self.picked_items().map(|i| i.bytes).sum() {
            0 => count,
            bytes => format!("{count} · {}", model::bytes_text(bytes)),
        }
    }

    fn selection_actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        type Act = fn(&mut Gallery, &mut Window, &mut Context<Gallery>);
        let mut actions: Vec<(&'static str, IconName, String, Act)> = Vec::new();
        if self.section == Section::Cloud {
            actions.push((
                "bulk-copy",
                IconName::Link,
                fl!("gallery-bulk-copy-links"),
                |g, _, cx| g.copy_selected(cx),
            ));
        } else {
            actions.extend([
                (
                    "bulk-copy",
                    IconName::Copy,
                    fl!("gallery-bulk-copy"),
                    (|g, _, cx| g.copy_selected(cx)) as Act,
                ),
                (
                    "bulk-save",
                    IconName::Download,
                    fl!("gallery-menu-save"),
                    |g, _, cx| g.save_selected(cx),
                ),
                (
                    "bulk-folder",
                    IconName::FolderOpen,
                    fl!("gallery-menu-reveal"),
                    |g, _, cx| g.show_selected_in_folder(cx),
                ),
            ]);
        }
        actions.push((
            "bulk-delete",
            IconName::Trash,
            fl!("gallery-bulk-delete"),
            |g, window, cx| g.delete_selected(window, cx),
        ));
        actions.push((
            "bulk-clear",
            IconName::X,
            fl!("gallery-bulk-clear"),
            |g, _, cx| g.clear_selection(cx),
        ));
        actions
            .into_iter()
            .map(|(id, icon, label, act)| {
                IconButton::new(id, icon, label)
                    .size(px(28.), px(15.))
                    .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
                    .into_any_element()
            })
            .collect()
    }

    pub(super) fn toolbar(
        &self,
        t: &Tokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity().downgrade();
        let switched = view.clone();
        let switcher = Segmented::new(
            "view-mode",
            fl!("gallery-view-help"),
            [
                Segment::icon(IconName::Grid2x2, fl!("gallery-view-icons")),
                Segment::icon(IconName::List, fl!("gallery-view-list")),
            ],
        )
        .selected(match self.view {
            ViewMode::Icons => 0,
            ViewMode::List => 1,
        })
        .height(px(26.))
        .on_select(move |index, _, cx| {
            let mode = if index == 0 {
                ViewMode::Icons
            } else {
                ViewMode::List
            };
            let _ = switched.update(cx, |this, cx| this.set_view(mode, cx));
        });
        let sort = menu_button("sort", IconName::ArrowUpDown, fl!("gallery-sort-help"), t);
        let sort = sort.drop_menu(Anchor::TopLeft, from_view(&view, Gallery::sort_menu));
        let refresh = IconButton::new("refresh", IconName::RefreshCw, fl!("gallery-refresh-help"))
            .size(px(28.), px(15.))
            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
        let more = menu_button(
            "more",
            IconName::CircleEllipsis,
            fl!("gallery-more-help"),
            t,
        );
        let more = more.drop_menu(Anchor::TopLeft, from_view(&view, Gallery::more_menu));
        let several = self.selection.len() > 1;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(TOOLBAR_HEIGHT))
            .px(px(16.))
            .border_b_1()
            .border_color(t.border)
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .typeset(t.type_scale.title)
                    .text_size(px(15.))
                    .text_color(t.text)
                    .child(if several {
                        self.selection_summary()
                    } else {
                        category_title(self.category)
                    }),
            )
            .when(several, |d| d.children(self.selection_actions(cx)))
            .when(!several, |d| {
                d.when(self.view == ViewMode::Icons, |d| {
                    d.child(self.size_slider(t, window, cx))
                })
                .child(div().flex_none().w(px(76.)).child(switcher))
                .child(sort)
                .child(refresh)
                .child(more)
            })
            .child(
                div()
                    .w(px(SEARCH_WIDTH))
                    .child(Input::new(&self.search).small().cleanable(true)),
            )
            .into_any_element()
    }
}
