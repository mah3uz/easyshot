use es_ui::{
    components::{ButtonKind, Capsule, EditorButton, IconButton},
    icons::IconName,
    theme::tokens,
    tokens::Typeset,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled,
    Window, div, px,
};
use gpui_component::TitleBar;

use super::{EditorWindow, Job, Progress, TITLE_BAR_HEIGHT, busy, done, flashed};
use crate::strings::fl;

const HISTORY_BUTTON: gpui::Pixels = px(28.);

impl EditorWindow {
    pub(super) fn title_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = tokens(cx).clone();
        let history = Capsule::new("history", fl!("editor-history-a11y"))
            .child(
                IconButton::new("undo", IconName::Undo2, fl!("editor-undo"))
                    .size(HISTORY_BUTTON, px(16.))
                    .disabled(!self.can_undo(cx))
                    .on_click(cx.listener(|w, _, _, cx| w.undo(cx))),
            )
            .child(
                IconButton::new("redo", IconName::Redo2, fl!("editor-redo"))
                    .size(HISTORY_BUTTON, px(16.))
                    .disabled(!self.can_redo(cx))
                    .on_click(cx.listener(|w, _, _, cx| w.redo(cx))),
            );
        TitleBar::new()
            .h(TITLE_BAR_HEIGHT)
            .on_close_window(cx.listener(|w, _, window, cx| {
                if w.should_close(window, cx) {
                    window.remove_window();
                }
            }))
            .child(side().child(hold("history-hold").child(history)))
            .child(
                div()
                    .flex_none()
                    .min_w_0()
                    .max_w(px(520.))
                    .px(px(12.))
                    .truncate()
                    .typeset(t.type_scale.title)
                    .text_color(t.text)
                    .child(self.title(cx)),
            )
            .child(
                side().justify_end().pr(px(12.)).child(
                    hold("actions-hold")
                        .gap(px(8.))
                        .child(self.save_control(window, cx))
                        .children(self.share_control(window, cx))
                        .child(self.export_control(cx)),
                ),
            )
    }

    fn save_control(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        let progress = self.progress(Job::Save);
        let control = match progress {
            Progress::Busy => busy("save", fl!("editor-saving-a11y"), false, &t),
            Progress::Done => done("save", fl!("editor-save-flash"), &t),
            Progress::Idle => EditorButton::new("save")
                .icon(IconName::Download)
                .label(fl!("editor-save"))
                .tip(fl!("editor-save-help-plain"))
                .disabled(!self.can_run(Job::Save, cx) || self.is_cropping(cx))
                .on_click(cx.listener(|w, _, _, cx| {
                    w.request(Job::Save, cx);
                }))
                .into_any_element(),
        };
        flashed("save-flash", progress, control, window, cx)
    }

    fn share_control(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let host = self.share.clone()?;
        let button = EditorButton::new("share")
            .kind(ButtonKind::Bordered)
            .icon(IconName::CloudUpload)
            .label(fl!("editor-share"))
            .tip(fl!("editor-share-help"))
            .selected(host.is_open())
            .disabled(self.is_busy() || self.is_cropping(cx))
            .on_click(cx.listener(|w, _, _, cx| w.share(cx)));
        Some(host.around(button, gpui::Anchor::TopRight, window, cx))
    }

    fn export_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        match self.progress(Job::Export) {
            Progress::Busy => busy("export", fl!("editor-exporting-a11y"), true, &t),
            Progress::Idle | Progress::Done => EditorButton::new("export")
                .kind(ButtonKind::Prominent)
                .icon(IconName::CircleArrowDown)
                .label(fl!("editor-export"))
                .accessible_label(fl!("editor-export-a11y"))
                .tip(fl!("editor-export-help"))
                .disabled(!self.can_run(Job::Export, cx) || self.is_cropping(cx))
                .on_click(cx.listener(|w, _, _, cx| {
                    w.request(Job::Export, cx);
                }))
                .into_any_element(),
        }
    }
}

fn side() -> gpui::Div {
    div()
        .flex()
        .flex_1()
        .flex_basis(px(0.))
        .min_w_0()
        .items_center()
}

/// A pressed button must not start a window move, which the title bar begins on any press.
fn hold(id: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
