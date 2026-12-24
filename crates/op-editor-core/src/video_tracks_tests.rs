use super::*;

pub(crate) fn part(id: &str, start_ms: u64, trim_start_ms: u64, duration_ms: u64) -> VideoSegment {
    VideoSegment {
        id: id.into(),
        start_ms,
        trim_start_ms,
        duration_ms,
        volume: 1.0,
        muted: false,
    }
}

fn check(segments: Vec<VideoSegment>) -> Result<(), VideoTimelineError> {
    let timeline = VideoTimeline {
        segments,
        trigger: MotionTrigger::Mount,
        clip_id: None,
    };
    validate_video_timeline(&timeline, 5_000)
}

#[test]
fn parts_must_fit_the_recording_and_not_overlap() {
    assert_eq!(
        check(vec![part("a", 0, 0, 1_000), part("b", 1_000, 4_000, 1_000)]),
        Ok(())
    );
    assert_eq!(check(Vec::new()), Err(VideoTimelineError::NoSegments));
    for broken in [
        vec![part("a", 0, 4_500, 1_000)],
        vec![part("a", 0, 0, 0)],
        vec![part("a", 0, 0, 1_000), part("b", 999, 0, 1_000)],
        vec![part("a", 599_500, 0, 1_000)],
        vec![part("a", 0, u64::MAX, 1_000)],
    ] {
        assert_eq!(check(broken), Err(VideoTimelineError::InvalidTiming));
    }
    assert_eq!(
        check(vec![part("a", 0, 0, 100), part("a", 100, 0, 100)]),
        Err(VideoTimelineError::InvalidId)
    );
    let mut loud = part("a", 0, 0, 100);
    loud.volume = f32::NAN;
    assert_eq!(check(vec![loud]), Err(VideoTimelineError::InvalidVolume));
}

#[test]
fn a_manual_video_needs_the_clip_it_follows() {
    let timeline = VideoTimeline {
        segments: vec![part("a", 0, 0, 100)],
        trigger: MotionTrigger::Manual,
        clip_id: Some(" ".into()),
    };
    assert_eq!(
        validate_video_timeline(&timeline, 100),
        Err(VideoTimelineError::ManualClipMissing)
    );
}

#[test]
fn only_parts_with_sound_are_audible() {
    let mut video = crate::video_node_props::default_video_meta();
    let mut muted = part("b", 100, 0, 100);
    muted.muted = true;
    let mut silent = part("c", 200, 0, 100);
    silent.volume = 0.0;
    video.segments = vec![part("a", 0, 0, 100), muted, silent];
    assert_eq!(audible_segments(&video).count(), 0);
    video.has_audio = true;
    let ids: Vec<_> = audible_segments(&video)
        .map(|part| part.id.as_str())
        .collect();
    assert_eq!(ids, ["a"]);
}
