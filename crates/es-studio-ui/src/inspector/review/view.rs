use super::reading::Heard;
use super::{FoundPlace, Review, Sought};
use crate::inspector::rows::{DIMMED, GAP, column, heading, note, reason, refused, title};
use crate::inspector::{Inspector, Tab};
use crate::keys::CHOICE;
use crate::progress::{Progress, cancel_button};
use crate::strings::fl;
use crate::window::clock;
use es_model::studio::Ticks;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton, ValueFormat, checkbox, checked_of, focus_ring};
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Pixels, StatefulInteractiveElement, Styled, Window, div, list,
    prelude::FluentBuilder, px,
};

const ROW: Pixels = px(28.);
const ROW_INSET: Pixels = px(6.);
const TIME: Pixels = px(62.);

pub(super) fn length(time: Ticks) -> String {
    let seconds = time.to_seconds();
    match seconds < 60. {
        true => ValueFormat::seconds().digits(1).display(seconds).into(),
        false => clock(time),
    }
}

impl Sought {
    fn title(self) -> String {
        match self {
            Sought::Silences => fl!("studio-silences"),
            Sought::Fillers => fl!("studio-fillers"),
        }
    }

    fn count(self, ticked: usize, all: usize) -> String {
        match self {
            Sought::Silences => fl!("studio-silences-count", ticked = ticked, all = all),
            Sought::Fillers => fl!("studio-fillers-count", ticked = ticked, all = all),
        }
    }

    fn removal(self, ticked: usize) -> String {
        match self {
            Sought::Silences => fl!("studio-silences-remove", places = ticked),
            Sought::Fillers => fl!("studio-fillers-remove", places = ticked),
        }
    }

    fn none(self) -> String {
        match self {
            Sought::Silences => fl!("studio-silences-none"),
            Sought::Fillers => fl!("studio-fillers-none"),
        }
    }

    fn left_out(self, names: &str) -> String {
        match self {
            Sought::Silences => fl!("studio-silences-left-out", names = names),
            Sought::Fillers => fl!("studio-fillers-left-out", names = names),
        }
    }
}

impl Inspector {
    fn open_review(&mut self, sought: Sought, window: &mut Window, cx: &mut Context<Self>) {
        self.find_places(sought, cx);
        if window.last_input_was_keyboard() {
            self.focus_places(window, cx);
        }
    }

    fn shows_review(&self) -> bool {
        self.tidy.review.is_some() && self.tab == Tab::Audio
    }

    pub(crate) fn step_back(
        &mut self,
        has_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let shows_review = self.shows_review();
        if shows_review && has_focus {
            self.leave_review(window, cx);
        } else if shows_review {
            self.close_review(cx);
        }
        shows_review
    }

