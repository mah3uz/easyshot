use super::pin::{Holding, How, LINE, Pin};
use super::shot::On;
use crate::Item;
use crate::keys::CHOICE;
use crate::strings::fl;
use es_model::studio::{SourceId, UnitRect, ZoomFocus, ZoomId};
use es_studio::ops::ZoomSet;
use es_ui::a11y::{Accessible, Role};
use es_ui::theme::tokens;
use gpui::{
    AnyElement, App, Context, CursorStyle, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, Window, div,
    point, prelude::FluentBuilder, px,
};

const HANDLE: Pixels = px(28.);
const DOT: Pixels = px(8.);
const KEY_STEP: f64 = 0.01;
const OUT_OF_VIEW: f32 = 0.5;

pub(super) struct Pinned {
    zoom: ZoomId,
    source: SourceId,
    at: [f64; 2],
    crop: UnitRect,
}

impl Pin {
    pub(super) fn pinned(&self, cx: &App) -> Option<Pinned> {
        let Some(Item::Zoom(zoom)) = self.selected(cx) else {
            return None;
        };
        let session = self.session.read(cx);
        let document = session.document().filter(|doc| doc.zoom.enabled)?;
        let cue = document.zoom.cues.iter().find(|cue| cue.id == zoom)?;
        match cue.focus {
            ZoomFocus::Pinned { x, y } => Some(Pinned {
                zoom,
                source: cue.span.source,
                at: [x, y],
                crop: document.crop.unwrap_or(UnitRect::FULL),
            }),
            ZoomFocus::Smart | ZoomFocus::Pointer => None,
        }
    }

    pub fn handle(&self, cx: &App) -> Option<Point<Pixels>> {
        let pinned = self.pinned(cx)?;
        let shot = self.shot(On::Video(pinned.source), cx)?;
        let held = self.held.as_ref().filter(|held| held.is_moved);
        let at = held.map_or(pinned.at, |held| shot.in_clip(held.to));
        let clip = shot.clip();
        let at = shot.on_screen(at);
        Some(at.max(&clip.origin).min(&clip.bottom_right()))
    }

    fn set_zoom_place(&mut self, zoom: ZoomId, [x, y]: [f64; 2], how: How, cx: &mut Context<Self>) {
        let set = ZoomSet {
            focus: Some(ZoomFocus::Pinned { x, y }),
            ..ZoomSet::new(zoom)
        };
        let label = fl!("studio-step-zoom-place");
        self.put((Item::Zoom(zoom), set.into()), label, how, cx);
    }

    pub(super) fn put_zoom_place(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(pinned) = self.pinned(cx)
            && let Some(shot) = self.shot(On::Video(pinned.source), cx)
        {
            self.set_zoom_place(pinned.zoom, shot.in_clip(at), How::AtOnce, cx);
        }
    }

    pub(super) fn nudge_zoom_place(
        &mut self,
        pinned: &Pinned,
        by: [f64; 2],
        cx: &mut Context<Self>,
    ) {
        let (at, crop) = (pinned.at, pinned.crop);
        let x = at[0] + by[0] * KEY_STEP * crop.w;
        let y = at[1] + by[1] * KEY_STEP * crop.h;
        let to = [
            x.clamp(crop.x, crop.x + crop.w),
            y.clamp(crop.y, crop.y + crop.h),
        ];
        self.is_zoom_moved_by_keys = true;
        self.show_whole_or_not(cx);
        if to != at {
            self.set_zoom_place(pinned.zoom, to, How::ByAKey, cx);
        }
    }

    fn press_zoom_place(
        &mut self,
        event: &MouseDownEvent,
        on_handle: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        let was_on_handle = std::mem::replace(&mut self.was_on_handle, on_handle);
        if event.click_count == 2 && on_handle && was_on_handle {
            if let Some(Pinned { zoom, crop, .. }) = self.pinned(cx) {
                let middle = [crop.x + crop.w / 2., crop.y + crop.h / 2.];
                self.set_zoom_place(zoom, middle, How::AtOnce, cx);
            }
            return;
        }
        self.hold(Holding::ZoomPlace { on_handle }, event.position, cx);
    }

    pub(super) fn zoom_place(
        &self,
        pinned: &Pinned,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shot = self.shot(On::Video(pinned.source), cx)?;
        let handle = self.handle(cx)?;
        let t = tokens(cx).clone();
        let can_edit = self.can_edit(cx);
        let is_moved = self.held.as_ref().is_some_and(|held| held.is_moved);
        let is_out_of_view = !is_moved && !shot.shows(pinned.at);
        let ring = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let clip = shot.clip();
        let at = handle - clip.origin - point(HANDLE / 2., HANDLE / 2.);
        let percent = |v: f64, from: f64, size: f64| ((v - from) / size * 100.).round();
        let crop = pinned.crop;
        let value = fl!(
            "studio-zoom-place-value",
            across = percent(pinned.at[0], crop.x, crop.w),
            down = percent(pinned.at[1], crop.y, crop.h)
        );
        let grip = div()
            .id("zoom-place")
            .accessible(Role::Slider, fl!("studio-zoom-place-a11y"))
            .aria_value(value)
            .aria_description(fl!("studio-zoom-place-keys"))
            .key_context(CHOICE)
            .absolute()
            .left(at.x)
            .top(at.y)
            .size(HANDLE)
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border(LINE)
            .border_color(t.on_accent)
            .bg(t.accent.opacity(0.7))
            .shadow_md()
            .when(is_out_of_view || !can_edit, |d| d.opacity(OUT_OF_VIEW))
            .when(ring, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset(-LINE * 3.)
                        .rounded_full()
                        .border(LINE)
                        .border_color(t.accent),
                )
            })
            .child(div().size(DOT).rounded_full().bg(t.on_accent))
            .when(can_edit, |d| {
                d.track_focus(&self.focus)
                    .cursor(if is_moved {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    })
                    .hover(|s| s.bg(t.accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e, window, cx| {
                            this.press_zoom_place(e, true, window, cx);
                        }),
                    )
                    .on_key_down(cx.listener(|this, e, _, cx| this.on_key(e, cx)))
            });
        let at = self.in_view(clip, cx);
        let picture = div()
            .id("zoom-place-picture")
            .absolute()
            .left(at.origin.x)
            .top(at.origin.y)
            .w(at.size.width)
            .h(at.size.height)
            .when(can_edit, |d| {
                d.cursor(if is_moved {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::Crosshair
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e, window, cx| {
                        this.press_zoom_place(e, false, window, cx);
                    }),
                )
            })
            .child(grip);
        Some(picture.into_any_element())
    }
}
