use super::{Act, Inspector, Named, short};
use crate::strings::fl;
use es_ui::components::menu::MOST_ROWS;
use es_ui::components::{Menu, MenuEntry, OpenMenu};
use es_ui::icons::IconName;
use gpui::{Context, Window};
use uuid::Uuid;

fn choices(
    names: &[Named],
    checked: Option<Uuid>,
    act: Act,
    cx: &mut Context<Inspector>,
) -> Vec<MenuEntry> {
    let choice = |named: &Named| {
        let id = named.id;
        MenuEntry::new(short(&named.name))
            .checked(checked == Some(id))
            .on_click(cx.listener(move |this, _, window, cx| act(this, id, window, cx)))
    };
    names.iter().map(choice).collect()
}

fn under(label: String, choices: Vec<MenuEntry>) -> MenuEntry {
    MenuEntry::submenu(label, Menu::new().items(choices))
}

impl Inspector {
    pub fn open_looks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        self.read_looks();
        let names: Vec<Named> = self.looks.known.iter().map(|k| k.named.clone()).collect();
        let saved: Vec<Named> = names.iter().filter(|n| !n.id.is_nil()).cloned().collect();
        let in_use = self.look_in_use(&document, cx).map(|named| named.id);
        let can_edit = self.can_edit(cx);
        let looks = choices(&names, in_use, Inspector::use_look, cx);
        let looks = looks.into_iter().map(|look| look.disabled(!can_edit));
        let menu = match names.len() > MOST_ROWS {
            true => Menu::new().item(under(fl!("studio-looks"), looks.collect())),
            false => Menu::new().items(looks),
        };
        let new = MenuEntry::new(fl!("studio-look-save"))
            .icon(IconName::Plus)
            .on_click(cx.listener(|this, _, window, cx| this.name_look(None, window, cx)));
        let mut menu = menu.separator().item(new);
        if !saved.is_empty() {
            let mut change = |label: String, act: Act| under(label, choices(&saved, None, act, cx));
            let update = change(fl!("studio-look-update"), Inspector::update_look);
            let rename = change(fl!("studio-menu-rename"), Inspector::rename_look);
            let delete = change(fl!("studio-look-delete"), Inspector::ask_to_delete);
            let for_new = Some(self.looks.for_new);
            let for_new = choices(&names, for_new, Inspector::set_look_for_new, cx);
            menu = menu
                .item(update.icon(IconName::RefreshCw))
                .item(rename.icon(IconName::Pencil))
                .item(delete.icon(IconName::Trash))
                .separator()
                .item(under(fl!("studio-look-for-new"), for_new));
        }
        let back = self.looks.button.clone();
        let closed = |this: &mut Self| this.looks.menu = None;
        self.looks.menu = Some(OpenMenu::new(menu, None, back, closed, window, cx));
    }
}
