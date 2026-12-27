use super::model::MediaKind;
use super::shared::ShareAction;
use super::view::Gallery;
use crate::strings::fl;
use es_ui::icons::IconName;
use gpui::{Context, WeakEntity, Window, prelude::FluentBuilder};
use gpui_component::{
    Icon,
    menu::{PopupMenu, PopupMenuItem},
};
use uuid::Uuid;

fn share_entry(action: ShareAction) -> (String, IconName) {
    match action {
        ShareAction::CopyLink => (fl!("gallery-menu-copy-link"), IconName::Link),
        ShareAction::OpenLink => (fl!("gallery-menu-open-link"), IconName::Cloud),
        ShareAction::CopyFileLink => (fl!("gallery-menu-copy-file-link"), IconName::Copy),
        ShareAction::Delete => (fl!("gallery-menu-delete-cloud"), IconName::Trash),
        ShareAction::Remove => (fl!("gallery-menu-remove-expired"), IconName::X),
    }
}

fn bulk_menu(menu: PopupMenu, view: &WeakEntity<Gallery>, count: usize, cloud: bool) -> PopupMenu {
    let act = |label: String, icon, f: fn(&mut Gallery, &mut Window, &mut Context<Gallery>)| {
        let view = view.clone();
        PopupMenuItem::new(label)
            .icon(Icon::new(icon))
            .on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| f(this, window, cx));
            })
    };
    let menu = if cloud {
        menu.item(act(
            fl!("gallery-bulk-copy-links"),
            IconName::Link,
            |g, _, cx| g.copy_selected(cx),
        ))
    } else {
        menu.item(act(
            fl!("gallery-bulk-menu-copy", count = count),
            IconName::Copy,
            |g, _, cx| g.copy_selected(cx),
        ))
        .item(act(
            fl!("gallery-menu-save"),
            IconName::Download,
            |g, _, cx| g.save_selected(cx),
        ))
        .item(act(
            fl!("gallery-menu-reveal"),
            IconName::FolderOpen,
            |g, _, cx| g.show_selected_in_folder(cx),
        ))
    };
    let delete = if cloud {
        fl!("gallery-bulk-menu-delete-cloud", count = count)
    } else {
        fl!("gallery-bulk-menu-trash", count = count)
    };
    menu.separator()
        .item(act(delete, IconName::Trash, |g, window, cx| {
            g.delete_selected(window, cx)
        }))
}

/// Read as the menu opens, so it offers what the item allows now.
pub(super) fn item_menu(
    menu: PopupMenu,
    view: &WeakEntity<Gallery>,
    id: Uuid,
    cx: &Context<PopupMenu>,
) -> PopupMenu {
    let Some(offer) = view.upgrade().and_then(|v| v.read(cx).offer(id)) else {
        return menu;
    };
    let act = |label: String,
               icon: IconName,
               f: fn(&mut Gallery, Uuid, &mut Window, &mut Context<Gallery>)| {
        let view = view.clone();
        PopupMenuItem::new(label)
            .icon(Icon::new(icon))
            .on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| f(this, id, window, cx));
            })
    };
    let share =
        |menu: PopupMenu, action: &ShareAction| {
            let (label, icon) = share_entry(*action);
            let (view, action) = (view.clone(), *action);
            menu.item(PopupMenuItem::new(label).icon(Icon::new(icon)).on_click(
                move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| this.share_action(id, action, window, cx));
                },
            ))
        };
    let count = view.upgrade().map_or(0, |v| v.read(cx).selection.len());
    if count > 1 {
        return bulk_menu(menu, view, count, offer.cloud);
    }
    let (kind, local) = (offer.kind, offer.local);
    let (links, ending): (Vec<ShareAction>, Vec<ShareAction>) = offer
        .share
        .iter()
        .partition(|a| !matches!(a, ShareAction::Delete | ShareAction::Remove));
    let menu = menu
        .item(
            act(
                fl!("gallery-menu-open"),
                IconName::SquareArrowOutUpRight,
                |g, id, _, cx| g.open(id, cx),
            )
            .disabled(!local),
        )
        .item(
            act(
                fl!("gallery-menu-edit"),
                IconName::Pencil,
                |g, id, _, cx| g.edit(id, cx),
            )
            .disabled(!local || kind != MediaKind::Screenshot),
        )
        .when(kind == MediaKind::Screenshot && !offer.cloud, |menu| {
            menu.item(act(
                fl!("gallery-menu-rename"),
                IconName::PencilLine,
                |g, _, window, cx| g.ask_rename(window, cx),
            ))
        })
        .when(kind == MediaKind::Video, |menu| {
            let words = match offer.edited {
                true => fl!("gallery-menu-continue-editing"),
                false => fl!("gallery-menu-open-studio"),
            };
            menu.item(
                act(words, IconName::Film, |g, id, _, cx| g.open_studio(id, cx)).disabled(!local),
            )
        })
        .when(!offer.cloud, |menu| {
            menu.separator()
                .item(act(
                    fl!("gallery-menu-copy"),
                    IconName::Copy,
                    |g, _, _, cx| g.copy_selected(cx),
                ))
                .item(act(
                    fl!("gallery-menu-save"),
                    IconName::Download,
                    |g, _, _, cx| g.save_selected(cx),
                ))
        })
        .item(
            act(
                fl!("gallery-menu-reveal"),
                IconName::FolderOpen,
                |g, id, _, cx| g.show_in_folder(id, cx),
            )
            .disabled(!local),
        )
        .when(!links.is_empty(), |menu| menu.separator());
    let menu = links.iter().fold(menu, share);
    let menu = menu.when(!ending.is_empty() || !offer.cloud, |menu| menu.separator());
    ending.iter().fold(menu, share).when(!offer.cloud, |menu| {
        menu.item(act(
            fl!("gallery-menu-trash"),
            IconName::Trash,
            |g, id, _, cx| g.trash(&[id], cx),
        ))
    })
}
