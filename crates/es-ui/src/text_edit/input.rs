use super::{CARET_WIDTH, EditsText, geometry, replace_text};
use es_geom::Point;
use gpui::{Bounds, Context, Pixels, UTF16Selection};
use std::ops::Range;

fn from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (i, ch) in text.char_indices() {
        if units >= offset {
            return i;
        }
        units += ch.len_utf16();
    }
    text.len()
}

fn to_utf16(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .chars()
        .map(char::len_utf16)
        .sum()
}

fn range_from_utf16(text: &str, r: &Range<usize>) -> Range<usize> {
    from_utf16(text, r.start)..from_utf16(text, r.end)
}

fn range_to_utf16(text: &str, r: &Range<usize>) -> Range<usize> {
    to_utf16(text, r.start)..to_utf16(text, r.end)
}

/// The range a replacement without one lands on: the composing text, else the selection.
fn target<V: EditsText>(view: &V, text: &str, given: Option<Range<usize>>) -> Option<Range<usize>> {
    let edit = view.text_edit()?;
    Some(match given {
        Some(r) => range_from_utf16(text, &r),
        None => edit
            .marked
            .clone()
            .unwrap_or_else(|| edit.selection.clone()),
    })
}

pub fn text_for_range<V: EditsText>(
    view: &V,
    range: &Range<usize>,
    adjusted: &mut Option<Range<usize>>,
    cx: &Context<V>,
) -> Option<String> {
    let text = view.edited_text(cx)?;
    let range = range_from_utf16(&text, range);
    adjusted.replace(range_to_utf16(&text, &range));
    Some(text[range].to_owned())
}

pub fn selected_text_range<V: EditsText>(view: &V, cx: &Context<V>) -> Option<UTF16Selection> {
    let text = view.edited_text(cx)?;
    let edit = view.text_edit()?;
    Some(UTF16Selection {
        range: range_to_utf16(&text, &edit.selection),
        reversed: edit.reversed,
    })
}

pub fn marked_text_range<V: EditsText>(view: &V, cx: &Context<V>) -> Option<Range<usize>> {
    let text = view.edited_text(cx)?;
    let marked = view.text_edit()?.marked.as_ref()?;
    Some(range_to_utf16(&text, marked))
}

pub fn unmark_text<V: EditsText>(view: &mut V, cx: &mut Context<V>) {
    if let Some(edit) = view.text_edit_mut() {
        edit.marked = None;
        cx.notify();
    }
}

/// `composing` holds what the input method selects in `new`, which then stays marked.
pub fn replace_text_in_range<V: EditsText>(
    view: &mut V,
    range: Option<Range<usize>>,
    new: &str,
    composing: Option<Option<Range<usize>>>,
    cx: &mut Context<V>,
) {
    view.sync_text_edit(cx);
    let Some(text) = view.edited_text(cx) else {
        return;
    };
    let is_marked = composing.is_some();
    let selected = composing.flatten().map(|r| range_from_utf16(new, &r));
    if let Some(range) = target(view, &text, range) {
        replace_text(view, range, new, is_marked, selected, cx);
    }
}

/// The candidate window goes beside the range's first line, boxed after the text's rotation.
pub fn bounds_for_range<V: EditsText>(
    view: &V,
    range: &Range<usize>,
    cx: &Context<V>,
) -> Option<Bounds<Pixels>> {
    let (layout, to_window) = view.edited_layout(cx)?;
    let range = range_from_utf16(&layout.text, range);
    let width = CARET_WIDTH / geometry::scale(to_window);
    let local = geometry::spans(&layout, &range)
        .into_iter()
        .next()
        .unwrap_or_else(|| geometry::caret(&layout, range.start, width));
    Some(geometry::window_bounds(local, to_window))
}

pub fn character_index_for_point<V: EditsText>(
    view: &V,
    at: gpui::Point<Pixels>,
    cx: &Context<V>,
) -> Option<usize> {
    let (layout, to_window) = view.edited_layout(cx)?;
    if layout.lines.is_empty() {
        return Some(0);
    }
    let p = to_window.inverse() * Point::new(f64::from(at.x), f64::from(at.y));
    Some(to_utf16(&layout.text, layout.hit_test(p.x, p.y)))
}

/// The input method reaches a view only through this trait, which cannot be written once for all views.
#[macro_export]
macro_rules! takes_text_input {
    ($view:ty) => {
        impl gpui::EntityInputHandler for $view {
            fn text_for_range(
                &mut self,
                range: std::ops::Range<usize>,
                adjusted: &mut Option<std::ops::Range<usize>>,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) -> Option<String> {
                $crate::text_edit::text_for_range(self, &range, adjusted, cx)
            }

            fn selected_text_range(
                &mut self,
                _: bool,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) -> Option<gpui::UTF16Selection> {
                $crate::text_edit::selected_text_range(self, cx)
            }

            fn marked_text_range(
                &self,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) -> Option<std::ops::Range<usize>> {
                $crate::text_edit::marked_text_range(self, cx)
            }

            fn unmark_text(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
                $crate::text_edit::unmark_text(self, cx);
            }

            fn replace_text_in_range(
                &mut self,
                range: Option<std::ops::Range<usize>>,
                new: &str,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) {
                $crate::text_edit::replace_text_in_range(self, range, new, None, cx);
            }

            fn replace_and_mark_text_in_range(
                &mut self,
                range: Option<std::ops::Range<usize>>,
                new: &str,
                selected: Option<std::ops::Range<usize>>,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) {
                $crate::text_edit::replace_text_in_range(self, range, new, Some(selected), cx);
            }

            fn bounds_for_range(
                &mut self,
                range: std::ops::Range<usize>,
                _: gpui::Bounds<gpui::Pixels>,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) -> Option<gpui::Bounds<gpui::Pixels>> {
                $crate::text_edit::bounds_for_range(self, &range, cx)
            }

            fn character_index_for_point(
                &mut self,
                at: gpui::Point<gpui::Pixels>,
                _: &mut gpui::Window,
                cx: &mut gpui::Context<Self>,
            ) -> Option<usize> {
                $crate::text_edit::character_index_for_point(self, at, cx)
            }
        }
    };
}
