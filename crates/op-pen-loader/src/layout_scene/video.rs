//! An image layer's video, as the scene carries it.

use jian_ops_schema::node::VideoMeta;
use jian_scene::layout_scene::SceneVideo;
use std::sync::Arc;

pub(super) fn scene_video(video: &VideoMeta) -> SceneVideo {
    SceneVideo {
        src: video.src.as_arc(),
        autoplay: video.autoplay,
        r#loop: video.r#loop,
        muted: video.muted,
        hold_last_frame: video.hold_last_frame,
        click_to_replay: video.click_to_replay,
        segments: video.segments.as_slice().into(),
        trigger: video.trigger,
        clip_id: video.clip_id.as_deref().map(Arc::from),
        frame: None,
    }
}
