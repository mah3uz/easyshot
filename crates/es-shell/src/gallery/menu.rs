use super::model::MediaKind;
use super::shared::ShareAction;
use super::view::Gallery;
use crate::strings::fl;
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::{App, Context, WeakEntity};
use uuid::Uuid;

fn share_entry(action: ShareAction) -> MenuEntry {
    let entry = |label: String, icon| MenuEntry::new(label).icon(icon);
    match action {
        ShareAction::CopyLink => entry(fl!("gallery-menu-copy-link"), IconName::Link),
        ShareAction::OpenLink => entry(fl!("gallery-menu-open-link"), IconName::Cloud),
        ShareAction::CopyFileLink => entry(fl!("gallery-menu-copy-file-link"), IconName::Copy),
        ShareAction::Delete => MenuEntry::removing(fl!("gallery-menu-delete-cloud")),
        ShareAction::Remove => entry(fl!("gallery-menu-remove-expired"), IconName::X),
    }
}

/// The view is read as the menu opens, so it offers what holds then.
pub(super) fn from_view(
    view: &WeakEntity<Gallery>,
    menu: impl Fn(&mut Gallery, &mut Context<Gallery>) -> Menu + 'static,
) -> impl Fn(&mut App) -> Menu + 'static {
    let view = view.clone();
    move |cx| view.update(cx, &menu).unwrap_or_default()
}

impl Gallery {
    pub(super) fn item_menu(&mut self, id: Uuid, cx: &mut Context<Self>) -> Menu {
        self.pick_for_menu(id, cx);
        let Some(offer) = self.offer(id) else {
            return Menu::new();
        };
        if self.selection.len() > 1 {
            return self.bulk_menu(offer.cloud, cx);
        }
        let (kind, local) = (offer.kind, offer.local);
        let (links, ending): (Vec<ShareAction>, Vec<ShareAction>) = offer
            .share
            .iter()
            .partition(|a| !matches!(a, ShareAction::Delete | ShareAction::Remove));
        let share = |action: ShareAction| {
            share_entry(action).on_click(cx.listener(move |g, _, window, cx| {
                g.share_action(id, action, window, cx);
            }))
        };
        let open = MenuEntry::new(fl!("gallery-menu-open"))
            .icon(IconName::SquareArrowOutUpRight)
            .disabled(!local)
            .on_click(cx.listener(move |g, _, _, cx| g.open(id, cx)));
        let edit = MenuEntry::new(fl!("gallery-menu-edit"))
            .icon(IconName::Pencil)
            .disabled(!local || kind != MediaKind::Screenshot)
            .on_click(cx.listener(move |g, _, _, cx| g.edit(id, cx)));
        let mut menu = Menu::new();
        if !offer.import {
            menu = menu.items([open, edit]);
        }
        if kind == MediaKind::Screenshot && !offer.cloud {
            let rename = MenuEntry::new(fl!("gallery-menu-rename"))
                .icon(IconName::PencilLine)
                .on_click(cx.listener(|g, _, window, cx| g.ask_rename(window, cx)));
            menu = menu.item(rename);
        }
        if kind == MediaKind::Video {
            let words = match offer.edited {
                true => fl!("gallery-menu-continue-editing"),
                false => fl!("gallery-menu-open-studio"),
            };
            let studio = MenuEntry::new(words)
                .icon(IconName::Film)
                .disabled(!local)
                .on_click(cx.listener(move |g, _, _, cx| g.open_studio(id, cx)));
            menu = menu.item(studio);
        }
        if !offer.cloud && !offer.import {
            let copy = MenuEntry::new(fl!("gallery-menu-copy"))
                .icon(IconName::Copy)
                .on_click(cx.listener(|g, _, _, cx| g.copy_selected(cx)));
            let save = MenuEntry::new(fl!("gallery-menu-save"))
                .icon(IconName::Download)
                .on_click(cx.listener(|g, _, _, cx| g.save_selected(cx)));
            menu = menu.separator().items([copy, save]);
        }
        let reveal = MenuEntry::new(fl!("gallery-menu-reveal"))
            .icon(IconName::FolderOpen)
            .disabled(!local)
            .on_click(cx.listener(move |g, _, _, cx| g.show_in_folder(id, cx)));
        let trash = (!offer.cloud).then(|| {
            MenuEntry::removing(fl!("gallery-menu-trash"))
                .on_click(cx.listener(move |g, _, _, cx| g.trash(&[id], cx)))
        });
        menu.item(reveal)
            .separator()
            .items(links.into_iter().map(share))
            .separator()
            .items(ending.into_iter().map(share))
            .items(trash)
    }

    fn bulk_menu(&self, cloud: bool, cx: &mut Context<Self>) -> Menu {
        let count = self.selection.len();
        let copy = cx.listener(|g, _, _, cx| g.copy_selected(cx));
        let menu = if cloud {
            let links = MenuEntry::new(fl!("gallery-bulk-copy-links")).icon(IconName::Link);
            Menu::new().item(links.on_click(copy))
        } else {
            let words = fl!("gallery-bulk-menu-copy", count = count);
            let copy = MenuEntry::new(words).icon(IconName::Copy).on_click(copy);
            let save = MenuEntry::new(fl!("gallery-menu-save"))
                .icon(IconName::Download)
                .on_click(cx.listener(|g, _, _, cx| g.save_selected(cx)));
            let reveal = MenuEntry::new(fl!("gallery-menu-reveal"))
                .icon(IconName::FolderOpen)
                .on_click(cx.listener(|g, _, _, cx| g.show_selected_in_folder(cx)));
            Menu::new().items([copy, save, reveal])
        };
        let words = if cloud {
            fl!("gallery-bulk-menu-delete-cloud", count = count)
        } else {
            fl!("gallery-bulk-menu-trash", count = count)
        };
        let delete = MenuEntry::removing(words)
            .on_click(cx.listener(|g, _, window, cx| g.delete_selected(window, cx)));
        menu.separator().item(delete)
    }
}
