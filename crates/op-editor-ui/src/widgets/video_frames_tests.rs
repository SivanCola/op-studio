use super::*;
use crate::layout_scene::{NodeKind, SceneVideo};
use jian_ops_schema::motion::MotionTrigger;
use op_editor_core::video_tracks::VideoSegment;

fn video(id: &str, trigger: MotionTrigger) -> SceneNode {
    let part = |id: &str, start_ms, trim_start_ms| VideoSegment {
        id: id.into(),
        start_ms,
        trim_start_ms,
        duration_ms: 500,
        volume: 1.0,
        muted: false,
    };
    let mut node = SceneNode::leaf(id, NodeKind::Rect);
    node.video = Some(SceneVideo {
        src: format!("source of {id}").into(),
        autoplay: true,
        r#loop: false,
        muted: false,
        hold_last_frame: true,
        click_to_replay: false,
        segments: vec![part("a", 0, 2_000), part("b", 1_000, 0)].into(),
        trigger,
        clip_id: None,
        frame: None,
    });
    node
}

fn positions(root: &mut SceneNode, time_ms: f64) -> Vec<(String, f64)> {
    let mut asked = Vec::new();
    let mut picture = |request: PictureRequest<'_>| {
        asked.push((request.source.to_string(), request.position_ms));
        Ok::<_, ()>(Some(VideoFrame {
            width: 1,
            height: 1,
            id: 1,
            rgba: vec![0; 4].into(),
        }))
    };
    fill_video_frames(root, &ClipTrigger::Mount, time_ms, &mut picture).unwrap();
    asked
}

#[test]
fn only_visible_videos_of_the_clip_ask_for_the_picture_of_their_part() {
    let mut root = SceneNode::leaf("root", NodeKind::Frame);
    let mut hidden = video("hidden", MotionTrigger::Mount);
    hidden.hidden = true;
    root.children = vec![
        video("mount", MotionTrigger::Mount),
        video("in view", MotionTrigger::InView),
        hidden,
    ];
    assert!(plays_video(&root, &ClipTrigger::Mount));
    for (time_ms, position_ms) in [(0.0, 2_000.0), (700.0, 2_499.0), (1_200.0, 200.0)] {
        assert_eq!(
            positions(&mut root, time_ms),
            [("source of mount".to_owned(), position_ms)]
        );
    }
    let shown = |index: usize| root.children[index].video.as_ref().unwrap().frame.is_some();
    assert_eq!([shown(0), shown(1), shown(2)], [true, false, false]);
}

#[test]
fn a_failed_picture_stops_the_walk() {
    let mut root = video("mount", MotionTrigger::Mount);
    let mut picture = |_: PictureRequest<'_>| Err("broken");
    let result = fill_video_frames(&mut root, &ClipTrigger::Mount, 0.0, &mut picture);
    assert_eq!(result, Err("broken"));
}
