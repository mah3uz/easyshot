use super::Script;
use crate::inspector::rows::{column, note, reason};
use crate::keys::{Command, PANEL, PLACED, Run};
use crate::strings::fl;
use crate::window::clock;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::{ButtonKind, EditorButton, IconButton, Tip, rows};
use es_ui::icons::IconName;
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Context, DispatchPhase, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render,
    StatefulInteractiveElement, Styled, Window, canvas, div, list, prelude::FluentBuilder, px,
};
use gpui_component::input::Input;
use gpui_component::{Icon, Sizable};

const LINE: Pixels = px(22.);
/// With the line around a word, which is there for the keyboard.
const HALF_A_SPACE: Pixels = px(1.);
const NARROWEST_FIELD: f32 = 72.;
const OF_A_LETTER: f32 = 7.5;

impl Script {
    fn word(&self, i: usize, is_ringed: bool, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let word = &self.text.words[i];
        let is_chosen = self.chosen().is_some_and(|chosen| chosen.contains(&i));
        let is_spoken = self.spoken == Some(i);
        let is_found = self.find.found.contains(&word.id);
        let has_space_before = i == 0 || self.text.words[i - 1].has_space_after;
        let hover = t.hover_fill;
        div()
            .id(("word", i))
            .accessible(Role::ListBoxOption, word.text.clone())
            .aria_selected(is_chosen)
            .max_w_full()
            .min_h(LINE)
            .when(has_space_before, |d| d.pl(HALF_A_SPACE))
            .when(word.has_space_after, |d| d.pr(HALF_A_SPACE))
            .border_1()
            .border_color(t.accent.opacity(0.))
            .when(!is_chosen, |d| d.rounded(px(4.)))
            .when(is_found, |d| d.bg(t.accent_tint))
            .when(is_chosen, |d| d.bg(t.selection.opacity(0.45)))
            .when(is_spoken, |d| {
                d.rounded(px(4.)).bg(t.accent).text_color(t.on_accent)
            })
            .when(is_ringed, |d| d.border_color(t.accent))
            .when(!is_chosen && !is_spoken, |d| d.hover(move |s| s.bg(hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    cx.stop_propagation();
                    this.pressed(i, event, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // Or the words would take the focus from the menu.
                    cx.stop_propagation();
                    this.open_menu(i, event.position, window, cx);
                }),
            )
            .child(word.text.clone())
            .into_any_element()
    }

    fn cut_mark(&self, at: usize, t: &Tokens) -> Option<AnyElement> {
        let cut = self.text.cuts.get(&at)?;
        let about = fl!(
            "studio-script-cut",
            words = cut.words,
            said = cut.said.clone()
        );
        let mark = div()
            .id(("cut", at))
            .accessible(Role::Note, about.clone())
            .flex()
            .items_center()
            .h(LINE)
            .px(px(3.))
            .tip(about)
            .child(
                Icon::new(IconName::Scissors)
                    .size(px(11.))
                    .text_color(t.text_secondary),
            );
        Some(mark.into_any_element())
    }

    fn field(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = &self.typing.as_ref()?.field;
        let letters = field.read(cx).value().chars().count();
        let width = letters as f32 * OF_A_LETTER + 24.;
        let input = Input::new(field)
            .xsmall()
            .typeset(tokens(cx).type_scale.footer)
            .aria_label(fl!("studio-script-correct-a11y"));
        let field = div()
            .key_context(PANEL)
            .w(px(width.max(NARROWEST_FIELD)))
            .max_w_full()
            .on_action(cx.listener(|this, run: &Run, window, cx| match run.0 {
                Command::StepBack => this.stop_typing(window, cx),
                _ => cx.propagate(),
            }))
            .child(input);
        Some(field.into_any_element())
    }

    fn paragraph(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        let Some(paragraph) = self.text.paragraphs.get(i).cloned() else {
            return div().into_any_element();
        };
        let has_keys = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let typed = self.typing.as_ref().map(|typing| typing.words.clone());
        let is_drawn = |word: &usize| match &typed {
            Some(typed) => *word == typed.start || !typed.contains(word),
            None => true,
        };
        let Some(first) = paragraph.words.clone().find(is_drawn) else {
            return div().into_any_element();
        };
        let mut drawn = Vec::new();
        let mut parts = Vec::new();
        let is_last = paragraph.words.end == self.text.words.len();
        for word in paragraph.words.clone() {
            if let Some(mark) = self.cut_mark(word, &t) {
                parts.push(mark);
                drawn.push(None);
            }
            if let Some(typed) = typed.as_ref().filter(|typed| typed.contains(&word)) {
                if word == typed.start {
                    parts.extend(self.field(cx));
                    drawn.push(Some(word));
                }
                continue;
            }
            parts.push(self.word(word, has_keys && word == self.head, &t, cx));
            drawn.push(Some(word));
        }
        if is_last && let Some(mark) = self.cut_mark(paragraph.words.end, &t) {
            parts.push(mark);
            drawn.push(None);
        }
        let places = self.places.clone();
        let words = div()
            .flex()
            .flex_wrap()
            .mx(-HALF_A_SPACE - px(1.))
            .map(|d| match paragraph.is_right_to_left {
                true => d.flex_row_reverse(),
                false => d,
            })
            .typeset(t.type_scale.footer)
            .line_height(px(20.))
            .children(parts)
            .on_children_prepainted(move |bounds, _, _| {
                let words = drawn.iter().zip(bounds);
                let words = words.filter_map(|(word, bounds)| Some(((*word)?, bounds)));
                places.borrow_mut().extend(words);
            });
        let start = self.text.words[first].start;
        column(px(2.))
            .px(t.metrics.inspector_padding)
            .pb(px(12.))
            .child(note(clock(start), &t).typeset(t.type_scale.value))
            .child(words)
            .into_any_element()
    }

    fn find_rows(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let is_wanted = !self.wanted(cx).trim().is_empty();
        let (at, many) = self.places_found();
        let count = is_wanted.then(|| match at {
            _ if many == 0 => fl!("studio-script-none"),
            Some(at) => fl!("studio-script-place", at = at, of = many),
            None => fl!("studio-script-places", places = many),
        });
        let count = count.map(|count| {
            note(count.clone(), t)
                .id("script-places")
                .accessible(Role::Status, count)
                .flex_none()
        });
        let field = Input::new(&self.find.field)
            .small()
            .typeset(t.type_scale.footer)
            .aria_label(fl!("studio-script-find"))
            .suffix(div().children(count));
        let go = |id, icon, label, is_next| {
            IconButton::new(id, icon, label)
                .size(px(24.), px(14.))
                .disabled(many == 0)
                .on_click(cx.listener(move |this, _, _, cx| this.go_to_place(is_next, cx)))
        };
        let back = go(
            "script-back",
            IconName::ChevronLeft,
            fl!("studio-script-previous"),
            false,
        );
        let next = go(
            "script-next",
            IconName::ChevronRight,
            fl!("studio-script-next"),
            true,
        );
        let matches_case = self.find.matches_case;
        let case = fl!("studio-script-case");
        let case = IconButton::new("script-case", IconName::ALargeSmall, case)
            .size(px(24.), px(14.))
            .switch(matches_case)
            .on_click(cx.listener(move |this, _, _, cx| this.match_case(!matches_case, cx)));
        let find = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(div().flex_1().min_w_0().pr(px(4.)).child(field))
            .child(case)
            .child(back)
            .child(next);
        let replacing = is_wanted.then(|| self.replace_row(many, t, cx));
        column(t.metrics.row_spacing)
            .key_context(PANEL)
            .on_action(cx.listener(|this, run: &Run, window, cx| match run.0 {
                Command::StepBack if !this.wanted(cx).is_empty() => this.stop_finding(window, cx),
                _ => cx.propagate(),
            }))
            .child(find)
            .children(replacing)
            .into_any_element()
    }

    fn replace_row(&self, many: usize, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let can_replace = self.can_edit(cx) && many > 0;
        let with = Input::new(&self.find.with)
            .small()
            .typeset(t.type_scale.footer)
            .aria_label(fl!("studio-script-with"));
        let button = |id, label| {
            EditorButton::new(id)
                .kind(ButtonKind::Bordered)
                .height(px(28.))
                .label(label)
                .disabled(!can_replace)
        };
        let one = button("script-replace", fl!("studio-script-replace"))
            .on_click(cx.listener(|this, _, _, cx| this.replace_one(cx)));
        let all = button("script-replace-all", fl!("studio-script-replace-all"))
            .on_click(cx.listener(|this, _, _, cx| this.replace_all(cx)));
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().flex_1().min_w_0().child(with))
            .child(one)
            .child(all)
            .into_any_element()
    }

