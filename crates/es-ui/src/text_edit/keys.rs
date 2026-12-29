use super::{EditsText, geometry, move_caret, replace_text, select_range};
use gpui::{ClipboardItem, Context, KeyDownEvent};

fn prev_char(text: &str, at: usize) -> usize {
    text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn next_char(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
}

/// False for Ctrl+S, left to the window, and plain characters, which arrive as text input.
pub fn key_down<V: EditsText>(view: &mut V, e: &KeyDownEvent, cx: &mut Context<V>) -> bool {
    view.sync_text_edit(cx);
    let (Some(text), Some(edit)) = (view.edited_text(cx), view.text_edit()) else {
        return false;
    };
    let m = e.keystroke.modifiers;
    let (sel, cursor) = (edit.selection.clone(), edit.cursor());
    let key = e.keystroke.key.as_str();
    if m.control && !m.alt {
        match key {
            "s" => return false,
            "a" => select_range(view, 0..text.len(), cx),
            "c" | "x" if !sel.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(text[sel.clone()].to_owned()));
                if key == "x" {
                    replace_text(view, sel, "", false, None, cx);
                }
            }
            "v" => {
                if let Some(pasted) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    replace_text(view, sel, &pasted, false, None, cx);
                }
            }
            _ => {}
        }
        return true;
    }
    let shift = m.shift;
    match key {
        "escape" => view.end_text(cx),
        "enter" => replace_text(view, sel, "\n", false, None, cx),
        "backspace" if sel.is_empty() => {
            replace_text(view, prev_char(&text, cursor)..cursor, "", false, None, cx);
        }
        "delete" if sel.is_empty() => {
            replace_text(view, cursor..next_char(&text, cursor), "", false, None, cx);
        }
        "backspace" | "delete" => replace_text(view, sel, "", false, None, cx),
        "left" if !shift && !sel.is_empty() => move_caret(view, sel.start, false, cx),
        "right" if !shift && !sel.is_empty() => move_caret(view, sel.end, false, cx),
        "left" => move_caret(view, prev_char(&text, cursor), shift, cx),
        "right" => move_caret(view, next_char(&text, cursor), shift, cx),
        "up" | "down" | "home" | "end" => {
            let to = line_target(view, key, cursor, &text, cx);
            move_caret(view, to, shift, cx);
        }
        _ => return m.alt || m.platform || m.function,
    }
    true
}

fn line_target<V: EditsText>(
    view: &V,
    key: &str,
    cursor: usize,
    text: &str,
    cx: &Context<V>,
) -> usize {
    let Some((layout, _)) = view.edited_layout(cx) else {
        return cursor;
    };
    let Some(line) = geometry::line_of(&layout, cursor) else {
        return 0;
    };
    let lb = &layout.lines[line];
    match key {
        "home" => lb.range.start,
        "end" => {
            let end = lb.range.end.min(text.len());
            let newline = text[..end].ends_with('\n');
            if newline && end > lb.range.start {
                end - 1
            } else {
                end
            }
        }
        _ => {
            let x = layout.caret_x(cursor).1;
            let to = if key == "up" {
                line.checked_sub(1)
            } else {
                Some(line + 1).filter(|l| *l < layout.lines.len())
            };
            match to {
                Some(l) => {
                    let t = &layout.lines[l];
                    layout.hit_test(x, t.top + t.height / 2.0)
                }
                None if key == "up" => 0,
                None => text.len(),
            }
        }
    }
}
