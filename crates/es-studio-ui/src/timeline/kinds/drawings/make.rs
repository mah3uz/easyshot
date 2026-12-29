use crate::strings::fl;
use crate::window::text_scale;
use es_anno::{BundledText, Editor, PointerButton, PointerInfo, Viewport};
use es_geom::{Point, Size};
use es_model::studio::UnitRect;
use es_model::{AnnoShape, AnnotationDocument, ShapeKind, StylePreset, Tool};

pub fn made(tool: Tool, style: StylePreset, page: Size, seen: UnitRect) -> Option<AnnoShape> {
    let scale = text_scale(page);
    let style = StylePreset {
        tool,
        highlighter_straight: true,
        text_font_size: style.text_font_size * scale,
        text_border: None,
        ..style
    };
    // Enough to find the middle of a text, and the installed fonts are slow to read.
    let words = Box::new(BundledText::bundled());
    let mut editor = Editor::new(AnnotationDocument::default(), words, &style);
    editor.set_viewport(Viewport {
        image_size: page,
        ..Viewport::default()
    });
    let at = |across: f64, down: f64| {
        Point::new(
            (seen.x + seen.w * across) * page.width,
            (seen.y + seen.h * down) * page.height,
        )
    };
    let (third, middle) = (1. / 3., at(0.5, 0.5));
    let (from, to) = match tool {
        Tool::NumberedCircle => (middle, middle),
        Tool::Highlighter => (at(third, 0.5), at(2. * third, 0.5)),
        Tool::Line | Tool::Arrow => (at(third, 2. * third), at(2. * third, third)),
        _ => (at(third, third), at(2. * third, 2. * third)),
    };
    if tool == Tool::Text {
        editor.create_text(middle);
        editor.update_text(&fl!("studio-drawing-text"));
    } else {
        editor.pointer_down(press(from));
        if from != to {
            editor.pointer_move(press(to));
        }
        editor.pointer_up(press(to));
    }
    let mut shape = editor.doc().shapes().last()?.clone();
    if let ShapeKind::Text(props) = &mut shape.kind {
        props.padding *= scale;
        let bounds = editor.doc().page_bounds(shape.id)?;
        shape.x += middle.x - (bounds.x + bounds.w / 2.);
        shape.y += middle.y - (bounds.y + bounds.h / 2.);
    }
    Some(shape)
}

fn press(page: Point) -> PointerInfo {
    PointerInfo {
        screen: page,
        page,
        shift: false,
        alt: false,
        ctrl: false,
        is_pen: false,
        pressure: 0.5,
        click_count: 1,
        button: PointerButton::Primary,
    }
}