    fn chosen_row(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.chosen().map_or(0, |chosen| chosen.len());
        let about = match chosen {
            0 => fl!("studio-script-none-chosen"),
            words => fl!("studio-script-chosen", words = words),
        };
        let button = |id, label, is_on: bool| {
            EditorButton::new(id)
                .kind(ButtonKind::Bordered)
                .height(px(28.))
                .label(label)
                .disabled(!is_on)
        };
        let can_correct = chosen > 0 && self.can_correct(cx);
        let correct = button("script-correct", fl!("studio-script-correct"), can_correct)
            .on_click(cx.listener(|this, _, window, cx| this.start_typing(window, cx)));
        let can_delete = chosen > 0 && self.can_edit(cx);
        let delete = button("script-delete", fl!("studio-script-delete"), can_delete)
            .tip(fl!("studio-script-delete-help"))
            .on_click(cx.listener(|this, _, _, cx| this.cut_chosen(cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .py(px(8.))
            .px(t.metrics.inspector_padding)
            .border_t(t.metrics.hairline)
            .border_color(t.separator)
            .child(note(about, t).flex_1().min_w_0().truncate())
            .child(correct)
            .child(delete)
            .into_any_element()
    }

    /// In the whole window, since a drag goes on outside the words.
    fn watch_the_drag(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        let watching = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let end = this.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture
                        && e.pressed_button == Some(MouseButton::Left)
                    {
                        let _ = this.update(cx, |this, cx| this.dragged(e.position, cx));
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        let _ = end.update(cx, |this, cx| this.released(cx));
                    }
                });
            },
        );
        watching.absolute().size_0()
    }
}

