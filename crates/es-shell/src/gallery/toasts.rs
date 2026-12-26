use super::view::Gallery;
use es_app::platform_ui::ToastHost;
use es_app::toast::{CloseReason, Toast, ToastRequest, show_toast};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, WeakEntity, div, px};

const GAP: f32 = 16.;

impl Gallery {
    /// Shows `toast` in the gallery, or on the desktop when the gallery is closed or out of sight.
    pub fn tell(gallery: &WeakEntity<Self>, toast: Toast, cx: &mut App) {
        match gallery.upgrade().filter(|g| g.read(cx).on_screen) {
            Some(gallery) => gallery.update(cx, |this, cx| this.show_toast(&toast, cx)),
            None => show_toast(toast, cx),
        }
    }

    pub(crate) fn set_on_screen(&mut self, on_screen: bool) {
        self.on_screen = on_screen;
    }

    /// The message shown in the gallery now.
    pub fn toast(&self) -> Option<&ToastRequest> {
        self.toast.as_ref().map(|(request, _)| request)
    }

    fn show_toast(&mut self, toast: &Toast, cx: &mut Context<Self>) {
        if let Some(old) = self.toast().cloned() {
            old.close(CloseReason::Replaced, cx);
        }
        let this = cx.entity().downgrade();
        let request = ToastRequest::resolve(toast);
        let closed = request.closed.clone();
        let close = move |cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                // The card is mid-update when its time runs out, so it cannot be read here.
                if this
                    .toast()
                    .is_some_and(|t| std::rc::Rc::ptr_eq(&t.closed, &closed))
                {
                    this.toast = None;
                    cx.notify();
                }
            });
        };
        let host = ToastHost::inside(request.clone(), close, cx);
        self.toast = Some((request, host));
        cx.notify();
    }

    pub(super) fn toast_layer(&self) -> Option<AnyElement> {
        let (_, host) = self.toast.as_ref()?;
        Some(
            div()
                .absolute()
                .right(px(GAP))
                .bottom(px(GAP))
                .max_w_full()
                .pl(px(2. * GAP))
                .child(host.clone())
                .into_any_element(),
        )
    }
}
