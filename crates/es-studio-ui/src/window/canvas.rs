use crate::playback::place;
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use gpui::{
    Context, Corners, DevicePixels, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, RenderImage, Size, Styled, Window, canvas, div, px, size,
};
use std::sync::Arc;

const INSET: Pixels = px(16.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasEvent {
    Resized(Size<DevicePixels>),
}

/// Holds one picture, and is redrawn for each new one while the panels beside it are not.
#[derive(Default)]
pub struct Canvas {
    picture: Option<Arc<RenderImage>>,
    room: Size<DevicePixels>,
}

impl EventEmitter<CanvasEvent> for Canvas {}

impl Canvas {
    pub fn picture(&self) -> Option<&Arc<RenderImage>> {
        self.picture.as_ref()
    }

    pub(crate) fn has_picture(&self) -> bool {
        self.picture.is_some()
    }

    pub(crate) fn show(&mut self, picture: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        if picture.is_none() && self.picture.is_none() {
            return;
        }
        if let Some(old) = std::mem::replace(&mut self.picture, picture) {
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    fn measured(&mut self, room: Size<DevicePixels>, cx: &mut Context<Self>) {
        if self.room != room {
            self.room = room;
            cx.emit(CanvasEvent::Resized(room));
        }
    }
}

impl Render for Canvas {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let picture = self.picture.clone();
        let stage = canvas(
            move |bounds, window, cx| {
                let pixels = |v: Pixels| (f32::from(v) * window.scale_factor()).round() as i32;
                let across = pixels(bounds.right()) - pixels(bounds.left());
                let down = pixels(bounds.bottom()) - pixels(bounds.top());
                let room = size(DevicePixels(across), DevicePixels(down));
                let _ = this.update(cx, |this, cx| this.measured(room, cx));
            },
            move |bounds, (), window, _| {
                let Some(picture) = picture else {
                    return;
                };
                let at = place(bounds, window.scale_factor(), picture.size(0));
                let _ = window.paint_image(at, at, Corners::default(), picture, 0, false);
            },
        );
        div()
            .id("preview")
            .accessible(Role::Image, fl!("studio-preview-a11y"))
            .absolute()
            .inset_0()
            .p(INSET)
            .child(stage.size_full())
    }
}
