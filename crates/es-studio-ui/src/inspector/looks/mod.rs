mod menu;

use super::Inspector;
use super::rows::{column, group, label, reason, refused};
use crate::keys::{Command, PANEL, Run};
use crate::strings::fl;
use es_model::studio::{EditDocument, Look, PresetContent, StudioPreset};
use es_project::Warning;
use es_store::Paths;
use es_store::studio_presets::{self, Entry};
use es_studio::ops::PresetApply;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton, Tip};
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, anchored, deferred, div, prelude::FluentBuilder, px,
};
use gpui_component::button::ButtonVariant;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::PopupMenu;
use gpui_component::{Icon, Sizable, WindowExt};
use uuid::Uuid;

const HEIGHT: Pixels = px(28.);
const LONGEST: usize = 44;

type Act = fn(&mut Inspector, Uuid, &mut Window, &mut Context<Inspector>);

#[derive(Clone)]
struct Named {
    id: Uuid,
    name: SharedString,
}

struct Known {
    named: Named,
    look: Look,
}

struct Naming {
    renamed: Option<Named>,
    field: Entity<InputState>,
    refused: Option<SharedString>,
    _typed: Subscription,
}

struct OpenMenu {
    menu: Entity<PopupMenu>,
    _closed: Subscription,
}

pub(super) struct Looks {
    known: Vec<Known>,
    for_new: Uuid,
    /// Tells apart looks that differ only in name.
    chosen: Uuid,
    naming: Option<Naming>,
    menu: Option<OpenMenu>,
    was_open: bool,
    button: FocusHandle,
    refused: Option<SharedString>,
    has_answered: bool,
}

fn known(paths: &Paths) -> Vec<Known> {
    let listed = studio_presets::list(paths).unwrap_or_else(|error| {
        tracing::warn!(%error, "cannot list the saved looks");
        Vec::new()
    });
    let looks = listed.into_iter().filter_map(|listed| match listed.entry {
        Entry::Usable(StudioPreset {
            id,
            name,
            content: PresetContent::Look(look),
        }) => {
            let name = match id.is_nil() {
                true => fl!("studio-preset-default"),
                false => name,
            };
            let name = name.into();
            let named = Named { id, name };
            Some(Known { named, look: *look })
        }
        _ => None,
    });
    looks.collect()
}

fn for_new(paths: &Paths) -> Uuid {
    let chosen = studio_presets::default_id(paths).unwrap_or_else(|error| {
        tracing::warn!(%error, "cannot read the look for new videos");
        None
    });
    chosen.unwrap_or_default()
}

impl Looks {
    pub fn new(paths: &Paths, cx: &mut App) -> Looks {
        Looks {
            known: known(paths),
            for_new: for_new(paths),
            chosen: Uuid::nil(),
            naming: None,
            menu: None,
            was_open: false,
            button: cx.focus_handle().tab_stop(true),
            refused: None,
            has_answered: false,
        }
    }

    pub fn stop_naming(&mut self) {
        self.naming = None;
    }

    fn named(&self, id: Uuid) -> Option<Named> {
        let mut known = self.known.iter();
        Some(known.find(|k| k.named.id == id)?.named.clone())
    }

    fn is_taken(&self, name: &str, by_other_than: Option<Uuid>) -> bool {
        let name = name.to_lowercase();
        let mut others = self
            .known
            .iter()
            .filter(|k| Some(k.named.id) != by_other_than);
        others.any(|k| k.named.name.to_lowercase() == name)
    }
}

fn not_saved(reason: String) -> String {
    fl!("studio-look-not-saved", reason = reason)
}

fn not_deleted(reason: String) -> String {
    fl!("studio-look-not-deleted", reason = reason)
}

fn short(name: &str) -> String {
    if name.chars().count() <= LONGEST {
        return name.to_owned();
    }
    let kept: String = name.chars().take(LONGEST - 1).collect();
    format!("{}…", kept.trim_end())
}

impl Inspector {
    fn look(&self, cx: &App) -> Option<Look> {
        let session = self.session.read(cx);
        Some(Look::of(session.document()?, session.dir()))
    }

    fn look_in_use(&self, document: &EditDocument, cx: &App) -> Option<Named> {
        let look = Look::of(document, self.session.read(cx).dir());
        let same = |k: &&Known| k.look == look;
        let mut looks = self.looks.known.iter().filter(same);
        let first = looks.clone().next();
        let chosen = looks.find(|k| k.named.id == self.looks.chosen);
        Some(chosen.or(first)?.named.clone())
    }

    /// `None` is a look with no name.
    pub fn look_name(&self, cx: &App) -> Option<SharedString> {
        Some(self.look_in_use(&*self.document(cx)?, cx)?.name)
    }

