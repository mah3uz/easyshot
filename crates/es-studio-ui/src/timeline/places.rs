use super::Timeline;
use super::scale::Scale;
use es_ui::tokens::Tokens;
use gpui::{AnyElement, Bounds, Context, IntoElement, Styled, canvas, fill, point, px, size};
use std::ops::Range;

const NARROWEST: f64 = 2.;

pub type Place = (Range<i64>, bool);

impl Timeline {
    pub fn marked_places(&self) -> &[Place] {
        &self.places
    }

    pub(crate) fn mark_places(&mut self, places: Vec<Place>, cx: &mut Context<Self>) {
        if self.places != places {
            self.places = places;
            self.redraw(cx);
        }
    }
}

pub fn over_the_lanes(places: &[Place], scale: &Scale, t: &Tokens) -> Option<AnyElement> {
    let across = |(frames, is_ticked): &Place| {
        let left = scale.x(frames.start as f64);
        let right = scale.x(frames.end as f64).max(left + NARROWEST);
        let is_in_view = right > 0. && left < scale.width();
        is_in_view.then_some((left, right, *is_ticked))
    };
    let shown: Vec<_> = places.iter().filter_map(across).collect();
    if shown.is_empty() {
        return None;
    }
    let (out, stays) = (t.destructive, t.text_tertiary);
    let layer = canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            for (left, right, is_ticked) in shown {
                let colour = if is_ticked { out } else { stays };
                let corner = room.origin + point(px(left as f32), px(0.));
                let wide = px((right - left) as f32);
                let all = Bounds::new(corner, size(wide, room.size.height));
                window.paint_quad(fill(all, colour.opacity(0.28)));
                let top = Bounds::new(corner, size(wide, px(2.)));
                window.paint_quad(fill(top, colour));
            }
        },
    );
    Some(layer.absolute().inset_0().size_full().into_any_element())
}
