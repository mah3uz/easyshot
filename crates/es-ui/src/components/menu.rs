use std::{ops::Range, path::Path, rc::Rc, sync::Arc};

use gpui::{
    Action, Anchor, AnyElement, App, ClickEvent, Context, DismissEvent, Div, ElementId, Entity,
    FocusHandle, Focusable, InteractiveElement, Interactivity, IntoElement, ObjectFit,
    ParentElement, Pixels, Point, RenderOnce, SharedString, Stateful, StatefulInteractiveElement,
    StyleRefinement, Styled, StyledImage, Subscription, Window, anchored, deferred, div, img,
    prelude::FluentBuilder, px, relative,
};
use gpui_component::{
    Icon, Selectable, Side,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
};

use crate::{
    a11y::{Accessible, Role},
    components::button::ClickHandler,
    icons::IconName,
    theme::tokens,
};

/// A menu with submenus cannot scroll, so a longer list than this belongs in one of its submenus.
pub const MOST_ROWS: usize = 12;

enum Row {
    Item(MenuEntry),
    Heading(SharedString),
    Separator,
}

#[derive(Default)]
pub struct Menu {
    rows: Vec<Row>,
    width: Option<Range<Pixels>>,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn item(mut self, item: MenuEntry) -> Self {
        self.rows.push(Row::Item(item));
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = MenuEntry>) -> Self {
        self.rows.extend(items.into_iter().map(Row::Item));
        self
    }

    pub fn heading(mut self, words: impl Into<SharedString>) -> Self {
        self.rows.push(Row::Heading(words.into()));
        self
    }

    pub fn separator(mut self) -> Self {
        self.rows.push(Row::Separator);
        self
    }

    /// Submenus open to the left where the widest would not fit on the right.
    pub fn width(mut self, width: Range<Pixels>) -> Self {
        self.width = Some(width);
        self
    }

    pub fn choices(&self) -> Vec<(SharedString, bool)> {
        let items = self.rows.iter().filter_map(|row| match row {
            Row::Item(item) => Some((item.label.clone(), !item.disabled)),
            _ => None,
        });
        items.collect()
    }

    fn fill(self, menu: PopupMenu, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
        let items = || {
            self.rows.iter().filter_map(|row| match row {
                Row::Item(item) => Some(item),
                _ => None,
            })
        };
        let has_submenus = items().any(|item| matches!(item.does, Does::Open(_)));
        // On the left an icon takes the check mark's place.
        let hides_checks = items().any(|item| item.checked && item.icon.is_some());
        let menu = menu
            .scrollable(!has_submenus && items().count() > MOST_ROWS)
            .check_side(if hides_checks {
                Side::Right
            } else {
                Side::Left
            })
            .when_some(self.width, |menu, width| {
                menu.min_w(width.start).max_w(width.end)
            });
        self.rows.into_iter().fold(menu, |menu, row| match row {
            Row::Item(item) => menu.item(item.build(window, cx)),
            Row::Heading(words) => menu.label(words),
            Row::Separator => menu.separator(),
        })
    }
}

enum Does {
    Nothing,
    Run(ClickHandler),
    Open(Menu),
}

pub struct MenuEntry {
    label: SharedString,
    icon: Option<IconName>,
    key: Option<Box<dyn Action>>,
    checked: bool,
    disabled: bool,
    does: Does,
}

impl MenuEntry {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            key: None,
            checked: false,
            disabled: false,
            does: Does::Nothing,
        }
    }

    pub fn removing(label: impl Into<SharedString>) -> Self {
        Self::new(label).icon(IconName::Trash)
    }

    pub fn submenu(label: impl Into<SharedString>, menu: Menu) -> Self {
        Self {
            does: Does::Open(menu),
            ..Self::new(label)
        }
    }

    pub fn icon(mut self, icon: impl Into<Option<IconName>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Shows the keys bound to `action`; the click does what `on_click` says.
    pub fn key(mut self, action: impl Action) -> Self {
        self.key = Some(Box::new(action));
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.does = Does::Run(Rc::new(handler));
        self
    }

    fn build(self, window: &mut Window, cx: &mut App) -> PopupMenuItem {
        let run = match self.does {
            Does::Open(menu) if !self.disabled => {
                let menu =
                    PopupMenu::build(window, cx, |kit, window, cx| menu.fill(kit, window, cx));
                return PopupMenuItem::submenu(self.label, menu)
                    .when_some(self.icon, |item, icon| item.icon(Icon::new(icon)));
            }
            Does::Run(run) if !self.disabled => Some(run),
            _ => None,
        };
        PopupMenuItem::new(self.label)
            .checked(self.checked)
            .disabled(self.disabled)
            .when_some(self.icon, |item, icon| item.icon(Icon::new(icon)))
            .when_some(self.key, PopupMenuItem::action)
            // The keyboard can press a row that is off, and with no handler its key's action would run.
            .on_click(move |event, window, cx| {
                if let Some(run) = &run {
                    run(event, window, cx);
                }
            })
    }
}

