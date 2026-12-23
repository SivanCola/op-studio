use super::*;
use jian_core::motion::ease;

const BOUNCY: Spring = Spring::new(400.0, 0.5);

#[test]
fn a_spring_starts_at_rest_and_ends_on_its_target() {
    for spring in [BOUNCY, Spring::new(500.0, 1.0)] {
        assert!(spring.progress(0.0).abs() < 1e-9);
        // No velocity yet: the first millisecond barely moves.
        assert!(spring.progress(1.0) < 1e-3);
        let end = spring.duration_ms();
        for ms in end..end + 500 {
            assert!((spring.progress(ms as f64) - 1.0).abs() <= REST);
        }
    }
}

#[test]
fn only_an_underdamped_spring_overshoots() {
    let highest = |spring: Spring| {
        (0..1_000)
            .map(|ms| spring.progress(f64::from(ms)))
            .fold(0.0, f64::max)
    };
    assert!((highest(BOUNCY) - 1.163).abs() < 1e-3);
    assert!(highest(Spring::new(400.0, 1.0)) <= 1.0);
}

#[test]
fn baked_keyframes_follow_the_spring_between_stops() {
    let travel = [SpringTravel {
        property: "translateY",
        from: 1.0,
        to: 0.0,
    }];
    let keyframes = BOUNCY.keyframes(&travel, false);
    assert!(keyframes.len() <= 20, "{} keyframes", keyframes.len());
    let duration = BOUNCY.duration_ms() as f64;
    let value = |keyframe: &Keyframe| keyframe.values["translateY"].as_f64().expect("number");
    for pair in keyframes.windows(2) {
        let (start, end) = (f64::from(pair[0].offset), f64::from(pair[1].offset));
        assert!(end > start);
        for step in 0..=10 {
            let share = f64::from(step) / 10.0;
            let baked = value(&pair[0]) + (value(&pair[1]) - value(&pair[0])) * share;
            let exact = 1.0 - BOUNCY.progress((start + (end - start) * share) * duration);
            assert!((baked - exact).abs() < 0.012, "{baked} vs {exact}");
        }
    }
}

#[test]
fn the_fade_finishes_early_and_never_goes_back() {
    let keyframes = BOUNCY.keyframes(&[], true);
    let opacity: Vec<f64> = keyframes
        .iter()
        .map(|keyframe| keyframe.values["opacity"].as_f64().expect("number"))
        .collect();
    assert_eq!((opacity[0], opacity[opacity.len() - 1]), (0.0, 1.0));
    assert!(opacity.windows(2).all(|pair| pair[1] >= pair[0]));
    let full = keyframes
        .iter()
        .find(|keyframe| keyframe.values["opacity"] == json!(1.0))
        .expect("opaque");
    assert!(full.offset < 0.5, "opaque at {}", full.offset);
}

#[test]
fn settle_is_the_critically_damped_spring() {
    let spring = Spring::new(500.0, 1.0);
    let duration = spring.duration_ms() as f64;
    for step in 0..=100 {
        let share = f64::from(step) / 100.0;
        let curve = f64::from(ease((&SETTLE).into(), share as f32));
        let exact = spring.progress(share * duration);
        assert!((curve - exact).abs() < 0.015, "{share}: {curve} vs {exact}");
    }
}
