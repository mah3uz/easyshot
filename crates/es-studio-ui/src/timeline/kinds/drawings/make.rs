use super::name;
use crate::strings::fl;
use crate::window::text_scale;
use es_anno::{BundledText, Editor, PointerButton, PointerInfo, TextMeasure, Viewport};
use es_geom::{Point, Size};
use es_model::studio::{SourceSpan, Ticks, UnitRect};
use es_model::{AnnoShape, ShapeKind, StylePreset, Tool};
use es_studio::ops::{AnnotationAdd, Op};
use gpui::Modifiers;

const TEXT_SIZE: f64 = 48.;

pub struct Draft {
    editor: Editor,
    pub page: Size,
    pub span: SourceSpan,
    number: u32,
}

impl Draft {
    pub fn new(
        style: StylePreset,
        words: Box<dyn TextMeasure>,
        page: Size,
        span: SourceSpan,
        number: u32,
    ) -> Self {
        let style = StylePreset {
            text_font_size: TEXT_SIZE * text_scale(page),
            text_border: None,
            ..style
        };
        let mut draft = Draft {
            editor: Editor::new(Default::default(), words, &style),
            page,
            span,
            number,
        };
        draft.look_from(Viewport::default());
        draft
    }

    pub fn look_from(&mut self, view: Viewport) {
        self.editor.set_viewport(Viewport {
            image_size: self.page,
            ..view
        });
    }

    fn pointer(&self, [across, down]: [f64; 2], keys: Modifiers) -> PointerInfo {
        let page = Point::new(across * self.page.width, down * self.page.height);
        pointer(self.editor.viewport(), page, keys)
    }

    pub fn press(&mut self, at: [f64; 2], keys: Modifiers) {
        self.editor.pointer_down(self.pointer(at, keys));
    }

    pub fn go(&mut self, to: [f64; 2], keys: Modifiers) {
        self.editor.pointer_move(self.pointer(to, keys));
    }

    pub fn lift(&mut self, at: [f64; 2], keys: Modifiers) {
        self.editor.pointer_up(self.pointer(at, keys));
    }

    pub fn write(&mut self, text: &str) {
        self.editor.update_text(text);
    }

    pub fn shape(&self) -> Option<AnnoShape> {
        let mut shape = self.editor.doc().shapes().last()?.clone();
        match &mut shape.kind {
            ShapeKind::Numbered(props) => props.value = self.number,
            ShapeKind::Text(props) => props.padding *= text_scale(self.page),
            _ => {}
        }
        Some(shape)
    }

    pub fn label(&self) -> String {
        fl!("studio-step-placed-add", name = name(self.editor.tool()))
    }

    /// Without its fades until it is done, or nothing would be seen of it at its first frame.
    pub fn op(&self, is_done: bool) -> Option<Op> {
        let fade = (!is_done).then_some(Ticks::ZERO);
        let add = AnnotationAdd {
            range: self.span.into(),
            shape: self.shape()?,
            fade_in: fade,
            fade_out: fade,
            r#as: None,
        };
        Some(add.into())
    }

    pub fn put_in_the_middle(&mut self, seen: UnitRect) {
        let at = |across: f64, down: f64| [seen.x + seen.w * across, seen.y + seen.h * down];
        let (third, middle) = (1. / 3., at(0.5, 0.5));
        let (from, to) = match self.editor.tool() {
            Tool::NumberedCircle | Tool::Text => (middle, middle),
            Tool::Highlighter => (at(third, 0.5), at(2. * third, 0.5)),
            Tool::Line | Tool::Arrow => (at(third, 2. * third), at(2. * third, third)),
            _ => (at(third, third), at(2. * third, 2. * third)),
        };
        let keys = Modifiers::default();
        self.press(from, keys);
        self.go(to, keys);
        self.lift(to, keys);
        self.write(&fl!("studio-drawing-text"));
    }
}

/// Enough to find the middle of a text, and the installed fonts are slow to read.
pub fn quick_words() -> Box<dyn TextMeasure> {
    Box::new(BundledText::bundled())
}

pub fn pointer(view: &Viewport, page: Point, keys: Modifiers) -> PointerInfo {
    PointerInfo {
        screen: view.page_to_screen(page),
        page,
        shift: keys.shift,
        alt: keys.alt,
        ctrl: keys.control,
        is_pen: false,
        pressure: 0.5,
        click_count: 1,
        button: PointerButton::Primary,
    }
}
