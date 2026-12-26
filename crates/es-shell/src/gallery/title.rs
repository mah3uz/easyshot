use es_ui::theme::UI_FONT;
use gpui::{Hsla, LineFragment, LineWrapper, StyledText, TextRun, Window, font, px};

pub const TEXT: f32 = 13.;
const LINES: usize = 2;

/// The name and extension as one text, so the extension follows the last letter when the name wraps.
pub fn title(
    name: &str,
    extension: &str,
    (text, quiet): (Hsla, Hsla),
    width: f32,
    window: &Window,
) -> StyledText {
    let mut wrapper = window.text_system().line_wrapper(font(UI_FONT), px(TEXT));
    let name = fit(name, extension, width, &mut wrapper);
    let name = break_between_parts(name, extension, width, &mut wrapper);
    let run = |len, color| TextRun {
        len,
        font: font(UI_FONT),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    // A highlight would blend the translucent quiet colour into the text's own.
    let runs = vec![run(name.len(), text), run(extension.len(), quiet)];
    StyledText::new(name + extension).with_runs(runs)
}

/// Shortens a name that would push its extension past the last line.
fn fit(name: &str, extension: &str, width: f32, wrapper: &mut LineWrapper) -> String {
    let mut fits = |name: &str| {
        let text = format!("{name}{extension}");
        let fragments = [LineFragment::text(&text)];
        let breaks = wrapper
            .wrap_line(&fragments, px(width), Default::default())
            .count();
        breaks < LINES
    };
    if fits(name) {
        return name.to_owned();
    }
    let ends: Vec<usize> = name.char_indices().map(|(at, _)| at).collect();
    let short = |end: usize| format!("{}…", name[..end].trim_end());
    let kept = ends.partition_point(|end| fits(&short(*end)));
    short(ends[kept.saturating_sub(1)])
}

/// Moves a break inside a number or word back to the dash, underscore or space before it, when the rest
/// still fits on the last line.
fn break_between_parts(
    name: String,
    extension: &str,
    width: f32,
    wrapper: &mut LineWrapper,
) -> String {
    let mut first_break = |text: &str| {
        wrapper
            .wrap_line(&[LineFragment::text(text)], px(width), Default::default())
            .next()
            .map(|b| b.ix)
    };
    let Some(at) = first_break(&format!("{name}{extension}")) else {
        return name;
    };
    let head = &name[..at.min(name.len())];
    let Some(end) = head.rfind(['-', '_', ' ']).map(|at| at + 1) else {
        return name;
    };
    let (first, rest) = name.split_at(end);
    if first_break(&format!("{rest}{extension}")).is_some() {
        return name;
    }
    format!("{first}\n{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    fn fitted(cx: &mut TestAppContext, name: &str, width: f32) -> String {
        cx.update(|cx| {
            let mut wrapper = cx.text_system().line_wrapper(font(UI_FONT), px(TEXT));
            fit(name, ".png", width, &mut wrapper)
        })
    }

    #[gpui::test]
    fn only_a_name_too_long_for_its_lines_is_shortened(cx: &mut TestAppContext) {
        assert_eq!(fitted(cx, "Invoice 003", 200.), "Invoice 003");
        let long = "Quarterly planning board with every sticky note from the offsite";
        let short = fitted(cx, long, 140.);
        assert!(short.ends_with('…') && short.len() < long.len(), "{short}");
        assert!(long.starts_with(short.trim_end_matches('…')));
        assert_eq!(fitted(cx, &short, 140.), short, "what is left fits");
        assert!(fitted(cx, "写真写真写真写真写真写真写真写真写真写真写真", 60.).ends_with('…'));
    }

    #[gpui::test]
    fn a_date_in_a_name_is_not_split_inside_a_number(cx: &mut TestAppContext) {
        let name = "easyshot_2026-12-26-06-22-54";
        for width in 120..220 {
            let broken = cx.update(|cx| {
                let mut wrapper = cx.text_system().line_wrapper(font(UI_FONT), px(TEXT));
                break_between_parts(name.into(), ".png", width as f32, &mut wrapper)
            });
            assert_eq!(broken.replace('\n', ""), name);
            if let Some((first, _)) = broken.split_once('\n') {
                assert!(first.ends_with(['-', '_']), "{width}: {broken:?}");
            }
        }
    }
}
