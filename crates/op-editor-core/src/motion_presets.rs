//! The Motion section's preset menu and the stagger rule.
//!
//! Every preset is an ordinary [`NodeAnimation`] built from existing schema
//! fields, so applying one writes nothing the document format does not
//! already have. Entrances ease along [`SETTLE`]; shapes that need more than
//! the curve (the springs, pulse) carry sampled keyframes and play linearly.

use crate::motion_spring::{round, Spring, SpringTravel, SETTLE};
use jian_ops_schema::events::ExtraJson;
use jian_ops_schema::motion::{
    Easing, Iterations, Keyframe, MotionTrigger, NodeAnimation, NodeAnimationFillMode,
};
use serde_json::{json, Value};

/// Gap between staggered children unless the person picks another.
pub const STAGGER_STEP_MS: u64 = 60;

const ENTRANCE_MS: u64 = 500;
const PULSE_STEPS: u32 = 12;

/// Presets in menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MotionPreset {
    FadeIn,
    SlideUp,
    SlideDown,
    SlideLeft,
    SlideRight,
    ScaleIn,
    SpringUp,
    SpringIn,
    Pop,
    RotateIn,
    Pulse,
    Spin,
    /// Two empty keyframes to fill in by hand.
    Custom,
}

impl MotionPreset {
    pub const ALL: [MotionPreset; 13] = [
        Self::FadeIn,
        Self::SlideUp,
        Self::SlideDown,
        Self::SlideLeft,
        Self::SlideRight,
        Self::ScaleIn,
        Self::SpringUp,
        Self::SpringIn,
        Self::Pop,
        Self::RotateIn,
        Self::Pulse,
        Self::Spin,
        Self::Custom,
    ];

    /// i18n key + English fallback for the menu row.
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::FadeIn => ("motion.preset.fadeIn", "Fade in"),
            Self::SlideUp => ("motion.preset.slideUp", "Slide up"),
            Self::SlideDown => ("motion.preset.slideDown", "Slide down"),
            Self::SlideLeft => ("motion.preset.slideLeft", "Slide left"),
            Self::SlideRight => ("motion.preset.slideRight", "Slide right"),
            Self::ScaleIn => ("motion.preset.scaleIn", "Scale in"),
            Self::SpringUp => ("motion.preset.springUp", "Spring up"),
            Self::SpringIn => ("motion.preset.springIn", "Spring in"),
            Self::Pop => ("motion.preset.pop", "Pop"),
            Self::RotateIn => ("motion.preset.rotateIn", "Rotate in"),
            Self::Pulse => ("motion.preset.pulse", "Pulse"),
            Self::Spin => ("motion.preset.spin", "Spin"),
            Self::Custom => ("motion.preset.custom", "Custom"),
        }
    }

    /// The preset as an animation with `trigger`. A manual trigger also
    /// needs an id before the animation is valid; the caller supplies it.
    pub fn animation(self, trigger: MotionTrigger) -> NodeAnimation {
        let (keyframes, duration_ms, easing, iterations) = match self {
            Self::FadeIn => (
                two(json!({"opacity": 0}), json!({"opacity": 1})),
                300,
                Easing::Standard,
                Iterations::Count(1),
            ),
            Self::SlideUp => slide("translateY", 16.0),
            Self::SlideDown => slide("translateY", -16.0),
            // Slides toward the named side: left starts to the right.
            Self::SlideLeft => slide("translateX", 16.0),
            Self::SlideRight => slide("translateX", -16.0),
            Self::ScaleIn => (
                two(
                    json!({"opacity": 0, "scaleX": 0.92, "scaleY": 0.92}),
                    json!({"opacity": 1, "scaleX": 1, "scaleY": 1}),
                ),
                ENTRANCE_MS,
                SETTLE,
                Iterations::Count(1),
            ),
            Self::SpringUp => sprung(
                Spring::new(460.0, 0.62),
                &[SpringTravel {
                    property: "translateY",
                    from: 28.0,
                    to: 0.0,
                }],
                true,
            ),
            Self::SpringIn => sprung(Spring::new(420.0, 0.6), &scale_from(0.86), true),
            Self::Pop => sprung(Spring::new(380.0, 0.5), &scale_from(0.8), false),
            Self::RotateIn => (
                two(
                    json!({"opacity": 0, "rotation": -8}),
                    json!({"opacity": 1, "rotation": 0}),
                ),
                400,
                Easing::Standard,
                Iterations::Count(1),
            ),
            Self::Pulse => (pulse(1.04), 1200, Easing::Linear, Iterations::Infinite),
            Self::Spin => (
                two(json!({"rotation": 0}), json!({"rotation": 360})),
                1000,
                Easing::Linear,
                Iterations::Infinite,
            ),
            Self::Custom => (
                two(json!({}), json!({})),
                300,
                Easing::Standard,
                Iterations::Count(1),
            ),
        };
        play_once_filled(trigger, keyframes, duration_ms, easing, iterations)
    }

    /// The shape this preset had before the spring curves. Documents that
    /// used it keep it, and the Motion section still names it.
    pub(crate) fn earlier_animation(self, trigger: MotionTrigger) -> Option<NodeAnimation> {
        let (keyframes, duration_ms, easing, iterations) = match self {
            Self::SlideUp | Self::SlideDown | Self::SlideLeft | Self::SlideRight => (
                self.animation(trigger).keyframes,
                400,
                Easing::EmphasizedDecelerate,
                Iterations::Count(1),
            ),
            Self::ScaleIn => (
                self.animation(trigger).keyframes,
                300,
                Easing::EmphasizedDecelerate,
                Iterations::Count(1),
            ),
            Self::Pop => (
                vec![
                    keyframe(0.0, json!({"scaleX": 0.8, "scaleY": 0.8})),
                    keyframe(0.6, json!({"scaleX": 1.05, "scaleY": 1.05})),
                    keyframe(1.0, json!({"scaleX": 1, "scaleY": 1})),
                ],
                400,
                Easing::Linear,
                Iterations::Count(1),
            ),
            Self::Pulse => (
                vec![
                    keyframe(0.0, json!({"scaleX": 1, "scaleY": 1})),
                    keyframe(0.5, json!({"scaleX": 1.04, "scaleY": 1.04})),
                    keyframe(1.0, json!({"scaleX": 1, "scaleY": 1})),
                ],
                1200,
                Easing::Linear,
                Iterations::Infinite,
            ),
            _ => return None,
        };
        Some(play_once_filled(
            trigger,
            keyframes,
            duration_ms,
            easing,
            iterations,
        ))
    }
}

