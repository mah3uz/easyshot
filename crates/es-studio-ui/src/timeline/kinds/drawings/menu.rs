use super::{name, text_in};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::kinds::levelled::OnLevels;
use crate::timeline::menu::Choices;
use es_model::Tool;
use es_model::studio::Annotation;
use es_ui::components::drawing::tool_icon;
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::Context;

pub const TOOLS: [Tool; 8] = [
    Tool::Text,
    Tool::Rectangle,
    Tool::Ellipse,
    Tool::Line,
    Tool::Arrow,
    Tool::Highlighter,
    Tool::Freehand,
    Tool::NumberedCircle,
];

pub fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
    let (text, only) = match timeline.chosen_levelled::<Annotation>(cx)[..] {
        [one] => (text_in(&one.shape).map(|_| one.item()), Some(one.item())),
        _ => (None, None),
    };
    let text = text.map(|item| edit_text_row(timeline, item, cx));
    let orders = only.map(|item| timeline.order_rows(item, cx));
    Choices {
        own: vec![Vec::from_iter(text), orders.unwrap_or_default()],
        ..Choices::default()
    }
}

pub fn edit_text_row(timeline: &Timeline, item: Item, cx: &mut Context<Timeline>) -> MenuEntry {
    MenuEntry::new(fl!("studio-edit-text"))
        .icon(IconName::Pencil)
        .disabled(!timeline.can_edit(cx))
        .on_click(cx.listener(move |t, _, _, cx| t.edit_text(item, cx)))
}

pub fn add_rows(
    timeline: &Timeline,
    [text, shape]: [String; 2],
    here: Option<i64>,
    cx: &mut Context<Timeline>,
) -> [MenuEntry; 2] {
    let row = |words: String, tool: Tool, cx: &mut Context<Timeline>| {
        MenuEntry::new(words)
            .icon(tool_icon(tool))
            .on_click(cx.listener(move |t, _, window, cx| {
                t.add_drawing(tool, here.unwrap_or_else(|| t.now(cx)), window, cx);
            }))
    };
    // These two need the pointer, or their own row.
    let shapes = TOOLS
        .into_iter()
        .filter(|tool| !matches!(tool, Tool::Text | Tool::Freehand));
    let shapes: Vec<_> = shapes.map(|tool| row(name(tool), tool, cx)).collect();
    let shapes = MenuEntry::submenu(shape, Menu::new().items(shapes)).icon(IconName::Shapes);
    let is_off = !timeline.can_edit(cx) || !timeline.has_clips();
    [row(text, Tool::Text, cx), shapes].map(|row| row.disabled(is_off))
}
