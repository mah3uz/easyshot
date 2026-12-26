use es_model::studio::Ticks;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Spring {
    pub k: f64,
    pub c: f64,
    pub m: f64,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SpringStep {
    xx: f64,
    xv: f64,
    vx: f64,
    vv: f64,
}

impl Spring {
    pub fn step(self, seconds: f64) -> SpringStep {
        let a = self.c / (2.0 * self.m);
        let w2 = self.k / self.m;
        let wd = (w2 - a * a).max(1e-9).sqrt();
        let (sin, cos) = (wd * seconds).sin_cos();
        let e = (-a * seconds).exp();
        SpringStep {
            xx: e * (cos + a / wd * sin),
            xv: e * sin / wd,
            vx: -e * w2 / wd * sin,
            vv: e * (cos - a / wd * sin),
        }
    }

    pub fn lag(self) -> Ticks {
        Ticks((self.c / self.k * Ticks::PER_SECOND as f64) as i64)
    }
}

impl SpringStep {
    pub fn apply(self, x: &mut f64, v: &mut f64, target: f64) {
        let y = *x - target;
        let speed = *v;
        *x = target + self.xx * y + self.xv * speed;
        *v = self.vx * y + self.vv * speed;
    }
}

const SAVED_EVERY: i64 = 128;

#[derive(Debug, Clone)]
pub(crate) struct Saved<S> {
    states: Vec<S>,
    last: i64,
}

impl<S: Copy> Saved<S> {
    pub fn new(start: S, last: i64, mut advance: impl FnMut(S, i64) -> S) -> Saved<S> {
        let mut states = vec![start];
        let mut state = start;
        for k in 1..=last {
            state = advance(state, k);
            if k % SAVED_EVERY == 0 {
                states.push(state);
            }
        }
        Saved { states, last }
    }

    pub fn around(&self, position: f64, mut advance: impl FnMut(S, i64) -> S) -> (S, S, f64) {
        let position = position.clamp(0.0, self.last as f64);
        let step = position as i64;
        let saved = step / SAVED_EVERY;
        let mut state = self.states[saved as usize];
        for k in saved * SAVED_EVERY + 1..=step {
            state = advance(state, k);
        }
        let next = if step < self.last {
            advance(state, step + 1)
        } else {
            state
        };
        (state, next, position - step as f64)
    }
}
