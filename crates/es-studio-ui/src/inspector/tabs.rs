use super::Inspector;
use crate::keys::CHOICE;
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    App, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::Icon;

const TABS_HEIGHT: Pixels = px(54.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Background,
    Cursor,
    Zoom,
    Audio,
    Clip,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Background,
        Tab::Cursor,
        Tab::Zoom,
        Tab::Audio,
        Tab::Clip,
    ];

    pub(super) fn label(self) -> String {
        match self {
            Tab::Background => fl!("studio-tab-background"),
            Tab::Cursor => fl!("studio-tab-cursor"),
            Tab::Zoom => fl!("studio-tab-zoom"),
            Tab::Audio => fl!("studio-tab-audio"),
            Tab::Clip => fl!("studio-tab-clip"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Tab::Background => IconName::Image,
            Tab::Cursor => IconName::MousePointer2,
            Tab::Zoom => IconName::ZoomIn,
            Tab::Audio => IconName::AudioLines,
            Tab::Clip => IconName::Film,
        }
    }
}

impl Inspector {
    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn tabs_shown(&self, cx: &App) -> Vec<Tab> {
        let has_clip = !self.selected_clips(cx).is_empty();
        let tabs = Tab::ALL.into_iter();
        tabs.filter(|tab| *tab != Tab::Clip || has_clip).collect()
    }

    pub fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            if tab == Tab::Clip {
                self.tab_before = self.tab;
            }
            self.tab = tab;
            self.looks.stop_naming();
            self.row_in_view = None;
            self.scroll_to_top();
            cx.notify();
        }
    }

    pub(super) fn tab_row(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = self.tabs_shown(cx).into_iter().map(|tab| {
            let i = tab as usize;
            let is_open = tab == self.tab;
            let (accent, hover) = (t.accent, t.hover_fill);
            let colour = if is_open { t.text } else { t.text_secondary };
            div()
                .id(i)
                .accessible(Role::Tab, tab.label())
                .aria_selected(is_open)
                .track_focus(&self.tabs[i])
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .px(px(5.))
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
                .child(tab.label())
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
