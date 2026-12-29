use super::EditorCanvas;
use super::paths::{self, Bucket, Painted};
use es_anno::{BundledText, Viewport};
use es_geom::{Affine, FillRule};
use es_model::{AnnoShape, AnnoShapeId, ShapeKind};
use es_text::TextLayout;
use es_ui::text_edit::{EditsText, TextEdit, restart_blink};
use gpui::{App, Context, ElementInputHandler, Entity, Hsla, Pixels, Window};
use kurbo::Shape;
use std::ops::Range;
use std::sync::Arc;

pub use es_ui::text_edit::CARET_BLINK;

/// What the text being edited shows, in byte offsets into the shape's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEditState {
    pub id: AnnoShapeId,
    pub selection: Range<usize>,
    pub marked: Option<Range<usize>>,
    pub caret_visible: bool,
}

fn to_window(shape: &AnnoShape, vp: &Viewport, origin: gpui::Point<Pixels>) -> Affine {
    Affine::translate((f64::from(origin.x), f64::from(origin.y))) * vp.shape_to_screen(shape)
}

impl EditorCanvas {
    /// While true, every key but Ctrl+S belongs to the text being edited.
    pub fn is_editing_text(&self, cx: &App) -> bool {
        self.doc.read(cx).editor().editing_text_id().is_some()
    }

    pub fn text_edit_state(&self) -> Option<TextEditState> {
        self.text_edit.as_ref().map(|(id, edit)| TextEditState {
            id: *id,
            selection: edit.selection().clone(),
            marked: edit.marked().cloned(),
            caret_visible: edit.is_caret_shown(),
        })
    }

    fn editing_shape<'a>(&self, cx: &'a App) -> Option<&'a AnnoShape> {
        let editor = self.doc.read(cx).editor();
        editor.doc().shape(editor.editing_text_id()?)
    }

    /// The selection, the composing underline and the caret, drawn above every shape.
    pub(super) fn text_edit_overlay(
        &self,
        vp: &Viewport,
        origin: gpui::Point<Pixels>,
        bucket: Bucket,
        accent: Hsla,
        text: &BundledText,
        cx: &App,
    ) -> Vec<Painted> {
        let mut out = Vec::new();
        let (Some((_, edit)), Some(shape)) = (self.text_edit.as_ref(), self.editing_shape(cx))
        else {
            return out;
        };
        let ShapeKind::Text(props) = &shape.kind else {
            return out;
        };
        let ts = to_window(shape, vp, origin);
        for (rect, color) in edit.marks(&text.layout(props), ts, accent) {
            let path = rect.to_path(0.1);
            paths::fill(&path, ts, FillRule::NonZero, color, bucket, &mut out);
        }
        out
    }
}

impl EditsText for EditorCanvas {
    fn text_edit(&self) -> Option<&TextEdit> {
        self.text_edit.as_ref().map(|(_, edit)| edit)
    }

    fn text_edit_mut(&mut self) -> Option<&mut TextEdit> {
        self.text_edit.as_mut().map(|(_, edit)| edit)
    }

    fn edited_text(&self, cx: &App) -> Option<String> {
        match &self.editing_shape(cx)?.kind {
            ShapeKind::Text(props) => Some(props.text.clone()),
            _ => None,
        }
    }

    fn edited_layout(&self, cx: &App) -> Option<(Arc<TextLayout>, Affine)> {
        let shape = self.editing_shape(cx)?;
        let ShapeKind::Text(props) = &shape.kind else {
            return None;
        };
        let layout = self.doc.read(cx).text().layout(props);
        let vp = self.viewport.read(cx).viewport();
        Some((layout, to_window(shape, &vp, self.bounds.origin)))
    }

    fn set_edited_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.doc
            .update(cx, |d, cx| d.apply(cx, |ed| ed.update_text(text)));
    }

    fn end_text(&mut self, cx: &mut Context<Self>) {
        self.doc
            .update(cx, |d, cx| d.apply(cx, |ed| ed.stop_text()));
        self.text_edit = None;
        cx.notify();
    }

    /// Follows the engine: editing starts with the caret at the end of the text.
    fn sync_text_edit(&mut self, cx: &mut Context<Self>) {
        let editing = self.doc.read(cx).editor().editing_text_id();
        if editing == self.text_edit.as_ref().map(|(id, _)| *id) {
            return;
        }
        let text = self.edited_text(cx).unwrap_or_default();
        self.text_edit = editing.map(|id| (id, TextEdit::at_the_end_of(&text)));
        restart_blink(self, cx);
    }
}

es_ui::takes_text_input!(EditorCanvas);

/// Text input reaches the canvas only while a text shape is being edited.
pub(super) fn register_input(
    view: &Entity<EditorCanvas>,
    bounds: gpui::Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = {
        let c = view.read(cx);
        if c.text_edit.is_none() {
            return;
        }
        c.focus.clone()
    };
    window.handle_input(&focus, ElementInputHandler::new(bounds, view.clone()), cx);
}
