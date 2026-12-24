//! Bring a video file into a document: check it, convert it when the built-in
//! decoder cannot show it, and take its first picture as the poster.

use crate::reader::PictureReader;
use crate::{Recording, VideoError, MAX_VIDEO_BYTES, MAX_VIDEO_DURATION_MS};
use base64::Engine as _;
use op_editor_core::video_import::VideoAsset;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

/// Longest edge of a poster in pixels.
const POSTER_EDGE: u32 = 2048;

/// Pictures decoded at the start and end of a recording to find coding tools
/// the decoder lacks before the recording is embedded.
const CHECKED_PICTURES: usize = 24;

pub fn import_video(path: &Path) -> Result<VideoAsset, VideoError> {
    let bytes = std::fs::metadata(path)?.len();
    if bytes == 0 || bytes > MAX_VIDEO_BYTES {
        return Err(VideoError::FileSize { bytes });
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Video")
        .to_owned();
    let original = std::fs::read(path)?;
    let (data, poster, recording) = match check(original) {
        Ok(checked) => checked,
        // Converting would not make these acceptable.
        Err(error @ (VideoError::Duration | VideoError::FileSize { .. })) => return Err(error),
        Err(reason) => check(convert(path, &reason)?)?,
    };
    Ok(VideoAsset {
        name,
        // Named after the container's common label: some browsers refuse
        // `video/quicktime` although they play the same streams.
        source: data_url("video/mp4", &data).into(),
        poster,
        width: recording.width,
        height: recording.height,
        duration_ms: recording.duration_ms,
        has_audio: recording.has_audio,
    })
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{mime};base64,{encoded}")
}

/// Read the recording and decode pictures from both of its ends.
fn check(data: Vec<u8>) -> Result<(Vec<u8>, String, Arc<Recording>), VideoError> {
    let recording = Arc::new(Recording::parse(data.clone())?);
    let mut reader = PictureReader::new(recording.clone(), 0, POSTER_EDGE);
    let first = reader.picture_at(0.0)?;
    let times: Vec<f64> = recording.picture_times_ms().collect();
    let tail = times.len().saturating_sub(CHECKED_PICTURES);
    for time in times
        .iter()
        .take(CHECKED_PICTURES)
        .chain(&times[tail.max(CHECKED_PICTURES.min(times.len()))..])
    {
        reader.picture_at(*time)?;
    }
    let mut poster = Vec::new();
    let mut encoder = png::Encoder::new(&mut poster, first.width, first.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&first.rgba))
        .map_err(|error| VideoError::Io(error.to_string()))?;
    Ok((data, data_url("image/png", &poster), recording))
}

/// Re-encode with FFmpeg as H.264 that fits in a document.
fn convert(path: &Path, reason: &VideoError) -> Result<Vec<u8>, VideoError> {
    let duration_ms = op_audio::media_duration_ms(path)
        .map_err(|error| converter_error(error, reason))?
        .ok_or(VideoError::Duration)?;
    if duration_ms == 0 || duration_ms > MAX_VIDEO_DURATION_MS {
        return Err(VideoError::Duration);
    }
    let directory = tempfile::tempdir()?;
    let output = directory.path().join("converted.mp4");
    let mut last = None;
    for encoder in ENCODERS {
        let mut command = Command::new(op_audio::process::executable("ffmpeg"));
        command
            .args(["-v", "error", "-nostdin", "-y"])
            .args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(path)
            .args(["-map", "0:v:0", "-map", "0:a:0?", "-sn", "-dn"])
            .args(["-vf", FILTER, "-c:v", encoder])
            .args(["-g", "30", "-b:v", &bit_rate(duration_ms).to_string()])
            .args(["-c:a", "aac", "-b:a", &AUDIO_BIT_RATE.to_string()])
            .args(["-movflags", "+faststart"])
            .arg(&output);
        let log = directory.path().join("convert.log");
        match op_audio::process::run(command, &log, directory.path(), CONVERT_SECONDS) {
            Ok(()) => return Ok(std::fs::read(&output)?),
            // Another encoder would take just as long.
            Err(error @ op_audio::AudioError::TimedOut(_)) => {
                return Err(converter_error(error, reason))
            }
            Err(error) => last = Some(error),
        }
    }
    Err(last.map_or(VideoError::Duration, |error| converter_error(error, reason)))
}

const CONVERT_SECONDS: u64 = 600;
const AUDIO_BIT_RATE: u64 = 160_000;

/// Even edges no longer than 1920 in the format the decoder reads.
const FILTER: &str = "scale=w='trunc(iw*min(1,1920/max(iw,ih))/2)*2':\
h='trunc(ih*min(1,1920/max(iw,ih))/2)*2',setsar=1,format=yuv420p";

/// H.264 encoders an FFmpeg build may carry, best first.
const ENCODERS: &[&str] = if cfg!(target_os = "macos") {
    &["libx264", "h264_videotoolbox", "libopenh264"]
} else if cfg!(target_os = "windows") {
    &["libx264", "h264_mf", "libopenh264"]
} else {
    &["libx264", "libopenh264"]
};

/// Picture bits per second that keep the result inside the size limit, with a
/// tenth to spare for the container and the encoder's inaccuracy.
fn bit_rate(duration_ms: u64) -> u64 {
    let budget = MAX_VIDEO_BYTES * 8 / 10 * 9 * 1000 / duration_ms.max(1);
    budget
        .saturating_sub(AUDIO_BIT_RATE)
        .clamp(200_000, 10_000_000)
}

fn converter_error(error: op_audio::AudioError, reason: &VideoError) -> VideoError {
    match error {
        op_audio::AudioError::ToolMissing(_) => VideoError::ConverterMissing(match reason {
            VideoError::Unsupported(what) => what.clone(),
            other => other.to_string(),
        }),
        op_audio::AudioError::ProcessFailed { detail, .. } => {
            eprintln!("[video] FFmpeg: {}", detail.trim());
            VideoError::Converter(last_reason(&detail).to_owned())
        }
        other => VideoError::Converter(other.to_string()),
    }
}

/// What FFmpeg ends its report with, without the file and stage it names.
fn last_reason(report: &str) -> &str {
    let line = report.trim().lines().next_back().unwrap_or_default();
    line.rsplit(": ").next().unwrap_or(line).trim()
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
