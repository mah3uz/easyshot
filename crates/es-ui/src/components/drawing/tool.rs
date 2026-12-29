use crate::icons::IconName;
use es_model::Tool;

pub fn tool_icon(tool: Tool) -> IconName {
    match tool {
        Tool::Select => IconName::Pointer,
        Tool::Rectangle => IconName::RectangleHorizontal,
        Tool::FilledRectangle => IconName::Square,
        Tool::Ellipse => IconName::Circle,
        Tool::Line => IconName::Slash,
        Tool::Arrow => IconName::ArrowUpRight,
        Tool::Freehand => IconName::PencilLine,
        Tool::NumberedCircle => IconName::Counter,
        Tool::Text => IconName::Type,
        Tool::Highlight => IconName::Highlight,
        Tool::Highlighter => IconName::Highlighter,
        Tool::Pixelate => IconName::Pixelate,
        Tool::Blur => IconName::Droplet,
    }
}
