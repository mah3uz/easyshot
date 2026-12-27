mod camera;
mod cursor;
mod frame;
mod keys;
mod spring;
mod zoom;

pub(crate) use frame::REFERENCE_SHORT_SIDE;
pub use frame::{Motion, SourceRecords};
pub use zoom::{
    TYPING_SPEED, TypingSuggestions, ZoomStrength, ZoomSuggestion, auto_zoom, suggest_typing,
};

use es_model::studio::Ticks;

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn ramp(elapsed: Ticks, length: Ticks) -> f64 {
    if length.0 <= 0 {
        return if elapsed.0 >= 0 { 1.0 } else { 0.0 };
    }
    smooth(elapsed.0 as f64 / length.0 as f64)
}
