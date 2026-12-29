use es_model::studio::Ticks;
use es_studio::Silence;
use std::ops::RangeInclusive;

pub(super) fn seconds(text: &str) -> Result<Ticks, String> {
    let seconds = text.parse::<f64>().ok().filter(|s| *s >= 0.0);
    seconds
        .and_then(Ticks::from_seconds)
        .ok_or_else(|| "a number of seconds, 0 or more".to_owned())
}

pub(super) fn threshold(text: &str) -> Result<i32, String> {
    let db = text
        .parse()
        .ok()
        .filter(|db| Silence::THRESHOLDS_DB.contains(db));
    db.ok_or_else(|| "a whole number of dB from -80 to -10".to_owned())
}

pub(super) fn shortest(text: &str) -> Result<Ticks, String> {
    within(text, Silence::LENGTHS).ok_or_else(|| "from 0.1 to 60 seconds".to_owned())
}

pub(super) fn kept(text: &str) -> Result<Ticks, String> {
    within(text, Silence::KEPT).ok_or_else(|| "from 0 to 5 seconds".to_owned())
}

fn within(text: &str, range: RangeInclusive<Ticks>) -> Option<Ticks> {
    seconds(text).ok().filter(|t| range.contains(t))
}
