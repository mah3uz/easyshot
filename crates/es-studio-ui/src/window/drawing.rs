use super::placed::{Grip, Hold, Lines, SNAP, axes, lines};
use super::shot::Shot;
use crate::strings::fl;
use es_anno::editor::interaction::snap_angle;
use es_anno::{BundledText, Editor, GestureId, Handle, PointerButton, PointerInfo, Viewport};
use es_geom::{Affine, PVec, Point, Size};
use es_model::shape::FillStyle;
use es_model::studio::UnitRect;
use es_model::{AnnoShape, AnnotationDocument, ShapeKind, StylePreset, Tool};
use es_text::TextLayout;
use gpui::{Modifiers, Pixels};
use std::sync::Arc;

const ENDS: [Handle; 3] = [Handle::ArrowStart, Handle::ArrowMiddle, Handle::ArrowEnd];

/// A shape and what it is drawn on. What becomes of it is left to the engine of the image editor.
#[derive(Clone)]
pub(super) struct Drawing {
    pub shape: AnnoShape,
    page: Size,
    words: Arc<BundledText>,
}

fn handle(grip: Grip) -> Option<Handle> {
    Some(match grip {
        Grip(-1, -1) => Handle::TopLeft,
        Grip(0, -1) => Handle::Top,
        Grip(1, -1) => Handle::TopRight,
        Grip(1, 0) => Handle::Right,
        Grip(1, 1) => Handle::BottomRight,
        Grip(0, 1) => Handle::Bottom,
        Grip(-1, 1) => Handle::BottomLeft,
        Grip(-1, 0) => Handle::Left,
        _ => return None,
    })
}

impl Drawing {
    pub fn new(shape: AnnoShape, page: Size, words: Arc<BundledText>) -> Self {
        Drawing { shape, page, words }
    }

    fn editor(&self, view: Viewport) -> Editor {
        let model = AnnotationDocument {
            shapes: vec![self.shape.clone()],
            ..Default::default()
        };
        let mut editor = Editor::new(model, Box::new(self.words.clone()), &StylePreset::default());
        editor.set_viewport(view);
        editor.select_all();
        editor
    }

    fn after(&self, editor: &Editor) -> AnnoShape {
        let shape = editor.doc().shape(self.shape.id);
        shape.unwrap_or(&self.shape).clone()
    }

    pub fn name(&self) -> String {
        match self.shape.tool() {
            Tool::Rectangle | Tool::FilledRectangle => fl!("studio-drawing-rectangle"),
            Tool::Ellipse => fl!("studio-drawing-ellipse"),
            Tool::Line => fl!("studio-drawing-line"),
            Tool::Arrow => fl!("studio-drawing-arrow"),
            Tool::Highlighter => fl!("studio-drawing-highlighter"),
            Tool::NumberedCircle => fl!("studio-drawing-step"),
            Tool::Text => fl!("studio-drawing-text"),
            _ => fl!("studio-drawing-freehand"),
        }
    }

    /// Around what is painted, so half an outline outside the frame that the image editor draws.
    pub fn rect(&self) -> UnitRect {
        self.rect_of(&self.shape)
    }

    fn rect_of(&self, shape: &AnnoShape) -> UnitRect {
        let drawing = Drawing {
            shape: shape.clone(),
            ..self.clone()
        };
        let editor = drawing.editor(Viewport::default());
        let bounds = editor.doc().page_bounds(shape.id).unwrap_or_default();
        let bounds = bounds.expand_by(outline(shape) / 2.);
        UnitRect {
            x: bounds.x / self.page.width,
            y: bounds.y / self.page.height,
            w: bounds.w / self.page.width,
            h: bounds.h / self.page.height,
        }
    }

    pub fn grips(&self) -> (bool, bool) {
        let is_turned = self.shape.rotation != 0. || self.shape.mirrored;
        let has_frame = !is_turned && !self.shape.is_arrow();
        let is_round = matches!(self.shape.kind, ShapeKind::Numbered(_));
        (has_frame && !is_round, has_frame)
    }

    pub fn is_hit(&self, shot: &Shot, at: gpui::Point<Pixels>) -> bool {
        let view = shot.view(self.page);
        let page = view.screen_to_page(Point::new(at.x.into(), at.y.into()));
        self.editor(view).hit_shape(page).is_some()
    }

