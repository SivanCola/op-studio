//! The entrances the motion recipes hand out.
//!
//! Each structural role moves in its own way, so a generated screen does not
//! repeat one fade-up everywhere: a full-bleed hero settles back from a slight
//! zoom, the headline follows it, a sideways rail arrives from its trailing
//! edge, picture tiles grow into place and everything else rises. All of them
//! run on the curve of a critically damped spring and never overshoot; a
//! bounce is an accent for the designer to add, not a default.

use jian_ops_schema::motion::{Easing, MotionTrigger, NodeAnimation};
use op_editor_core::motion_spring::SETTLE;
use serde_json::{json, Value};

const HERO_MS: u64 = 620;
const DISPLAY_MS: u64 = 500;
const DISPLAY_DELAY_MS: u64 = 100;
const ITEM_MS: u64 = 520;

/// The delay a long family approaches but never passes.
const STAGGER_LIMIT_MS: f64 = 280.0;
/// Each gap between neighbours is this share of the one before it.
const STAGGER_DECAY: f64 = 0.78;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entrance {
    /// A full-bleed hero. It keeps covering its edges while it settles.
    HeroZoom,
    /// A hero inside the page margins.
    HeroRise,
    Display,
    /// A family member arriving from below.
    ItemRise,
    /// A member of a sideways rail arriving from the trailing edge.
    ItemFromTrailing,
    /// A picture tile growing into place.
    ItemGrow,
}

impl Entrance {
    const ALL: [Self; 6] = [
        Self::HeroZoom,
        Self::HeroRise,
        Self::Display,
        Self::ItemRise,
        Self::ItemFromTrailing,
        Self::ItemGrow,
    ];

    /// The declaration for the `index`-th node entering together.
    pub(super) fn declaration(self, index: usize) -> Value {
        let (trigger, start, end, duration, delay) = match self {
            Self::HeroZoom => (
                "mount",
                json!({"opacity": 0, "scaleX": 1.04, "scaleY": 1.04}),
                json!({"opacity": 1, "scaleX": 1, "scaleY": 1}),
                HERO_MS,
                0,
            ),
            Self::HeroRise => rise("mount", 28, HERO_MS, 0),
            Self::Display => rise("mount", 16, DISPLAY_MS, DISPLAY_DELAY_MS),
            Self::ItemRise => rise("inView", 24, ITEM_MS, stagger(index)),
            Self::ItemFromTrailing => (
                "inView",
                json!({"opacity": 0, "translateX": 32}),
                json!({"opacity": 1, "translateX": 0}),
                ITEM_MS,
                stagger(index),
            ),
            Self::ItemGrow => (
                "inView",
                json!({"opacity": 0, "scaleX": 0.94, "scaleY": 0.94}),
                json!({"opacity": 1, "scaleX": 1, "scaleY": 1}),
                ITEM_MS,
                stagger(index),
            ),
        };
        json!({
            "trigger": trigger,
            "keyframes": [
                {"offset": 0, "values": start},
                {"offset": 1, "values": end}
            ],
            "durationMs": duration,
            "delayMs": delay,
            "easing": SETTLE,
            "fillMode": "forwards",
            "once": true
        })
    }
}

fn rise(
    trigger: &'static str,
    distance: i64,
    duration: u64,
    delay: u64,
) -> (&'static str, Value, Value, u64, u64) {
    (
        trigger,
        json!({"opacity": 0, "translateY": distance}),
        json!({"opacity": 1, "translateY": 0}),
        duration,
        delay,
    )
}

/// The first items separate clearly and later ones close up, so a long
/// family still finishes together.
pub(super) fn stagger(index: usize) -> u64 {
    let index = i32::try_from(index).unwrap_or(i32::MAX);
    (STAGGER_LIMIT_MS * (1.0 - STAGGER_DECAY.powi(index))).round() as u64
}

/// Whether a recipe wrote `animation`, in this version or an earlier one.
/// The delay is free: it only says which member of a family the node was.
pub(super) fn is_recipe_animation(animation: &NodeAnimation) -> bool {
    is_earlier_recipe(animation)
        || Entrance::ALL.into_iter().any(|entrance| {
            serde_json::from_value::<NodeAnimation>(entrance.declaration(0)).is_ok_and(
                |mut recipe| {
                    recipe.delay_ms = animation.delay_ms;
                    recipe == *animation
                },
            )
        })
}

fn is_earlier_recipe(animation: &NodeAnimation) -> bool {
    matches!(
        (animation.trigger, animation.duration_ms, &animation.easing),
        (MotionTrigger::InView, 320, Easing::Standard)
            | (MotionTrigger::Mount, 400, Easing::EmphasizedDecelerate)
            | (MotionTrigger::Mount, 300, Easing::Standard)
    )
}
