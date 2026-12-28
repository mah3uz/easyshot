use super::{Export, Now, Phase, words};
use crate::keys::PANEL;
use crate::strings::fl;
use es_ui::a11y::{Accessible, Range, Role};
use es_ui::components::{ButtonKind, EditorButton, IconButton, Popover};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::Typeset;
use gpui::{
    Anchor, AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    Styled, Window, div, prelude::FluentBuilder, px, relative,
};

const WIDTH: Pixels = px(320.);
const PROGRESS_WIDTH: Pixels = px(148.);
const HEIGHT: Pixels = px(28.);

impl Export {
    fn progress(&self, now: Now, cx: &mut Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        let is_stopping = self.is_stopping();
        let percent = (now.whole * 100.).floor();
        let (words, share) = if is_stopping {
            (fl!("studio-export-stopping"), None)
        } else {
            (words::step(now.step), Some(format!("{percent}%")))
        };
        let spoken = match &share {
            Some(share) => fl!(
                "studio-export-progress-a11y",
                step = words.clone(),
                share = share.clone()
            ),
            None => words.clone(),
        };
        let cancel = IconButton::new("export-cancel", IconName::X, fl!("studio-export-cancel"))
            .size(px(22.), px(14.))
            .disabled(is_stopping)
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
        let range = Range {
            value: percent,
            min: 0.,
            max: 100.,
            step: 1.,
        };
        let filled = div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(relative(now.whole as f32))
            .rounded(t.metrics.slider_radius)
            .when(!is_stopping, |d| d.bg(t.accent.opacity(0.35)));
        div()
            .id("export-progress")
            .accessible(Role::ProgressIndicator, spoken)
            .range(range)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w(PROGRESS_WIDTH)
            .h(HEIGHT)
            .pl(px(10.))
            .pr(px(3.))
            .rounded(t.metrics.slider_radius)
            .bg(t.segment_track)
            .typeset(t.type_scale.footer)
            .child(filled)
            .child(div().flex_1().min_w_0().truncate().child(words))
            .children(share.map(|share| div().pr(px(4.)).typeset(t.type_scale.value).child(share)))
            .child(cancel)
            .into_any_element()
    }

    /// Accented only while the panel, with an accented button of its own, is not open.
    fn button(&self, cx: &mut Context<Self>) -> AnyElement {
        let kind = match self.is_open {
            true => ButtonKind::Bordered,
            false => ButtonKind::Prominent,
        };
        EditorButton::new("export")
            .kind(kind)
            .height(HEIGHT)
            .icon(IconName::CircleArrowDown)
            .label(fl!("studio-export"))
            .accessible_label(fl!("studio-export-a11y"))
            .disabled(!self.can_open(cx))
            .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)))
            .into_any_element()
    }
}

impl Render for Export {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(now) = self.now() {
            return self.progress(now, cx);
        }
        let button = self.button(cx);
        if !self.is_open {
            return button;
        }
        let elsewhere = window.focused(cx).filter(|_| self.came_by_itself);
        let focus = elsewhere.unwrap_or_else(|| self.focus.clone());
        let this = cx.entity();
        let closing = this.downgrade();
        Popover::new("export-popover", fl!("studio-export-title"))
            .width(WIDTH)
            .anchor(Anchor::TopRight)
            .open(true)
            .focus(&focus)
            .overlay_closable(!self.is_sharing())
            .on_open_change(move |open, _, cx| {
                if !open {
                    let _ = closing.update(cx, |this, cx| this.close(cx));
                }
            })
            .trigger(button)
            .content(move |window, cx| {
                this.update(cx, |this, cx| {
                    let content = match &this.phase {
                        Phase::Finished(finished) => this.finished(finished, window, cx),
                        Phase::Failed(why) => this.failed(why.clone(), cx),
                        Phase::Choosing | Phase::Running(_) => this.choices(window, cx),
                    };
                    div()
                        .id("export-panel")
                        .key_context(PANEL)
                        .track_focus(&this.focus)
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .map(|d| d.children(content))
                        .into_any_element()
                })
            })
            .into_any_element()
    }
}
