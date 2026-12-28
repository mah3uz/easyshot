use es_studio::Frame;

/// As long as the fade at a cut, so that no edge clicks.
pub(super) const SEAM: i64 = 240;

pub(super) struct Curve(Vec<(i64, f64)>);

impl Curve {
    pub fn steps(levels: impl IntoIterator<Item = (i64, f64)>) -> Curve {
        let mut points: Vec<(i64, f64)> = Vec::new();
        for (from, level) in levels {
            match points.last() {
                Some(&(_, before)) if before == level => {}
                Some(&(_, before)) => points.extend([(from, before), (from + SEAM, level)]),
                None => points.push((from, level)),
            }
        }
        Curve(points)
    }

    pub fn through(points: Vec<(i64, f64)>) -> Curve {
        Curve(points)
    }

    pub fn add(&self, first: i64, sound: &[Frame], out: &mut [Frame]) {
        let mut done = 0;
        while done < sound.len() {
            let at = first + done as i64;
            let next = self.0.partition_point(|p| p.0 <= at);
            let before = next.checked_sub(1).and_then(|i| self.0.get(i));
            let (from, to) = match (before, self.0.get(next)) {
                (Some(a), Some(b)) => (*a, *b),
                (Some(a), None) => (*a, (i64::MAX, a.1)),
                (None, Some(b)) => ((at, b.1), *b),
                (None, None) => return,
            };
            let left = to.0.saturating_sub(at).min((sound.len() - done) as i64) as usize;
            let part = out[done..].iter_mut().zip(&sound[done..done + left]);
            if from.1 == to.1 {
                let gain = from.1 as f32;
                part.for_each(|(out, x)| *out = [0, 1].map(|c| out[c] + gain * x[c]));
            } else {
                let slope = (to.1 - from.1) / (to.0 - from.0) as f64;
                for (i, (out, x)) in (at - from.0..).zip(part) {
                    let gain = (from.1 + slope * i as f64) as f32;
                    *out = [0, 1].map(|c| out[c] + gain * x[c]);
                }
            }
            done += left;
        }
    }
}