    pub fn look_problem(&self) -> Option<&SharedString> {
        self.looks.refused.as_ref()
    }

    pub fn says_default_unusable(&self, cx: &App) -> bool {
        let warnings = self.session.read(cx).warnings();
        !self.looks.has_answered && warnings.contains(&Warning::DefaultLook)
    }

    pub fn has_looks_menu(&self) -> bool {
        self.looks.menu.is_some()
    }

    pub fn look_field(&self) -> Option<&Entity<InputState>> {
        self.looks.naming.as_ref().map(|naming| &naming.field)
    }

    pub fn looks_button(&self) -> &FocusHandle {
        &self.looks.button
    }

    fn read_looks(&mut self) {
        self.looks.known = known(&self.paths);
        self.looks.for_new = for_new(&self.paths);
    }

    fn keep(
        &mut self,
        kept: es_store::Result<()>,
        why_not: fn(String) -> String,
        cx: &mut Context<Self>,
    ) {
        self.looks.refused = kept.err().map(|error| {
            tracing::warn!(%error, "the saved looks were not changed");
            why_not(error.to_string()).into()
        });
        self.looks.has_answered = true;
        self.read_looks();
        cx.notify();
    }

    fn use_look(&mut self, id: Uuid, _: &mut Window, cx: &mut Context<Self>) {
        // The keyboard can press a row that is off.
        if !self.can_edit(cx) {
            return;
        }
        let Some(known) = self.looks.known.iter().find(|k| k.named.id == id) else {
            return;
        };
        let (name, look) = (known.named.name.to_string(), known.look.clone());
        self.looks.chosen = id;
        self.looks.has_answered = true;
        self.looks.refused = None;
        cx.notify();
        if self.look(cx).as_ref() != Some(&look) {
            let preset = PresetContent::Look(Box::new(look));
            let step = fl!("studio-step-look", name = name);
            self.change(step, PresetApply { preset }, cx);
        }
    }

    fn save_look(&mut self, id: Uuid, name: String, cx: &mut Context<Self>) {
        let Some(look) = self.look(cx) else {
            return;
        };
        let preset = StudioPreset {
            id,
            name,
            content: PresetContent::Look(Box::new(look)),
        };
        let saved = studio_presets::save(&self.paths, &preset);
        if saved.is_ok() {
            self.looks.chosen = id;
        }
        self.keep(saved.map(|_| ()), not_saved, cx);
    }

    fn update_look(&mut self, id: Uuid, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(named) = self.looks.named(id) {
            self.save_look(id, named.name.to_string(), cx);
        }
    }

    fn set_look_for_new(&mut self, id: Uuid, _: &mut Window, cx: &mut Context<Self>) {
        let set = studio_presets::set_default(&self.paths, Some(id));
        self.keep(set, not_saved, cx);
    }

    fn delete_look(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let paths = &self.paths;
        let deleted = studio_presets::delete(paths, id).and_then(|()| match self.looks.for_new {
            for_new if for_new == id => studio_presets::set_default(paths, None),
            _ => Ok(()),
        });
        self.keep(deleted, not_deleted, cx);
    }

