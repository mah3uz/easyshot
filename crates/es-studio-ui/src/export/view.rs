use super::{Export, Now, Phase, words};
use crate::keys::{Command, PANEL, Run};
use crate::progress::{Progress, cancel_button};
use crate::strings::fl;
use es_ui::components::tooltip::with_key;
use es_ui::components::{ButtonKind, EditorButton, Popover};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use gpui::{
    Anchor, AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    Styled, Window, div, px,
};

const WIDTH: Pixels = px(320.);
const PROGRESS_WIDTH: Pixels = px(148.);
const HEIGHT: Pixels = px(28.);

impl Export {
    fn progress(&self, now: Now, cx: &mut Context<Self>) -> AnyElement {
        let is_stopping = self.is_stopping();
        let progress = Progress {
            words: match is_stopping {
                true => fl!("studio-export-stopping"),
                false => words::step(now.step),
            },
            done: now.whole,
            is_stopping,
        };
        let spoken = match progress.share() {
            Some(share) => {
                let step = progress.words.clone();
                fl!("studio-export-progress-a11y", step = step, share = share)
            }
            None => progress.words.clone(),
        };
        let cancel = cancel_button("export-cancel", fl!("studio-export-cancel"))
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
        progress
            .bar("export-progress", spoken, cancel, tokens(cx))
            .w(PROGRESS_WIDTH)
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
            .tip(with_key(
                fl!("studio-export-a11y"),
                &Run(Command::Export),
                cx,
            ))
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
                        .children(content)
                        .into_any_element()
                })
            })
            .into_any_element()
    }
}
