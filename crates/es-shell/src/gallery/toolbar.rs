use super::cells::MenuButton;
use super::model::{self, Section, SortOrder, ViewMode};
use super::render::category_title;
use super::view::Gallery;
use crate::strings::fl;
use es_ui::{
    components::{IconButton, Segment, Segmented},
    icons::IconName,
    tokens::{Tokens, Typeset},
};
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_component::{
    Icon, Sizable,
    input::Input,
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
};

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

fn more_menu(menu: PopupMenu, view: &WeakEntity<Gallery>, cx: &Context<PopupMenu>) -> PopupMenu {
    let Some(gallery) = view.upgrade() else {
        return menu;
    };
    let gallery = gallery.read(cx);
    let nothing = gallery.shown.is_empty();
    let cloud = gallery.section == Section::Cloud;
    let expired = !gallery.expired_shares().is_empty();
    let act = |label: String, icon, f: fn(&mut Gallery, &mut Window, &mut Context<Gallery>)| {
        let view = view.clone();
        PopupMenuItem::new(label)
            .icon(Icon::new(icon))
            .on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| f(this, window, cx));
            })
    };
    menu.item(
        act(
            fl!("gallery-more-select-all"),
            IconName::CircleCheck,
            |g, window, cx| {
                g.focus.focus(window, cx);
                g.select_all(cx);
            },
        )
        .disabled(nothing),
    )
    .separator()
    .when(cloud, |menu| {
        menu.item(
            act(
                fl!("gallery-more-remove-expired"),
                IconName::X,
                |g, window, cx| g.ask_remove_expired(window, cx),
            )
            .disabled(!expired),
        )
    })
    .item(
        act(
            fl!("gallery-more-delete-all"),
            IconName::Trash,
            |g, window, cx| g.ask_delete_all(window, cx),
        )
        .disabled(nothing),
    )
}

impl Gallery {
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
        let sort_view = view.clone();
        let more_view = view.clone();
        let current = self.sort;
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
            let _ = view.update(cx, |this, cx| this.set_view(mode, cx));
        });
        let sort = MenuButton::new("sort", IconName::ArrowUpDown, fl!("gallery-sort-help"))
            .dropdown_menu(move |mut menu, _, _| {
                for order in SortOrder::ALL {
                    let view = sort_view.clone();
                    menu = menu.item(
                        PopupMenuItem::new(sort_title(order))
                            .checked(order == current)
                            .on_click(move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| this.set_sort(order, cx));
                            }),
                    );
                }
                menu
            });
        let refresh = IconButton::new("refresh", IconName::RefreshCw, fl!("gallery-refresh-help"))
            .size(px(28.), px(15.))
            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
        let more = MenuButton::new("more", IconName::CircleEllipsis, fl!("gallery-more-help"))
            .dropdown_menu(move |menu, _, cx| more_menu(menu, &more_view, cx));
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