pub struct OpenMenu {
    menu: Entity<PopupMenu>,
    at: Option<Point<Pixels>>,
    _closed: Subscription,
}

impl OpenMenu {
    pub fn new<V: 'static>(
        menu: Menu,
        at: impl Into<Option<Point<Pixels>>>,
        focus_after: FocusHandle,
        closed: impl Fn(&mut V) + 'static,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let menu = PopupMenu::build(window, cx, |kit, window, cx| {
            menu.fill(kit.action_context(focus_after), window, cx)
        });
        menu.focus_handle(cx).focus(window, cx);
        cx.notify();
        Self {
            _closed: cx.subscribe(&menu, move |view, _, _: &DismissEvent, cx| {
                closed(view);
                cx.notify();
            }),
            menu,
            at: at.into(),
        }
    }

    pub fn element(&self) -> AnyElement {
        // Opens upwards near the foot of the window, so that no row is under the pointer yet.
        let menu = anchored().when_some(self.at, |menu, at| menu.position(at));
        deferred(menu.child(self.menu.clone()))
            .with_priority(1)
            .into_any_element()
    }
}

/// The kit keeps a trigger's open state through `Selectable`, which a plain `Div` lacks.
#[derive(IntoElement)]
struct Trigger {
    base: Stateful<Div>,
    open: bool,
}

impl Styled for Trigger {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for Trigger {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl Selectable for Trigger {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.open
    }
}

impl DropdownMenu for Trigger {}

impl RenderOnce for Trigger {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        self.base
            .aria_expanded(self.open)
            .when(self.open, |d| d.bg(t.hover_fill).text_color(t.text))
    }
}

/// The menu is made each time it opens, so it offers what holds at that moment.
pub trait HasMenu {
    fn drop_menu(self, anchor: Anchor, menu: impl Fn(&mut App) -> Menu + 'static) -> AnyElement;
    fn right_click_menu(self, menu: impl Fn(&mut App) -> Menu + 'static) -> AnyElement;
}

impl HasMenu for Stateful<Div> {
    fn drop_menu(self, anchor: Anchor, menu: impl Fn(&mut App) -> Menu + 'static) -> AnyElement {
        let trigger = Trigger {
            base: self,
            open: false,
        };
        trigger
            .dropdown_menu_with_anchor(anchor, move |kit, window, cx| {
                menu(cx).fill(kit, window, cx)
            })
            .into_any_element()
    }

    fn right_click_menu(self, menu: impl Fn(&mut App) -> Menu + 'static) -> AnyElement {
        self.context_menu(move |kit, window, cx| menu(cx).fill(kit, window, cx))
            .into_any_element()
    }
}

pub const MENU_ROW: f32 = 32.;
pub const MENU_SECTION: f32 = 28.;
pub const MENU_SEPARATOR: f32 = 9.;
/// Between the menu's edge and its rows, above and below.
pub const MENU_INSET: f32 = 4.;
const LEAD: f32 = 18.;

type HoverHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// Only for overlays, whose lists have details, app icons and keys of their own; the caller adds its height and scrolling.
pub fn menu(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let t = tokens(cx);
    div()
        .id(id)
        .accessible(Role::Menu, label)
        .flex()
        .flex_col()
        .p(px(MENU_INSET))
        .rounded(px(8.))
        .bg(t.dropdown)
        .border_1()
        .border_color(t.border)
}

/// What stands before a row's text.
#[derive(Clone)]
pub enum MenuLead {
    /// Room for a check mark, drawn when true.
    Check(bool),
    Glyph(IconName),
    /// An app's icon file; a generic window glyph stands in when there is none or it fails to load.
    App(Option<Arc<Path>>),
}

/// One choice: lead, text on one line, and quieter detail after it.
#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    label: SharedString,
    detail: Option<SharedString>,
    a11y: Option<SharedString>,
    lead: MenuLead,
    active: bool,
    on_click: Option<ClickHandler>,
    on_hover: Option<HoverHandler>,
}

impl MenuItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, lead: MenuLead) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: None,
            a11y: None,
            lead,
            active: false,
            on_click: None,
            on_hover: None,
        }
    }

    pub fn detail(mut self, detail: Option<impl Into<SharedString>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    /// The accessible label, when it says more than the text.
    pub fn a11y(mut self, label: impl Into<SharedString>) -> Self {
        self.a11y = Some(label.into());
        self
    }

    /// Under the pointer or chosen with the keyboard.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_hover(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(handler));
        self
    }
}