    pub fn ends(&self, shot: &Shot) -> Vec<(Handle, gpui::Point<Pixels>)> {
        if !self.shape.is_arrow() {
            return Vec::new();
        }
        let view = shot.view(self.page);
        let editor = self.editor(view);
        let on_screen = |handle: Handle| {
            let at = editor.handle_point(handle)?;
            let at = view.page_to_screen(Point::new(at.x, at.y));
            Some((handle, es_ui::convert::px_point(at)))
        };
        ENDS.into_iter().filter_map(on_screen).collect()
    }

    /// `by` is in the pixels of the frame.
    pub fn moved_by(&self, shot: &Shot, by: [f64; 2]) -> AnnoShape {
        let view = shot.view(self.page);
        let [x, y] = by.map(|by| by * shot.scale() / view.scale);
        let mut editor = self.editor(view);
        editor.nudge_selected(x, y, GestureId(0));
        self.after(&editor)
    }

    fn grabbed(&self, shot: &Shot, by: Option<Handle>, [x, y]: [f64; 2], shift: bool) -> AnnoShape {
        let view = shot.view(self.page);
        let mut editor = self.editor(view);
        let start = by.map_or(Some(PVec::ZERO), |handle| editor.handle_point(handle));
        let Some(start) = start else {
            return self.shape.clone();
        };
        let mut to = PVec::add(start, PVec::new(x / view.scale, y / view.scale));
        let other = match by {
            Some(Handle::ArrowStart) => editor.handle_point(Handle::ArrowEnd),
            Some(Handle::ArrowEnd) => editor.handle_point(Handle::ArrowStart),
            _ => None,
        };
        if let Some(other) = other.filter(|_| shift) {
            to = snap_angle(other, to);
        }
        editor.grab(by, start);
        let page = Point::new(to.x, to.y);
        editor.pointer_move(PointerInfo {
            screen: view.page_to_screen(page),
            page,
            shift,
            alt: false,
            ctrl: false,
            is_pen: false,
            pressure: 0.5,
            click_count: 0,
            button: PointerButton::Primary,
        });
        self.after(&editor)
    }

    pub fn dragged(
        &self,
        shot: &Shot,
        hold: Hold,
        by: gpui::Point<Pixels>,
        keys: Modifiers,
    ) -> (AnnoShape, Lines) {
        let by = [f64::from(by.x), f64::from(by.y)];
        let grip = match hold {
            Hold::By(grip) => grip,
            Hold::End(end) => {
                let shape = self.grabbed(shot, Some(end), by, keys.shift);
                return (shape, Lines::default());
            }
        };
        let go = |by| self.grabbed(shot, handle(grip), by, keys.shift);
        let free = go(by);
        if keys.alt {
            return (free, Lines::default());
        }
        let axes = |shape| axes(shot.in_frame(self.rect_of(shape)), shot.frame, grip);
        let near = axes(&free).map(|axis| axis.snap(SNAP / shot.scale()).unwrap_or(0.));
        let snapped = go([0, 1].map(|i| by[i] + near[i] * shot.scale()));
        // Not everything can be put on a line: the letters of a text grow by both directions at once.
        match lines(&axes(&snapped), grip) {
            [None, None] => (free, Lines::default()),
            lines => (snapped, lines),
        }
    }

    pub fn text(&self) -> Option<&str> {
        match &self.shape.kind {
            ShapeKind::Text(props) => Some(&props.text),
            _ => None,
        }
    }

    pub fn with_text(&self, text: &str) -> AnnoShape {
        let mut editor = self.editor(Viewport::default());
        editor.begin_text(self.shape.id);
        editor.update_text(text);
        self.after(&editor)
    }

    /// How the words are laid out, and from the units of the text to the window.
    pub fn layout(&self, shot: &Shot) -> Option<(Arc<TextLayout>, Affine)> {
        let ShapeKind::Text(props) = &self.shape.kind else {
            return None;
        };
        let to_window = shot.view(self.page).shape_to_screen(&self.shape);
        Some((self.words.layout(props), to_window))
    }
}

/// A shape filled with its colour is painted without an outline.
fn outline(shape: &AnnoShape) -> f64 {
    match &shape.kind {
        ShapeKind::Geo(props) if props.fill == FillStyle::Solid => 0.,
        _ => shape.stroke_width(),
    }
}