    fn leave_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_review(cx);
        if window.last_input_was_keyboard() {
            window.focus(&self.tabs[Tab::Audio as usize], cx);
        }
    }

    pub(in crate::inspector) fn tidy_rows(
        &self,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let button = |id: &'static str, label: String, sought| {
            EditorButton::new(id)
                .kind(ButtonKind::Bordered)
                .label(label)
                .disabled(!self.can_edit(cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_review(sought, window, cx);
                }))
        };
        let silences = fl!("studio-tidy-silences");
        let fillers = fl!("studio-tidy-fillers");
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(button("tidy-silences", silences, Sought::Silences))
            .child(button("tidy-fillers", fillers, Sought::Fillers));
        let below = match self.said_of_removal(cx) {
            Some(said) => reason(said, t),
            None => note(fl!("studio-tidy-help"), t).into_any_element(),
        };
        vec![
            heading(fl!("studio-tidy"), t),
            column(t.metrics.row_spacing)
                .child(buttons)
                .child(below)
                .into_any_element(),
        ]
    }

    pub(in crate::inspector) fn review_page(
        &self,
        t: &Tokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let review = self.tidy.review.as_ref();
        let review = review.filter(|_| self.shows_review())?;
        let has_ring = self.tidy.focus.is_focused(window) && window.last_input_was_keyboard();
        let items = list(
            self.tidy.list.clone(),
            cx.processor(move |this, at: usize, _, cx| match at.checked_sub(1) {
                None => this.review_head(cx),
                Some(at) => this.place_row(at, has_ring, cx),
            }),
        );
        let places = div()
            .id("places")
            .accessible(Role::ListBox, review.sought.title())
            .key_context(CHOICE)
            .track_focus(&self.tidy.focus)
            .tab_index(1)
            .flex_1()
            .min_h_0()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_key_down(cx.listener(Self::on_place_key))
            .child(items.size_full());
        let is_reading = matches!(&review.heard, Some((_, Heard::Reading(_))));
        let page = div()
            .id("review")
            .accessible(Role::TabPanel, review.sought.title())
            .tab_group()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(places)
            .when(!is_reading, |d| d.child(self.review_foot(review, t, cx)));
        Some(page.into_any_element())
    }

    fn on_place_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &self.tidy.review else {
            return;
        };
        if !self.tidy.focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        let at = review.current;
        match event.keystroke.key.as_str() {
            "up" => self.go_to_place(at.saturating_sub(1), false, cx),
            "down" => self.go_to_place(at + 1, false, cx),
            "enter" => self.tick(at, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn review_head(&self, cx: &mut Context<Self>) -> AnyElement {
        let (t, Some(review)) = (tokens(cx).clone(), &self.tidy.review) else {
            return div().into_any_element();
        };
        let t = &t;
        let mut rows = vec![title(review.sought.title(), t).into_any_element()];
        if review.sought == Sought::Silences && review.heard.is_some() {
            let sliders = self.tidy.sliders.iter().cloned();
            rows.push(
                column(t.metrics.row_spacing)
                    .children(sliders)
                    .into_any_element(),
            );
        }
        rows.extend(self.found_so_far(review, t, cx));
        if !review.left_out.is_empty() {
            rows.push(reason(review.sought.left_out(&review.left_out), t));
        }
        if !review.places.is_empty() {
            rows.push(self.summary(review, t, cx));
        }
        column(GAP)
            .w_full()
            .p(t.metrics.inspector_padding)
            .pb(px(4.))
            .children(rows)
            .into_any_element()
    }

    fn found_so_far(
        &self,
        review: &Review,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if review.sought == Sought::Fillers && self.transcript(cx).is_none() {
            let go = EditorButton::new("fillers-to-captions")
                .kind(ButtonKind::Bordered)
                .label(fl!("studio-fillers-to-captions"))
                .on_click(cx.listener(|this, _, _, cx| this.show(Tab::Captions, cx)));
            let row = column(t.metrics.row_spacing)
                .child(reason(fl!("studio-fillers-need-words"), t))
                .child(div().flex().child(go));
            return Some(row.into_any_element());
        }
        match &review.heard {
            None if review.sought == Sought::Silences => {
                Some(reason(fl!("studio-silences-no-sound"), t))
            }
            Some((_, Heard::Failed(why))) => Some(refused(why.clone(), t)),
            Some((_, Heard::Reading(reading))) => {
                let progress = Progress {
                    words: fl!("studio-silence-reading"),
                    done: reading.done,
                    is_stopping: false,
                };
                let cancel = cancel_button("silence-cancel", fl!("studio-silence-cancel"))
                    .on_click(cx.listener(|this, _, window, cx| this.leave_review(window, cx)));
                let spoken = fl!("studio-silence-reading");
                let bar = progress.bar("silence-progress", spoken, cancel, t);
                Some(bar.into_any_element())
            }
            _ if review.places.is_empty() => Some(reason(review.sought.none(), t)),
            _ => None,
        }
    }

    fn frames_long(&self, frames: i64, cx: &Context<Self>) -> String {
        let document = self.document(cx);
        length(document.map_or(Ticks::ZERO, |doc| doc.fps.frame_start(frames)))
    }

    fn summary(&self, review: &Review, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let (ticked, all) = (review.ticked().count(), review.places.len());
        let shorter = self.frames_long(review.shorter(), cx);
        let accent = t.accent;
        let every = checkbox(
            "places-all",
            fl!("studio-tidy-all"),
            checked_of(ticked, all),
            t,
        )
        .tab_index(0)
        .focus_visible(move |s| s.border_color(accent.opacity(0.72)))
        .on_click(cx.listener(|this, _, _, cx| this.tick_all(cx)));
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .typeset(t.type_scale.footer)
            .child(every)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(review.sought.count(ticked, all)),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(t.text_secondary)
                    .child(fl!("studio-tidy-shorter", length = shorter)),
            )
            .into_any_element()
    }

    fn place_row(&self, at: usize, has_ring: bool, cx: &mut Context<Self>) -> AnyElement {
        let (Some(document), Some(review)) = (self.document(cx), &self.tidy.review) else {
            return div().into_any_element();
        };
        let Some(place) = review.places.get(at) else {
            return div().into_any_element();
        };
        let t = tokens(cx).clone();
        let FoundPlace {
            words, is_ticked, ..
        } = place;
        let starts = clock(document.fps.frame_start(place.part.frames.start));
        let long = length(document.fps.frame_start(place.frames()));
        let name = match words.is_empty() {
            true => fl!("studio-silence"),
            false => words.to_string(),
        };
        let spoken = fl!(
            "studio-tidy-place",
            name = name.clone(),
            at = starts.clone(),
            length = long.clone()
        );
        let is_current = at == review.current;
        let hover = t.hover_fill;
        let state = checked_of(usize::from(*is_ticked), 1);
        let tick = checkbox(("place-tick", at), fl!("studio-tidy-tick"), state, &t).on_click(
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.tick(at, cx);
            }),
        );
        let row = div()
            .id(("place", at))
            .accessible(Role::ListBoxOption, spoken)
            .toggled(*is_ticked)
            .aria_selected(is_current)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(review.places.len())
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(ROW)
            .px(ROW_INSET)
            .rounded(t.metrics.button_radius)
            .typeset(t.type_scale.footer)
            .when(is_current, |d| d.bg(t.segment_track))
            .hover(move |s| s.bg(hover))
            .child(tick)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .when(!is_ticked, |d| d.opacity(DIMMED))
                    .child(
                        div()
                            .flex_none()
                            .w(TIME)
                            .typeset(t.type_scale.value)
                            .text_color(t.text_secondary)
                            .child(starts),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(words.clone()))
                    .child(div().flex_none().typeset(t.type_scale.value).child(long)),
            )
            .when(is_current && has_ring, |d| {
                d.child(focus_ring(&t, t.metrics.button_radius))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.go_to_place(at, true, cx);
            }));
        div()
            .px(t.metrics.inspector_padding - ROW_INSET)
            .child(row)
            .into_any_element()
    }

    fn review_foot(&self, review: &Review, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let ticked = review.ticked().count();
        let has_places = !review.places.is_empty();
        let remove = has_places.then(|| {
            EditorButton::new("places-remove")
                .kind(ButtonKind::Prominent)
                .label(review.sought.removal(ticked))
                .disabled(ticked == 0 || review.takes_all() || !self.can_edit(cx))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.remove_places(cx);
                    if this.sought().is_none() {
                        this.leave_review(window, cx);
                    }
                }))
        });
        let close = EditorButton::new("places-close")
            .kind(ButtonKind::Bordered)
            .label(match has_places {
                true => fl!("studio-cancel"),
                false => fl!("studio-close"),
            })
            .on_click(cx.listener(|this, _, window, cx| this.leave_review(window, cx)));
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(remove)
            .child(close);
        let everything = review
            .takes_all()
            .then(|| reason(fl!("studio-tidy-everything"), t));
        // A group that comes after the list, whose own place is 1.
        column(t.metrics.row_spacing)
            .id("review-foot")
            .tab_group()
            .tab_index(2)
            .tab_stop(false)
            .flex_none()
            .p(t.metrics.inspector_padding)
            .border_t(t.metrics.hairline)
            .border_color(t.separator)
            .children(everything)
            .child(buttons)
            .into_any_element()
    }
}