impl Render for Script {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        self.read_again(cx);
        self.bring_into_view(window, cx);
        self.places.borrow_mut().clear();
        let is_empty = self.text.words.is_empty();
        let head = div()
            .flex_none()
            .px(t.metrics.inspector_padding)
            .pb(rows::GAP)
            .child(self.find_rows(&t, cx));
        let words = list(self.list.clone(), cx.processor(Self::paragraph));
        let nothing = is_empty.then(|| {
            let nothing = reason(fl!("studio-script-nothing"), &t);
            div().px(t.metrics.inspector_padding).child(nothing)
        });
        let body = div()
            .id("script")
            .accessible(Role::ListBox, fl!("studio-script-a11y"))
            .key_context(PLACED)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, run: &Run, _, cx| match run.0 {
                Command::DeleteClips => this.cut_chosen(cx),
                Command::SelectAll => this.choose_all(cx),
                Command::StepBack => this.step_back(cx),
                _ => cx.propagate(),
            }))
            .on_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)))
            .flex_1()
            .min_h_0()
            .children(nothing)
            .when(!is_empty, |d| d.child(words.size_full()));
        let menu = self.menu.as_ref().map(|(menu, _)| menu.element());
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(head)
            .child(body)
            .child(self.chosen_row(&t, cx))
            .children(menu)
            .child(self.watch_the_drag(cx))
    }
}