fn window_glyph() -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(LEAD))
        .child(Icon::new(IconName::AppWindow).size(px(16.)))
        .into_any_element()
}

impl RenderOnce for MenuItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx).clone();
        let check = match self.lead {
            MenuLead::Check(on) => Some(on),
            _ => None,
        };
        let slot = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(LEAD))
            .text_color(t.text_secondary);
        let lead = match self.lead {
            MenuLead::Check(on) => slot.when(on, |d| {
                d.text_color(t.text)
                    .child(Icon::new(IconName::Check).size(px(12.)))
            }),
            MenuLead::Glyph(icon) => slot.child(Icon::new(icon).size(px(14.))),
            MenuLead::App(Some(path)) => slot.child(
                img(path)
                    .size(px(LEAD))
                    .object_fit(ObjectFit::Contain)
                    .with_fallback(window_glyph),
            ),
            MenuLead::App(None) => slot.child(window_glyph()),
        };
        div()
            .id(self.id)
            .accessible(
                Role::MenuItem,
                self.a11y.unwrap_or_else(|| self.label.clone()),
            )
            .when_some(check, |d, on| d.toggled(on))
            .aria_selected(self.active)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(MENU_ROW))
            .px(px(8.))
            .rounded(t.metrics.button_radius)
            .text_color(t.text)
            .when(self.active, |d| d.bg(t.hover_fill))
            .when(self.on_hover.is_none(), |d| d.hover(|s| s.bg(t.hover_fill)))
            .child(lead)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .child(self.label),
            )
            .when_some(self.detail, |d, detail| {
                d.child(
                    div()
                        .flex_none()
                        .max_w(relative(0.45))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(t.text_secondary)
                        .child(detail),
                )
            })
            .when_some(self.on_hover, |d, on_hover| {
                d.on_hover(move |hovered, window, cx| on_hover(hovered, window, cx))
            })
            .when_some(self.on_click, |d, on_click| {
                d.on_click(move |event, window, cx| on_click(event, window, cx))
            })
    }
}

/// A small label over the rows that follow it.
#[derive(IntoElement)]
pub struct MenuSection {
    id: ElementId,
    label: SharedString,
}

impl MenuSection {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

impl RenderOnce for MenuSection {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        let style = t.type_scale.section_header;
        div()
            .id(self.id)
            .accessible(Role::Heading, self.label.clone())
            .flex()
            .flex_none()
            .items_end()
            .h(px(MENU_SECTION))
            .px(px(8.))
            .pb(px(5.))
            .text_size(style.size)
            .font_weight(style.weight)
            .text_color(t.text_secondary)
            .child(div().truncate().child(self.label))
    }
}

/// Text in a menu that is not a choice, such as an empty list.
#[derive(IntoElement)]
pub struct MenuNote {
    id: ElementId,
    text: SharedString,
}

impl MenuNote {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

impl RenderOnce for MenuNote {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx);
        div()
            .id(self.id)
            .accessible(Role::Label, self.text.clone())
            .flex()
            .flex_none()
            .items_center()
            .h(px(MENU_ROW))
            .px(px(8.))
            .text_size(px(12.))
            .text_color(t.text_secondary)
            .child(div().truncate().child(self.text))
    }
}

pub fn menu_separator(cx: &App) -> Div {
    div()
        .flex_none()
        .h(px(MENU_SEPARATOR))
        .py(px(4.))
        .px(px(8.))
        .child(div().h(px(1.)).bg(tokens(cx).border))
}
