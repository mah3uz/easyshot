use crate::error::ComposeError;
use es_geom::Rect;
use es_model::studio::MotionBlur;

const TAP_STEP: f64 = 1.5;
const LEAST_TAPS: f64 = 16.0;
const MOST_TAPS: f64 = 64.0;

/// Half of a smear lies ahead of the picture and half behind it, so a blur never moves it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Smear {
    blur: MotionBlur,
    taps: f64,
    pub reach: [f64; 2],
}

impl Smear {
    pub const NONE: Self = Self {
        blur: MotionBlur {
            x: 0.0,
            y: 0.0,
            radial: 0.0,
            center: es_geom::Point::ZERO,
        },
        taps: 0.0,
        reach: [0.0; 2],
    };

    pub fn new(blur: MotionBlur, over: Rect) -> Result<Self, ComposeError> {
        let MotionBlur {
            x,
            y,
            radial,
            center,
        } = blur;
        if ![x, y, radial, center.x, center.y]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(ComposeError::NotFinite);
        }
        if [x, y, radial] == [0.0; 3] {
            return Ok(Self::NONE);
        }
        let furthest = |add: f64, from: f64, to: f64, center: f64| {
            let at = |edge: f64| (add + radial * (edge - center)).abs();
            at(from).max(at(to))
        };
        let across = furthest(x, over.x0, over.x1, center.x);
        let down = furthest(y, over.y0, over.y1, center.y);
        Ok(Self {
            blur,
            taps: (across.hypot(down) / TAP_STEP)
                .ceil()
                .clamp(LEAST_TAPS, MOST_TAPS),
            reach: [across / 2.0, down / 2.0],
        })
    }

    pub fn rows(&self) -> [[f64; 4]; 2] {
        let MotionBlur {
            x,
            y,
            radial,
            center,
        } = self.blur;
        let [across, down] = self.reach;
        [
            [x, y, radial, self.taps],
            [center.x, center.y, across, down],
        ]
    }
}
