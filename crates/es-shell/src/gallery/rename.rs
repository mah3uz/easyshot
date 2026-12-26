use super::model::MediaKind;
use super::view::Gallery;
use crate::strings::fl;
use gpui::{App, AppContext, Context, ParentElement, Window};
use gpui_component::{
    WindowExt,
    input::{Input, InputEvent, InputState},
};
use std::rc::Rc;
use uuid::Uuid;

impl Gallery {
    /// Changes the name shown for a screenshot; the file keeps its own.
    pub fn rename(&mut self, id: Uuid, name: &str, cx: &mut Context<Self>) {
        let name = name.trim().to_owned();
        if name.is_empty() || self.item(id).is_none_or(|i| i.name == name) {
            return;
        }
        let renamed = self
            .history
            .update(cx, |history, cx| history.rename(id, &name, cx));
        if let Err(error) = renamed {
            self.error = Some(error.to_string());
            cx.notify();
        }
    }

    /// Asks for a new name for the one screenshot selected.
    pub fn ask_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [id] = self.selected_ids()[..] else {
            return;
        };
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if item.kind != MediaKind::Screenshot {
            return;
        }
        let name = item.name.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let (view, typed) = (cx.entity().downgrade(), input.clone());
        let save: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| {
            let name = typed.read(cx).value().to_string();
            let _ = view.update(cx, |this, cx| this.rename(id, &name, cx));
        });
        let entered = save.clone();
        let on_enter = Rc::new(window.subscribe(&input, cx, move |_, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                entered(cx);
                window.close_dialog(cx);
            }
        }));
        let field = input.clone();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (save, on_enter) = (save.clone(), on_enter.clone());
            dialog
                .title(fl!("gallery-rename-title"))
                .description(fl!("gallery-rename-message"))
                .child(Input::new(&field))
                .ok_text(fl!("gallery-rename-confirm"))
                .cancel_text(fl!("gallery-cancel"))
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    let _keep = &on_enter;
                    save(cx);
                    true
                })
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}
