//! Editing a text where it is drawn: the caret, the selection, composing and the keys.

mod geometry;
mod input;
mod keys;

pub use input::{
    bounds_for_range, character_index_for_point, marked_text_range, replace_text_in_range,
    selected_text_range, text_for_range, unmark_text,
};
pub use keys::key_down;

use es_geom::{Affine, Point, Rect};
use es_text::TextLayout;
use gpui::{App, Context, Hsla, Pixels, Task};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

pub const CARET_BLINK: Duration = Duration::from_millis(530);
const CARET_WIDTH: f64 = 2.0;
const SELECTION_ALPHA: f32 = 0.3;
const MARK_THICKNESS: f64 = 1.5;

/// Where in the text the typing goes, in bytes.
pub struct TextEdit {
    selection: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    caret_on: bool,
    epoch: u64,
    _blink: Task<()>,
}

/// A view in which one text at a time is edited where it is drawn. The view keeps the text itself.
pub trait EditsText: Sized + 'static {
    fn text_edit(&self) -> Option<&TextEdit>;
    fn text_edit_mut(&mut self) -> Option<&mut TextEdit>;
    fn edited_text(&self, cx: &App) -> Option<String>;
    /// The layout the text is painted from, and from its units to the pixels of the window.
    fn edited_layout(&self, cx: &App) -> Option<(Arc<TextLayout>, Affine)>;
    fn set_edited_text(&mut self, text: &str, cx: &mut Context<Self>);
    fn end_text(&mut self, cx: &mut Context<Self>);
    /// For a view that is told from outside which text is edited.
    fn sync_text_edit(&mut self, _: &mut Context<Self>) {}
}

impl TextEdit {
    pub fn at_the_end_of(text: &str) -> Self {
        TextEdit {
            selection: text.len()..text.len(),
            reversed: false,
            marked: None,
            caret_on: true,
            epoch: 0,
            _blink: Task::ready(()),
        }
    }

    pub fn selection(&self) -> &Range<usize> {
        &self.selection
    }

    pub fn marked(&self) -> Option<&Range<usize>> {
        self.marked.as_ref()
    }

    pub fn is_caret_shown(&self) -> bool {
        self.caret_on
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// The selection, the line under composing text and the caret, in the units of the text.
    pub fn marks(&self, layout: &TextLayout, to_window: Affine, accent: Hsla) -> Vec<(Rect, Hsla)> {
        let px = 1.0 / geometry::scale(to_window);
        let selected = geometry::spans(layout, &self.selection).into_iter();
        let selected = selected.map(|r| (r, accent.opacity(SELECTION_ALPHA)));
        let marked = self.marked.iter().flat_map(|m| geometry::spans(layout, m));
        let marked = marked.map(|r| {
            let line = Rect::new(r.x0, r.y1 - MARK_THICKNESS * px, r.x1, r.y1);
            (line, accent)
        });
        let caret = (self.caret_on && self.selection.is_empty())
            .then(|| geometry::caret(layout, self.cursor(), CARET_WIDTH * px))
            .map(|r| (r, accent));
        selected.chain(marked).chain(caret).collect()
    }
}

fn clamp(text: &str, mut i: usize) -> usize {
    i = i.min(text.len());
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn clamp_range(text: &str, r: &Range<usize>) -> Range<usize> {
    let (a, b) = (clamp(text, r.start), clamp(text, r.end));
    a.min(b)..a.max(b)
}

/// The caret stays solid while it moves and starts blinking again from there.
pub fn restart_blink<V: EditsText>(view: &mut V, cx: &mut Context<V>) {
    let Some(edit) = view.text_edit_mut() else {
        return;
    };
    edit.caret_on = true;
    edit.epoch += 1;
    let epoch = edit.epoch;
    edit._blink = cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(CARET_BLINK).await;
            let blinking = this.update(cx, |view, cx| {
                let Some(edit) = view.text_edit_mut().filter(|e| e.epoch == epoch) else {
                    return false;
                };
                edit.caret_on = !edit.caret_on;
                cx.notify();
                true
            });
            if !matches!(blinking, Ok(true)) {
                break;
            }
        }
    });
}

/// Puts `new` over `range`; a marked replacement stays composing until it is committed.
fn replace_text<V: EditsText>(
    view: &mut V,
    range: Range<usize>,
    new: &str,
    mark: bool,
    selected: Option<Range<usize>>,
    cx: &mut Context<V>,
) {
    let Some(text) = view.edited_text(cx) else {
        return;
    };
    let range = clamp_range(&text, &range);
    let next = format!("{}{new}{}", &text[..range.start], &text[range.end..]);
    view.set_edited_text(&next, cx);
    if let Some(edit) = view.text_edit_mut() {
        let at = range.start + new.len();
        edit.marked = (mark && !new.is_empty()).then_some(range.start..at);
        edit.selection = match selected {
            Some(s) => clamp_range(&next, &((range.start + s.start)..(range.start + s.end))),
            None => at..at,
        };
        edit.reversed = false;
    }
    restart_blink(view, cx);
    cx.notify();
}

fn move_caret<V: EditsText>(view: &mut V, to: usize, extend: bool, cx: &mut Context<V>) {
    let Some(text) = view.edited_text(cx) else {
        return;
    };
    let to = clamp(&text, to);
    let Some(edit) = view.text_edit_mut() else {
        return;
    };
    if extend {
        if edit.reversed {
            edit.selection.start = to;
        } else {
            edit.selection.end = to;
        }
        if edit.selection.end < edit.selection.start {
            edit.reversed = !edit.reversed;
            edit.selection = edit.selection.end..edit.selection.start;
        }
    } else {
        edit.selection = to..to;
        edit.reversed = false;
    }
    restart_blink(view, cx);
    cx.notify();
}

pub fn select_range<V: EditsText>(view: &mut V, range: Range<usize>, cx: &mut Context<V>) {
    if let Some(edit) = view.text_edit_mut() {
        edit.selection = range;
        edit.reversed = false;
    }
    restart_blink(view, cx);
    cx.notify();
}

/// A press on the text being edited moves its caret there; Shift extends the selection.
pub fn place_caret<V: EditsText>(
    view: &mut V,
    at: gpui::Point<Pixels>,
    extend: bool,
    cx: &mut Context<V>,
) {
    view.sync_text_edit(cx);
    let Some((layout, to_window)) = view.edited_layout(cx) else {
        return;
    };
    if layout.lines.is_empty() {
        return;
    }
    let local = to_window.inverse() * Point::new(f64::from(at.x), f64::from(at.y));
    move_caret(view, layout.hit_test(local.x, local.y), extend, cx);
}