    fn ask_to_delete(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Named { name, .. }) = self.looks.named(id) else {
            return;
        };
        let message = match self.looks.for_new == id {
            true => fl!("studio-look-delete-default", name = name.to_string()),
            false => fl!("studio-look-delete-message", name = name.to_string()),
        };
        let this = cx.weak_entity();
        // The dialog gives the focus back to what has it now, and the menu is about to go.
        window.focus(&self.looks.button, cx);
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let this = this.clone();
            dialog
                .title(fl!("studio-look-delete-title"))
                .description(message.clone())
                .ok_text(fl!("studio-look-delete"))
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(fl!("studio-cancel"))
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| this.delete_look(id, cx));
                    true
                })
        });
    }

    fn rename_look(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let renamed = self.looks.named(id);
        self.name_look(renamed, window, cx);
    }

    fn name_look(&mut self, renamed: Option<Named>, window: &mut Window, cx: &mut Context<Self>) {
        let name = renamed.as_ref().map(|r| r.name.clone()).unwrap_or_default();
        let field = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(fl!("studio-look-name"))
                .default_value(name)
        });
        let typed =
            cx.subscribe_in(
                &field,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.keep_name(window, cx),
                    InputEvent::Change => {
                        if let Some(naming) = &mut this.looks.naming {
                            naming.refused = None;
                        }
                        cx.notify();
                    }
                    InputEvent::Blur | InputEvent::Focus => {}
                },
            );
        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        self.looks.refused = None;
        self.looks.naming = Some(Naming {
            renamed,
            field,
            refused: None,
            _typed: typed,
        });
        cx.notify();
    }

    fn keep_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = &mut self.looks.naming else {
            return;
        };
        let name = naming.field.read(cx).value().trim().to_owned();
        let renamed = naming.renamed.as_ref().map(|r| r.id);
        if name.is_empty() {
            return;
        }
        if self.looks.is_taken(&name, renamed) {
            if let Some(naming) = &mut self.looks.naming {
                naming.refused = Some(fl!("studio-look-taken", name = name).into());
            }
            cx.notify();
            return;
        }
        self.cancel_name(window, cx);
        match renamed {
            None => self.save_look(Uuid::new_v4(), name, cx),
            Some(id) => {
                let renamed = studio_presets::rename(&self.paths, id, &name);
                self.keep(renamed.map(|_| ()), not_saved, cx);
            }
        }
    }

    fn cancel_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.looks.stop_naming();
        window.focus(&self.looks.button, cx);
        cx.notify();
    }

    fn looks_menu_button(
        &self,
        document: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self.look_in_use(document, cx).map(|named| named.name);
        let name = name.unwrap_or_else(|| fl!("studio-look-custom").into());
        let (accent, hover, press) = (t.accent, t.hover_fill, t.press_fill);
        let is_open = self.looks.menu.is_some();
        let menu = self.looks.menu.as_ref().map(|open| {
            let menu = deferred(anchored().child(open.menu.clone())).with_priority(1);
            div().absolute().left_0().top(HEIGHT + px(2.)).child(menu)
        });
        let button = div()
            .id("look")
            .flex()
            .items_center()
            .gap(px(6.))
            .h(HEIGHT)
            .pl(px(10.))
            .pr(px(8.))
            .rounded(t.metrics.button_radius)
            .border(t.metrics.hairline)
            .border_color(t.bordered_border)
            .bg(if is_open { hover } else { t.bordered_fill })
            .typeset(t.type_scale.tool_button)
            .text_color(t.text)
            .accessible(Role::ComboBox, fl!("studio-look"))
            .aria_value(name.clone())
            .aria_expanded(is_open)
            .when(!is_open, |d| d.tip(fl!("studio-look-help")))
            .track_focus(&self.looks.button)
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .focus_visible(move |s| s.border_color(accent.opacity(0.72)))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(12.))
                    .flex_none()
                    .text_color(t.text_secondary),
            )
            // The press that closes the menu must not open it again when it ends.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.looks.was_open = this.looks.menu.is_some()),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                if !std::mem::take(&mut this.looks.was_open) {
                    this.open_looks(window, cx);
                }
            }));
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(button)
            .children(menu)
            .into_any_element()
    }

    fn naming_form(&self, naming: &Naming, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let title = match &naming.renamed {
            Some(look) => fl!("studio-look-rename", name = short(&look.name)),
            None => fl!("studio-look-new"),
        };
        let is_blank = naming.field.read(cx).value().trim().is_empty();
        let field = Input::new(&naming.field)
            .small()
            .aria_label(fl!("studio-look-name"));
        let cancel = EditorButton::new("look-cancel")
            .kind(ButtonKind::Bordered)
            .label(fl!("studio-cancel"))
            .on_click(cx.listener(|this, _, window, cx| this.cancel_name(window, cx)));
        let save = EditorButton::new("look-save")
            .kind(ButtonKind::Prominent)
            .label(fl!("studio-save"))
            .disabled(is_blank)
            .on_click(cx.listener(|this, _, window, cx| this.keep_name(window, cx)));
        let buttons = div()
            .flex()
            .justify_end()
            .gap(px(8.))
            .child(cancel)
            .child(save);
        div()
            .key_context(PANEL)
            .on_action(cx.listener(|this, run: &Run, window, cx| match run.0 {
                Command::StepBack => this.cancel_name(window, cx),
                _ => cx.propagate(),
            }))
            .child(
                group(title, t)
                    .child(field)
                    .children(naming.refused.clone().map(|why| refused(why, t)))
                    .child(buttons.pt(px(2.))),
            )
            .into_any_element()
    }

    pub(super) fn look_row(
        &self,
        document: &EditDocument,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(naming) = &self.looks.naming {
            return self.naming_form(naming, t, cx);
        }
        let row = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(label(fl!("studio-look"), t))
            .child(self.looks_menu_button(document, t, cx));
        let is_unusable = self.says_default_unusable(cx);
        let note = is_unusable.then(|| reason(fl!("studio-look-default-gone"), t));
        let why = self.looks.refused.clone().map(|why| refused(why, t));
        column(t.metrics.row_spacing)
            .child(row)
            .children(note)
            .children(why)
            .into_any_element()
    }
}
