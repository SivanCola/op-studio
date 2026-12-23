//! Physical springs, baked into ordinary keyframes.
//!
//! The document's curves stop at 1, so none of them can overshoot. A spring
//! preset therefore samples the damped oscillator and stores the samples as
//! linear keyframes: Play, every export and older versions of the app show
//! the same bounce without a new easing kind.
//!
//! A spring that does not overshoot needs none of that. [`SETTLE`] is the
//! cubic-bezier closest to a critically damped spring, and two keyframes
//! carry it.

use jian_ops_schema::events::ExtraJson;
use jian_ops_schema::motion::{Easing, Keyframe};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// The rest curve of a critically damped spring over its settle time, to
/// within 1.5% of the travel. Unlike `emphasizedDecelerate`, which covers 40%
/// of the way in the first frame of a 400 ms move, it picks up speed first.
pub const SETTLE: Easing = Easing::CubicBezier(0.251, 0.26, 0.111, 1.0);

/// The travel left when a spring counts as settled.
const REST: f64 = 0.005;
/// How far a linear keyframe segment may stray from the spring.
const TOLERANCE: f64 = 0.005;
/// Settle times round up to this, so durations read as authored numbers.
const DURATION_STEP_MS: u64 = 10;
const MAX_DURATION_MS: u64 = 5_000;

/// A damped spring travelling from 0 to 1, starting at rest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    /// Period of the undamped spring: smaller is stiffer.
    pub response_ms: f64,
    /// Damping ratio: 1 never overshoots, lower values bounce more.
    pub damping: f64,
}

/// One animated property of a baked spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringTravel {
    pub property: &'static str,
    pub from: f64,
    pub to: f64,
}

impl Spring {
    pub const fn new(response_ms: f64, damping: f64) -> Self {
        Self {
            response_ms,
            damping,
        }
    }

    /// Progress at `time_ms`. Exceeds 1 while the spring overshoots.
    pub fn progress(self, time_ms: f64) -> f64 {
        let omega = TAU / self.response_ms;
        if self.damping >= 1.0 {
            return 1.0 - (1.0 + omega * time_ms) * (-omega * time_ms).exp();
        }
        let damped = omega * (1.0 - self.damping * self.damping).sqrt();
        let decay = self.damping * omega;
        let (sin, cos) = (damped * time_ms).sin_cos();
        1.0 - (-decay * time_ms).exp() * (cos + decay / damped * sin)
    }

    /// When the spring stays within [`REST`] of its target for good.
    pub fn duration_ms(self) -> u64 {
        let last_moving = (0..MAX_DURATION_MS)
            .rev()
            .find(|&ms| (1.0 - self.progress(ms as f64)).abs() > REST)
            .unwrap_or(0);
        (last_moving + 1).next_multiple_of(DURATION_STEP_MS)
    }

    /// `(time, progress)` samples whose straight connections stay within
    /// [`TOLERANCE`] of the spring. The last one is exactly at rest.
    fn samples(self) -> Vec<(u64, f64)> {
        let duration = self.duration_ms();
        let at = |ms: u64| {
            if ms >= duration {
                1.0
            } else {
                self.progress(ms as f64)
            }
        };
        let fits = |start: u64, end: u64| {
            let (from, to) = (at(start), at(end));
            (start..=end).all(|ms| {
                let share = (ms - start) as f64 / (end - start) as f64;
                (from + (to - from) * share - at(ms)).abs() <= TOLERANCE
            })
        };
        let mut samples = vec![(0, 0.0)];
        let mut start = 0;
        while start < duration {
            let mut end = start + 1;
            while end < duration && fits(start, end + 1) {
                end += 1;
            }
            samples.push((end, at(end)));
            start = end;
        }
        samples
    }

    /// The spring as keyframes for [`Easing::Linear`] over
    /// [`Self::duration_ms`]. With `fade`, opacity runs beside the travel and
    /// finishes as the target is first reached, so the bounce is fully
    /// visible and opacity itself never bounces.
    pub fn keyframes(self, travel: &[SpringTravel], fade: bool) -> Vec<Keyframe> {
        let duration = self.duration_ms() as f64;
        let samples = self.samples();
        let last = samples.len() - 1;
        samples
            .iter()
            .enumerate()
            .map(|(index, &(ms, progress))| {
                let mut values: BTreeMap<String, Value> = travel
                    .iter()
                    .map(|axis| {
                        let value = if index == last {
                            axis.to
                        } else {
                            round(axis.from + (axis.to - axis.from) * progress)
                        };
                        (axis.property.to_owned(), json!(value))
                    })
                    .collect();
                if fade {
                    values.insert("opacity".to_owned(), json!(round(peak(&samples, index))));
                }
                Keyframe {
                    offset: if index == last {
                        1.0
                    } else {
                        round(ms as f64 / duration) as f32
                    },
                    values,
                    extra: ExtraJson::default(),
                }
            })
            .collect()
    }
}

/// The furthest the spring has come by sample `index`, held at 1.
fn peak(samples: &[(u64, f64)], index: usize) -> f64 {
    if index + 1 == samples.len() {
        return 1.0;
    }
    samples[..=index]
        .iter()
        .fold(0.0, |best: f64, &(_, progress)| best.max(progress))
        .min(1.0)
}

/// Three decimals: well below a pixel or an opacity step, and short in JSON.
pub(crate) fn round(value: f64) -> f64 {
    (value * 1_000.0).round() / 1_000.0
}

#[cfg(test)]
#[path = "motion_spring_tests.rs"]
mod tests;