fn play_once_filled(
    trigger: MotionTrigger,
    keyframes: Vec<Keyframe>,
    duration_ms: u64,
    easing: Easing,
    iterations: Iterations,
) -> NodeAnimation {
    NodeAnimation {
        trigger,
        id: None,
        keyframes,
        duration_ms,
        delay_ms: 0,
        easing,
        iterations,
        fill_mode: NodeAnimationFillMode::Forwards,
        once: true,
        extra: ExtraJson::default(),
    }
}

/// `delay = base + i × step` for the `index`-th staggered child.
pub fn stagger_delay(base_ms: u64, step_ms: u64, index: usize) -> u64 {
    base_ms.saturating_add(step_ms.saturating_mul(index as u64))
}

fn slide(property: &str, distance: f64) -> (Vec<Keyframe>, u64, Easing, Iterations) {
    (
        two(
            json!({"opacity": 0, property: distance}),
            json!({"opacity": 1, property: 0}),
        ),
        ENTRANCE_MS,
        SETTLE,
        Iterations::Count(1),
    )
}

fn scale_from(from: f64) -> [SpringTravel; 2] {
    ["scaleX", "scaleY"].map(|property| SpringTravel {
        property,
        from,
        to: 1.0,
    })
}

fn sprung(
    spring: Spring,
    travel: &[SpringTravel],
    fade: bool,
) -> (Vec<Keyframe>, u64, Easing, Iterations) {
    (
        spring.keyframes(travel, fade),
        spring.duration_ms(),
        Easing::Linear,
        Iterations::Count(1),
    )
}

/// One breath from 1 to `peak` and back on a cosine, so it slows into both
/// ends and loops without a corner.
fn pulse(peak: f64) -> Vec<Keyframe> {
    (0..=PULSE_STEPS)
        .map(|step| {
            let share = f64::from(step) / f64::from(PULSE_STEPS);
            let swell = (1.0 - (share * std::f64::consts::TAU).cos()) / 2.0;
            // Four decimals: the whole travel is only a few hundredths.
            let scale = round((1.0 + (peak - 1.0) * swell) * 10.0) / 10.0;
            keyframe(
                round(share) as f32,
                json!({"scaleX": scale, "scaleY": scale}),
            )
        })
        .collect()
}

fn two(from: Value, to: Value) -> Vec<Keyframe> {
    vec![keyframe(0.0, from), keyframe(1.0, to)]
}

fn keyframe(offset: f32, values: Value) -> Keyframe {
    let Value::Object(values) = values else {
        unreachable!("presets spell their values as objects");
    };
    Keyframe {
        offset,
        values: values.into_iter().collect(),
        extra: ExtraJson::default(),
    }
}

#[cfg(test)]
#[path = "motion_presets_tests.rs"]
mod tests;
