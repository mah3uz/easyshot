use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, Neg, Sub};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(transparent)]
pub struct Ticks(pub i64);

const TICKS_PER_MS: i64 = 90;

impl Ticks {
    pub const PER_SECOND: i64 = 90_000;
    pub const ZERO: Ticks = Ticks(0);
    /// 1000 hours, so that adding up thousands of clips cannot overflow.
    pub const MAX: Ticks = Ticks(1000 * 3600 * Self::PER_SECOND);

    pub const fn from_millis(ms: i64) -> Ticks {
        Ticks(ms * TICKS_PER_MS)
    }

    pub fn from_seconds(seconds: f64) -> Option<Ticks> {
        let ms = (seconds * 1000.0).round();
        let limit = (Self::MAX.0 / TICKS_PER_MS) as f64;
        (ms.abs() <= limit).then(|| Ticks::from_millis(ms as i64))
    }

    pub fn to_seconds(self) -> f64 {
        self.nearest_millis() as f64 / 1000.0
    }

    fn nearest_millis(self) -> i64 {
        div_round(self.0.into(), TICKS_PER_MS.into())
    }
}

impl fmt::Display for Ticks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3} s", self.to_seconds())
    }
}

impl Add for Ticks {
    type Output = Ticks;
    fn add(self, other: Ticks) -> Ticks {
        Ticks(self.0 + other.0)
    }
}

impl Sub for Ticks {
    type Output = Ticks;
    fn sub(self, other: Ticks) -> Ticks {
        Ticks(self.0 - other.0)
    }
}

impl Neg for Ticks {
    type Output = Ticks;
    fn neg(self) -> Ticks {
        Ticks(-self.0)
    }
}

fn saturate(n: i128) -> i64 {
    n.clamp(i64::MIN.into(), i64::MAX.into()) as i64
}

fn div_round(n: i128, d: i128) -> i64 {
    saturate((2 * n + d).div_euclid(2 * d))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{num}/{den} is not a frame rate above 0 and up to {max} fps", max = FrameRate::MAX_FPS)]
pub struct InvalidFrameRate {
    num: u32,
    den: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "FrameRate")]
struct Fraction {
    num: u32,
    den: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Fraction", into = "Fraction")]
pub struct FrameRate {
    num: u32,
    den: u32,
}

impl FrameRate {
    /// Shorter frames would be lost when their times are rounded to milliseconds.
    pub const MAX_FPS: u32 = 480;
    pub const FPS_30: FrameRate = FrameRate { num: 30, den: 1 };
    pub const FPS_60: FrameRate = FrameRate { num: 60, den: 1 };

    pub fn new(num: u32, den: u32) -> Result<FrameRate, InvalidFrameRate> {
        if num == 0 || den == 0 || u64::from(num) > u64::from(den) * u64::from(Self::MAX_FPS) {
            return Err(InvalidFrameRate { num, den });
        }
        let (mut a, mut b) = (num, den);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        Ok(FrameRate {
            num: num / a,
            den: den / a,
        })
    }

    pub fn num(self) -> u32 {
        self.num
    }

    pub fn den(self) -> u32 {
        self.den
    }

    pub fn as_f64(self) -> f64 {
        f64::from(self.num) / f64::from(self.den)
    }

    fn ticks_per_num_frames(self) -> i128 {
        i128::from(Ticks::PER_SECOND) * i128::from(self.den)
    }

    /// Rounds up, so a start is never in the frame before, and from the index, so it never drifts.
    pub fn frame_start(self, frame: i64) -> Ticks {
        let n = i128::from(frame) * self.ticks_per_num_frames();
        Ticks(saturate(-(-n).div_euclid(self.num.into())))
    }

    pub fn frame_at(self, t: Ticks) -> i64 {
        saturate((i128::from(t.0) * i128::from(self.num)).div_euclid(self.ticks_per_num_frames()))
    }

