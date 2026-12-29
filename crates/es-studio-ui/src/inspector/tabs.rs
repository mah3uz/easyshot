use super::Inspector;
use crate::keys::CHOICE;
use crate::strings::fl;
use crate::timeline::kinds::PieceKind;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Pixels, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::Icon;

const TABS_HEIGHT: Pixels = px(54.);
/// More than these do not fit with all their names.
const MOST_NAMED: usize = 5;
const MOST_WITH_ROOM_BETWEEN: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Background,
    Cursor,
    Zoom,
    Audio,
    Captions,
    Clip,
    Image,
    Mask,
    Drawing,
    Title,
    Crop,
}

impl Tab {
    pub const ALL: [Tab; 11] = [
        Tab::Background,
        Tab::Cursor,
        Tab::Zoom,
        Tab::Audio,
        Tab::Captions,
        Tab::Clip,
        Tab::Image,
        Tab::Mask,
        Tab::Drawing,
        Tab::Title,
        Tab::Crop,
    ];

    pub(super) fn label(self) -> String {
        match self {
            Tab::Background => fl!("studio-tab-background"),
            Tab::Cursor => fl!("studio-tab-cursor"),
            Tab::Zoom => fl!("studio-tab-zoom"),
            Tab::Audio => fl!("studio-tab-audio"),
            Tab::Captions => fl!("studio-tab-captions"),
            Tab::Clip => fl!("studio-tab-clip"),
            Tab::Image => fl!("studio-tab-image"),
            Tab::Mask => fl!("studio-tab-mask"),
            Tab::Drawing => fl!("studio-tab-drawing"),
            Tab::Title => fl!("studio-tab-title"),
            Tab::Crop => fl!("studio-tab-crop"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Tab::Background => IconName::Image,
            Tab::Cursor => IconName::MousePointer2,
            Tab::Zoom => IconName::ZoomIn,
            Tab::Audio => IconName::AudioLines,
            Tab::Captions => IconName::Captions,
            Tab::Clip => IconName::Film,
            Tab::Image => IconName::Images,
            Tab::Mask => IconName::Droplet,
            Tab::Drawing => IconName::Type,
            Tab::Title => IconName::Heading,
            Tab::Crop => IconName::Crop,
        }
    }

    pub(super) fn is_for(self) -> Option<PieceKind> {
        match self {
            Tab::Clip => Some(PieceKind::Clips),
            Tab::Image => Some(PieceKind::Images),
            Tab::Mask => Some(PieceKind::Masks),
            Tab::Drawing => Some(PieceKind::Drawings),
            Tab::Title => Some(PieceKind::Titles),
            Tab::Background | Tab::Cursor | Tab::Zoom | Tab::Audio | Tab::Captions => None,
            Tab::Crop => None,
        }
    }

    fn comes_and_goes(self) -> bool {
        self.is_for().is_some() || self == Tab::Crop
    }
}

impl Inspector {
    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn tab_focus(&self, tab: Tab) -> &FocusHandle {
        &self.tabs[tab as usize]
    }

    pub fn tabs_shown(&self, cx: &App) -> Vec<Tab> {
        let tabs = Tab::ALL.into_iter();
        tabs.filter(|tab| self.is_there(*tab, cx)).collect()
    }

    pub(super) fn is_there(&self, tab: Tab, cx: &App) -> bool {
        if tab == Tab::Crop {
            return self.crop.is_open();
        }
        let mut selection = self.session.read(cx).selection().iter();
        let kind = tab.is_for();
        kind.is_none() || selection.any(|item| PieceKind::of(*item) == kind)
    }

    pub fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            if tab.comes_and_goes() && !self.tab.comes_and_goes() {
                self.tab_before = self.tab;
            }
            self.tab = tab;
            if tab == Tab::Captions {
                self.look_for_models();
            }
            self.looks.stop_naming();
            self.row_in_view = None;
            self.scroll_to_top();
            self.mark_places(cx);
            cx.notify();
        }
    }

    pub(super) fn tab_row(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = self.tabs_shown(cx);
        let is_tight = tabs.len() > MOST_NAMED;
        let beside = px(if tabs.len() > MOST_WITH_ROOM_BETWEEN {
            1.
        } else {
            4.
        });
        let tabs = tabs.into_iter().map(|tab| {
            let i = tab as usize;
            let is_open = tab == self.tab;
            let is_named = is_open || !is_tight;
            let (accent, hover) = (t.accent, t.hover_fill);
            let colour = if is_open { t.text } else { t.text_secondary };
            div()
                .id(i)
                .accessible(Role::Tab, tab.label())
                .aria_selected(is_open)
                .track_focus(&self.tabs[i].clone().tab_stop(is_open))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .px(beside)
                .py(px(5.))
                .rounded(t.metrics.button_radius)
                .border(t.metrics.focus_ring)
                .border_color(accent.opacity(0.))
                .typeset(t.type_scale.segmented)
                .text_color(colour)
                .when(!is_open, |d| d.hover(move |s| s.bg(hover)))
                .focus_visible(move |s| s.border_color(accent.opacity(0.72)))
                .child(Icon::new(tab.icon()).size(px(16.)).text_color(if is_open {
                    accent
                } else {
                    colour
                }))
                .when(is_tight, |d| d.flex_auto())
                .when(is_named, |d| d.child(tab.label()))
                .when(!is_named, |d| d.tip(tab.label()))
                .on_click(cx.listener(move |this, _, _, cx| this.show(tab, cx)))
        });
        div()
            .id("inspector-tabs")
            .accessible(Role::TabList, fl!("studio-tabs-a11y"))
            .key_context(CHOICE)
            .flex()
            .flex_none()
            .items_center()
            .h(TABS_HEIGHT)
            .px(px(6.))
            .border_b(t.metrics.hairline)
            .border_color(t.border)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let by = match event.keystroke.key.as_str() {
                    "left" => -1,
                    "right" => 1,
                    _ => return,
                };
                cx.stop_propagation();
                let tabs = this.tabs_shown(cx);
                let at = tabs.iter().position(|tab| *tab == this.tab);
                let next = at.and_then(|at| tabs.get(at.checked_add_signed(by)?));
                let next = *next.unwrap_or(&this.tab);
                this.show(next, cx);
                window.focus(&this.tabs[next as usize], cx);
            }))
            .children(tabs)
    }
}
