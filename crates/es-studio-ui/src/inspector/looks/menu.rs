use super::{Act, Inspector, Named, OpenMenu, short};
use crate::strings::fl;
use es_ui::icons::IconName;
use gpui::{Context, DismissEvent, Entity, Focusable, Window};
use gpui_component::Icon;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use uuid::Uuid;

/// A menu with submenus cannot scroll, so more looks than this get a submenu that can.
const MANY: usize = 12;

struct Choices {
    names: Vec<Named>,
    checked: Option<Uuid>,
    can_choose: bool,
    act: Act,
}

impl Choices {
    fn add_to(&self, menu: PopupMenu, inspector: &Entity<Inspector>) -> PopupMenu {
        self.names.iter().fold(menu, |menu, Named { id, name }| {
            let (inspector, id, act) = (inspector.clone(), *id, self.act);
            let item = PopupMenuItem::new(short(name))
                .checked(self.checked == Some(id))
                .disabled(!self.can_choose)
                .on_click(move |_, window, cx| {
                    inspector.update(cx, |this, cx| act(this, id, window, cx));
                });
            menu.item(item)
        })
    }

    fn under(
        self,
        menu: PopupMenu,
        (icon, label): (Option<IconName>, String),
        inspector: &Entity<Inspector>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let inspector = inspector.clone();
        let icon = icon.map(Icon::new);
        menu.submenu_with_icon(icon, label, window, cx, move |menu, _, _| {
            self.add_to(menu.scrollable(self.names.len() > MANY), &inspector)
        })
    }
}

impl Inspector {
    pub fn open_looks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document(cx) else {
            return;
        };
        self.read_looks();
        let names: Vec<Named> = self.looks.known.iter().map(|k| k.named.clone()).collect();
        let saved: Vec<Named> = names.iter().filter(|n| !n.id.is_nil()).cloned().collect();
        let in_use = Choices {
            names: names.clone(),
            checked: self.look_in_use(&document, cx).map(|named| named.id),
            can_choose: self.can_edit(cx),
            act: Inspector::use_look,
        };
        let for_new = Choices {
            checked: Some(self.looks.for_new),
            can_choose: true,
            act: Inspector::set_look_for_new,
            names,
        };
        let changes: [(IconName, String, Act); 3] = [
            (
                IconName::RefreshCw,
                fl!("studio-look-update"),
                Inspector::update_look,
            ),
            (
                IconName::Pencil,
                fl!("studio-menu-rename"),
                Inspector::rename_look,
            ),
            (
                IconName::Trash,
                fl!("studio-look-delete"),
                Inspector::ask_to_delete,
            ),
        ];
        let (this, focus) = (cx.entity(), self.looks.button.clone());
        let menu = PopupMenu::build(window, cx, |menu, window, cx| {
            let menu = menu.action_context(focus);
            let menu = match in_use.names.len() > MANY {
                true => in_use.under(menu, (None, fl!("studio-looks")), &this, window, cx),
                false => in_use.add_to(menu, &this),
            };
            let new = this.clone();
            let new = PopupMenuItem::new(fl!("studio-look-save"))
                .icon(Icon::new(IconName::Plus))
                .on_click(move |_, window, cx| {
                    new.update(cx, |this, cx| this.name_look(None, window, cx));
                });
            let menu = menu.separator().item(new);
            if saved.is_empty() {
                return menu;
            }
            let menu = changes.into_iter().fold(menu, |menu, (icon, name, act)| {
                let choices = Choices {
                    names: saved.clone(),
                    checked: None,
                    can_choose: true,
                    act,
                };
                choices.under(menu, (Some(icon), name), &this, window, cx)
            });
            let name = (None, fl!("studio-look-for-new"));
            for_new.under(menu.separator(), name, &this, window, cx)
        });
        menu.focus_handle(cx).focus(window, cx);
        self.looks.menu = Some(OpenMenu {
            _closed: cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
                this.looks.menu = None;
                cx.notify();
            }),
            menu,
        });
        cx.notify();
    }
}
