use super::{Adding, Sources, UnderFiles};
use crate::strings::fl;
use crate::timeline::{look_free, look_like_images};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton, IconButton};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Context, Div, DragMoveEvent, ExternalPaths, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::{Icon, Sizable, spinner::Spinner};

const WIDEST: Pixels = px(480.);
const TALLEST: Pixels = px(132.);

fn card(t: &Tokens) -> Div {
    div()
        .flex()
        .min_w_0()
        .max_w(WIDEST)
        .gap(px(10.))
        .pl(px(14.))
        .pr(px(8.))
        .py(px(8.))
        .rounded(px(10.))
        .bg(t.dropdown)
        .border(t.metrics.hairline)
        .border_color(t.border)
        .shadow_lg()
        .typeset(t.type_scale.footer)
        .text_color(t.text)
}

impl Sources {
    fn progress(&self, adding: &Adding, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let words = fl!("studio-adding", name = adding.name.clone());
        let count = (adding.of > 1).then(|| {
            fl!(
                "studio-adding-count",
                number = adding.number,
                files = adding.of
            )
        });
        let spoken = [Some(words.clone()), count.clone()];
        let spoken: Vec<String> = spoken.into_iter().flatten().collect();
        let cancel = EditorButton::new("adding-cancel")
            .kind(ButtonKind::Bordered)
            .height(px(28.))
            .label(fl!("studio-cancel"))
            .accessible_label(fl!("studio-adding-cancel"))
            .on_click(cx.listener(|this, _, _, cx| this.cancel_adding(cx)));
        card(t)
            .id("adding")
            .occlude()
            .items_center()
            .child(Spinner::new().small().color(t.text_secondary))
            .child(
                div()
                    .id("adding-words")
                    .accessible(Role::Status, spoken.join(", "))
                    .min_w_0()
                    .truncate()
                    .child(words),
            )
            .children(
                count.map(|count| div().flex_none().text_color(t.text_secondary).child(count)),
            )
            .child(cancel)
            .into_any_element()
    }

    fn refusals(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let lines = self.refused.iter().enumerate().map(|(i, words)| {
            div()
                .id(("refused", i))
                .accessible(Role::Alert, words.clone())
                .child(words.clone())
        });
        let close = IconButton::new("refused-close", IconName::X, fl!("studio-close"))
            .size(px(24.), px(14.))
            .on_click(cx.listener(|this, _, _, cx| this.forget_refused(cx)));
        card(t)
            .id("not-added")
            .occlude()
            .child(
                Icon::new(IconName::TriangleAlert)
                    .size(px(16.))
                    .mt(px(4.))
                    .flex_none()
                    .text_color(t.destructive),
            )
            .child(
                div()
                    .id("not-added-words")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .min_w_0()
                    .max_h(TALLEST)
                    .py(px(3.))
                    .overflow_y_scroll()
                    .children(lines),
            )
            .child(close)
            .into_any_element()
    }

    fn landing(&self, under: UnderFiles, t: &Tokens, cx: &Context<Self>) -> AnyElement {
        let why_not = self.why_no_more(cx);
        let (icon, edge, fill) = match why_not {
            Some(_) => (IconName::CircleX, t.border, t.workspace.opacity(0.6)),
            None => (IconName::Plus, t.accent, t.accent.opacity(0.16)),
        };
        let words = why_not.unwrap_or_else(|| match under {
            UnderFiles::Images => fl!("studio-drop-on-picture").into(),
            UnderFiles::Free => fl!("studio-drop-at-playhead").into(),
            UnderFiles::Videos => fl!("studio-drop-at-end").into(),
        });
        div()
            .absolute()
            .inset(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.))
            .border(px(2.))
            .border_color(edge)
            .bg(fill)
            .child(
                card(t)
                    .id("drop-words")
                    .accessible(Role::Status, words.clone())
                    .items_center()
                    .pr(px(14.))
                    .child(Icon::new(icon).size(px(16.)).flex_none())
                    .child(div().min_w_0().child(words)),
            )
            .into_any_element()
    }

    fn files_over(&mut self, event: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        let is_over = event.bounds.contains(&event.event.position);
        let under = is_over.then(|| match event.drag(cx).paths() {
            files if look_like_images(files) => UnderFiles::Images,
            files if look_free(files) => UnderFiles::Free,
            _ => UnderFiles::Videos,
        });
        if under != self.under_files {
            self.under_files = under;
            cx.notify();
        }
    }
}

impl Render for Sources {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let note = match self.adding.clone() {
            Some(adding) => Some(self.progress(&adding, &t, cx)),
            None if self.refused.is_empty() => None,
            None => Some(self.refusals(&t, cx)),
        };
        let under = self.under_files.filter(|_| cx.has_active_drag());
        div()
            .id("sources")
            .absolute()
            .inset_0()
            .on_drag_move(cx.listener(|this, e, _, cx| this.files_over(e, cx)))
            .on_drop(cx.listener(|this, files: &ExternalPaths, window, cx| {
                this.under_files = None;
                let at = window.mouse_position();
                this.drop_on_picture(files.paths().to_vec(), at, cx);
                cx.notify();
            }))
            .children(under.map(|under| self.landing(under, &t, cx)))
            .children(note.map(|note| {
                div()
                    .absolute()
                    .left(px(16.))
                    .right(px(16.))
                    .bottom(px(16.))
                    .flex()
                    .justify_center()
                    .child(note)
            }))
    }
}
