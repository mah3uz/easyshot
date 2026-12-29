use super::{name, text_in};
use crate::Item;
use crate::strings::fl;
use crate::timeline::Timeline;
use crate::timeline::menu::Choices;
use es_model::Tool;
use es_model::studio::Annotation;
use es_ui::components::drawing::tool_icon;
use es_ui::components::{Menu, MenuEntry};
use es_ui::icons::IconName;
use gpui::Context;

const SHAPES: [Tool; 6] = [
    Tool::Rectangle,
    Tool::Ellipse,
    Tool::Line,
    Tool::Arrow,
    Tool::Highlighter,
    Tool::NumberedCircle,
];

pub fn choices(timeline: &Timeline, cx: &mut Context<Timeline>) -> Choices {
    let text = match &timeline.chosen_levelled::<Annotation>(cx)[..] {
        [one] if text_in(&one.shape).is_some() => Some(Item::Annotation(one.id)),
        _ => None,
    };
    let text = text.map(|item| edit_text_row(timeline, item, cx));
    Choices {
        own: vec![Vec::from_iter(text)],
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
    let shapes = SHAPES.map(|tool| row(name(tool), tool, cx));
    let shapes = MenuEntry::submenu(shape, Menu::new().items(shapes)).icon(IconName::Shapes);
    let is_off = !timeline.can_edit(cx) || !timeline.has_clips();
    [row(text, Tool::Text, cx), shapes].map(|row| row.disabled(is_off))
}