    pub fn nearest_frame(self, t: Ticks) -> i64 {
        div_round(
            i128::from(t.0) * i128::from(self.num),
            self.ticks_per_num_frames(),
        )
    }
}

impl Default for FrameRate {
    fn default() -> Self {
        Self::FPS_30
    }
}

impl TryFrom<Fraction> for FrameRate {
    type Error = InvalidFrameRate;
    fn try_from(f: Fraction) -> Result<Self, Self::Error> {
        FrameRate::new(f.num, f.den)
    }
}

impl From<FrameRate> for Fraction {
    fn from(r: FrameRate) -> Self {
        Fraction {
            num: r.num,
            den: r.den,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEN_HOURS: i64 = 36_000;

    fn rates() -> Vec<FrameRate> {
        [
            (24_000, 1001),
            (30_000, 1001),
            (60_000, 1001),
            (120_000, 1001),
            (24, 1),
            (25, 1),
            (30, 1),
            (60, 1),
            (144, 1),
            (480, 1),
            (1, 10),
            (59_940, 1000),
            (16_777, 280),
        ]
        .into_iter()
        .map(|(n, d)| FrameRate::new(n, d).unwrap())
        .collect()
    }

    #[test]
    fn every_frame_of_ten_hours_survives_ticks_and_seconds() {
        for r in rates() {
            let last = r.frame_at(Ticks(TEN_HOURS * Ticks::PER_SECOND));
            for n in (0..=last).step_by(7).chain(last - 100..=last) {
                let start = r.frame_start(n);
                assert_eq!(r.frame_at(start), n, "{r:?}");
                assert_eq!(r.frame_at(start - Ticks(1)), n - 1, "{r:?}");
                assert_eq!(r.nearest_frame(start), n, "{r:?}");
                let echoed = Ticks::from_seconds(start.to_seconds()).unwrap();
                assert_eq!(r.nearest_frame(echoed), n, "{r:?} through seconds");
            }
        }
    }

    #[test]
    fn ntsc_rates_do_not_drift_over_ten_hours() {
        let r = FrameRate::new(30_000, 1001).unwrap();
        assert_eq!(r.frame_start(1), Ticks(3003));
        assert_eq!(r.frame_start(1_078_920), Ticks(1_078_920 * 3003));

        let r = FrameRate::new(24_000, 1001).unwrap();
        let starts: Vec<_> = (0..5).map(|n| r.frame_start(n).0).collect();
        assert_eq!(starts, [0, 3754, 7508, 11_262, 15_015]);
        assert_eq!(r.frame_start(863_136), Ticks(863_136 / 4 * 15_015));
    }

    #[test]
    fn floor_and_nearest_split_a_frame_at_its_end_and_its_middle() {
        let r = FrameRate::FPS_30;
        assert_eq!((r.frame_at(Ticks(2999)), r.frame_at(Ticks(3000))), (0, 1));
        assert_eq!(
            (r.nearest_frame(Ticks(1499)), r.nearest_frame(Ticks(1500))),
            (0, 1)
        );
        assert_eq!((r.frame_at(Ticks(-1)), r.nearest_frame(Ticks(-1))), (-1, 0));
        assert_eq!(r.frame_start(-1), Ticks(-3000));
    }

    #[test]
    fn a_time_with_three_decimals_is_exact_both_ways() {
        for ms in (0..TEN_HOURS * 1000).step_by(997).chain([-1, 1, 12_345]) {
            let seconds = ms as f64 / 1000.0;
            let t = Ticks::from_seconds(seconds).unwrap();
            assert_eq!(t, Ticks(ms * 90));
            assert_eq!(t.to_seconds(), seconds);
        }
        assert_eq!(Ticks(1500).to_seconds(), 0.017);
        assert_eq!(Ticks(1_111_050).to_string(), "12.345 s");
    }

    #[test]
    fn seconds_that_are_no_time_are_refused() {
        for bad in [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e12, -1e12] {
            assert_eq!(Ticks::from_seconds(bad), None);
        }
        assert_eq!(Ticks::from_seconds(3_600_000.0), Some(Ticks::MAX));
        assert_eq!(Ticks::from_seconds(3_600_000.001), None);
    }

    #[test]
    fn extreme_indexes_saturate_instead_of_wrapping() {
        let slow = FrameRate::new(1, u32::MAX).unwrap();
        assert_eq!(slow.frame_start(i64::MAX), Ticks(i64::MAX));
        assert_eq!(slow.frame_start(i64::MIN), Ticks(i64::MIN));
        assert_eq!(
            FrameRate::FPS_60.frame_at(Ticks(i64::MIN)),
            i64::MIN / 1500 - 1
        );
    }

    #[test]
    fn a_rate_is_reduced_and_an_impossible_one_does_not_parse() {
        assert_eq!(FrameRate::new(60_000, 2000), Ok(FrameRate::FPS_30));
        for bad in [(0, 1), (30, 0), (0, 0), (481, 1), (u32::MAX, 1)] {
            assert!(FrameRate::new(bad.0, bad.1).is_err());
        }
        let r: FrameRate = serde_json::from_str(r#"{"num":60000,"den":1001}"#).unwrap();
        assert_eq!((r.num(), r.den()), (60_000, 1001));
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"num":60000,"den":1001}"#
        );
        assert!(serde_json::from_str::<FrameRate>(r#"{"num":30,"den":0}"#).is_err());
    }

    #[test]
    fn ticks_are_whole_numbers_in_a_file() {
        assert_eq!(serde_json::to_string(&Ticks(-90)).unwrap(), "-90");
        assert!(serde_json::from_str::<Ticks>("1.5").is_err());
    }
}
