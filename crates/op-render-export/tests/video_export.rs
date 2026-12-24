//! A recording imported, edited and exported, checked by decoding the export.
#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use jian_ops_schema::node::PenNode;
use op_editor_core::motion_export::{
    MotionExportBackground, MotionExportFormat, MotionExportRequest, MotionExportTrigger,
};
use op_editor_core::video_edit::VideoEdit;
use op_editor_core::video_import::VideoPlace;
use op_editor_core::EditorState;
use op_render_export::{export_editor_state, EditorExportScope};
use op_video::{PictureReader, Recording};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

/// A 64x32 board filled by the recording at `path`, and the video layer's id.
fn board_with(path: &Path) -> (EditorState, String) {
    let document = r#"{"version":"1.0","children":[
        {"type":"frame","id":"board","width":64,"height":32,"children":[]}
    ]}"#;
    let document = jian_ops_schema::load_str(document).unwrap().value;
    let mut state = EditorState::from_document(document);
    let request = state.video_request(VideoPlace::Board("board".into()));
    let asset = op_video::import_video(path).unwrap();
    let id = state.insert_video(asset, &request).unwrap();
    (state, id.as_str().to_owned())
}

/// Keep `0..500` and `1500..end` of the recording, the second part where it was.
fn cut_out_the_middle(state: &mut EditorState, id: &str) {
    let parts = |state: &EditorState| -> Vec<String> {
        let node = op_editor_core::NodeId::new(id);
        let node = op_editor_core::walkers::find_node(state.active_children(), &node).unwrap();
        let video = op_editor_core::video_tracks::timeline_video(node).unwrap();
        video.segments.iter().map(|part| part.id.clone()).collect()
    };
    let first = parts(state).remove(0);
    assert!(state.edit_video_segment(id, &first, VideoEdit::SplitAt(500.0)));
    let second = parts(state).remove(1);
    assert!(state.edit_video_segment(id, &second, VideoEdit::SplitAt(1_500.0)));
    let middle = parts(state).remove(1);
    assert!(state.edit_video_segment(id, &middle, VideoEdit::Remove));
    // Cutting closed the gap; move the rest back to where it was.
    let node = op_editor_core::NodeId::new(id);
    let node = op_editor_core::walkers::find_node_mut(state.active_children_mut(), &node).unwrap();
    let PenNode::Image(image) = node else {
        panic!("a video is an image layer")
    };
    let rest = &mut image.video.as_mut().unwrap().segments[1];
    assert_eq!(rest.start_ms, 500);
    rest.start_ms = 1_500;
}

fn export(state: &EditorState, fps: u32) -> Vec<u8> {
    let request = MotionExportRequest {
        root_id: "board".into(),
        format: MotionExportFormat::Mp4,
        trigger: MotionExportTrigger::Mount,
        fps,
        scale: 1.0,
        duration_ms: None,
        repeat: false,
        background: MotionExportBackground::White,
        reduced_motion: None,
    };
    export_editor_state(state, &EditorExportScope::Motion(request))
        .unwrap()
        .bytes
}

#[test]
fn the_exported_pictures_follow_the_edits() {
    // Picture `n` of this recording lasts 100 ms and is a flat grey of
    // luma 20 + 8n.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../op-video/fixtures/levels.mp4");
    let (mut state, id) = board_with(&fixture);
    // Muted throughout, it exports without FFmpeg and without a sound track.
    assert!(state.edit_video_segment(&id, "part-1", VideoEdit::ToggleMuted));
    cut_out_the_middle(&mut state, &id);
    let recording = Recording::parse(export(&state, 10)).unwrap();
    // One more than the recording: exports also show the clip at its end.
    assert_eq!(recording.picture_count(), 25);
    assert!(!recording.has_audio);
    let mut reader = PictureReader::new(Arc::new(recording), 0, 4096);
    for shown in 0..24u32 {
        let picture = reader.picture_at(f64::from(shown) * 100.0 + 50.0).unwrap();
        // The gap holds the last picture before it.
        let expected = if (5..15).contains(&shown) { 4 } else { shown };
        let middle = (picture.width * (picture.height / 2) + picture.width / 2) as usize * 4;
        let grey = f64::from(picture.rgba[middle]);
        let number = (grey * 219.0 / 255.0 + 16.0 - 20.0) / 8.0;
        assert!(
            (number - f64::from(expected)).abs() < 0.4,
            "frame {shown} shows picture {number:.2} instead of {expected}"
        );
    }
}

/// The level of a mono 8 kHz decoding between two times, in full scale.
fn loudness(samples: &[i16], from_ms: usize, to_ms: usize) -> f64 {
    let part = &samples[from_ms * 8..(to_ms * 8).min(samples.len())];
    let power: f64 = part.iter().map(|value| f64::from(*value).powi(2)).sum();
    (power / part.len() as f64).sqrt() / 32768.0
}

fn decoded_sound(movie: &[u8]) -> Vec<i16> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("movie.mp4");
    std::fs::write(&path, movie).unwrap();
    let decoded = Command::new(op_audio::process::executable("ffmpeg"))
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-f", "s16le", "-ar", "8000", "-ac", "1"])
        .arg("pipe:1")
        .output()
        .unwrap();
    assert!(decoded.status.success());
    decoded
        .stdout
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

#[test]
#[ignore = "requires ffmpeg and ffprobe; runs in the native audio integration check"]
fn the_exported_sound_follows_the_edits() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("tone.mp4");
    assert!(Command::new(op_audio::process::executable("ffmpeg"))
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=size=64x32:rate=10:duration=2.4")
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=2.4"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
        .arg(&source)
        .status()
        .unwrap()
        .success());
    let (mut state, id) = board_with(&source);
    let whole = decoded_sound(&export(&state, 10));
    let full = loudness(&whole, 100, 2_300);
    assert!(full > 0.05, "the recording is audible: {full}");

    cut_out_the_middle(&mut state, &id);
    assert!(state.edit_video_segment(&id, "part-1", VideoEdit::Volume(50)));
    let edited = decoded_sound(&export(&state, 10));
    let near = |from, to, share: f64| {
        let level = loudness(&edited, from, to) / full;
        assert!(
            (level - share).abs() < 0.05,
            "{from}..{to} ms plays at {level:.2} instead of {share}"
        );
    };
    near(100, 450, 0.5);
    near(600, 1_400, 0.0);
    near(1_600, 2_300, 1.0);
}
