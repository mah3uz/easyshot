use es_model::studio::Ticks;

pub(super) fn seconds(text: &str) -> Result<Ticks, String> {
    let seconds = text.parse::<f64>().ok().filter(|s| *s >= 0.0);
    seconds
        .and_then(Ticks::from_seconds)
        .ok_or_else(|| "a number of seconds, 0 or more".to_owned())
}

pub(super) fn threshold(text: &str) -> Result<i32, String> {
    let db = text.parse().ok().filter(|db| (-80..=-10).contains(db));
    db.ok_or_else(|| "a whole number of dB from -80 to -10".to_owned())
}

pub(super) fn shortest(text: &str) -> Result<Ticks, String> {
    within(text, 100, 60_000).ok_or_else(|| "from 0.1 to 60 seconds".to_owned())
}

pub(super) fn kept(text: &str) -> Result<Ticks, String> {
    within(text, 0, 5_000).ok_or_else(|| "from 0 to 5 seconds".to_owned())
}

fn within(text: &str, from: i64, to: i64) -> Option<Ticks> {
    let range = Ticks::from_millis(from)..=Ticks::from_millis(to);
    seconds(text).ok().filter(|t| range.contains(t))
}
