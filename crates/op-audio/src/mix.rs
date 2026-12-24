use crate::{decoded_source, process, AudioError};
use jian_core::motion::ClipTrigger;
use jian_ops_schema::node::PenNode;
use op_editor_core::audio_tracks::{collect_audio_tracks, validate_audio_tracks};
use op_editor_core::video_tracks::{audible_segments, collect_videos, media_duration_ms};
use std::hash::{Hash, Hasher};
use std::process::Command;

/// Something the clip plays: a recording, or a part of a video.
#[derive(Debug, Clone, Copy)]
pub struct Sound<'a> {
    source: &'a str,
    start_ms: u64,
    trim_start_ms: u64,
    /// How much of the source plays; all of it when `None`.
    length_ms: Option<u64>,
    volume: f32,
}

impl Hash for Sound<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // A document shares one allocation for a source until it is replaced,
        // so its address stands for tens of megabytes of content.
        (self.source.as_ptr() as usize, self.source.len()).hash(state);
        (self.start_ms, self.trim_start_ms, self.length_ms).hash(state);
        self.volume.to_bits().hash(state);
    }
}

/// Everything under `root` that `trigger` starts and that can be heard.
pub fn sounds<'a>(root: &'a PenNode, trigger: &ClipTrigger) -> Vec<Sound<'a>> {
    let tracks = collect_audio_tracks(root, trigger)
        .into_iter()
        .filter(|(_, track)| !track.muted)
        .map(|(_, track)| Sound {
            source: &track.source,
            start_ms: track.start_ms,
            trim_start_ms: track.trim_start_ms,
            length_ms: None,
            volume: track.volume,
        });
    let videos = collect_videos(root, trigger)
        .into_iter()
        .flat_map(|(_, video)| {
            audible_segments(video).map(|segment| Sound {
                source: &video.src,
                start_ms: segment.start_ms,
                trim_start_ms: segment.trim_start_ms,
                length_ms: Some(segment.duration_ms),
                volume: segment.volume,
            })
        });
    tracks.chain(videos).collect()
}

/// Mux soundtracks after native frame encoding. Never silently emit a silent file.
pub fn mix_mp4(
    video: Vec<u8>,
    root: &PenNode,
    trigger: &ClipTrigger,
    duration_ms: u64,
) -> Result<Vec<u8>, AudioError> {
    validate(root, trigger)?;
    let sounds: Vec<_> = sounds(root, trigger)
        .into_iter()
        .filter(|sound| sound.start_ms < duration_ms)
        .collect();
    if sounds.is_empty() {
        return Ok(video);
    }
    let directory = tempfile::tempdir()?;
    let input = directory.path().join("picture.mp4");
    let output = directory.path().join("soundtrack.mp4");
    std::fs::write(&input, video)?;
    let mut command = Command::new(process::executable("ffmpeg"));
    command
        .args([
            "-v",
            "error",
            "-nostdin",
            "-y",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(input);
    let filter = add_audio_inputs(&mut command, directory.path(), &sounds, 1)?;
    command
        .arg("-filter_complex")
        .arg(filter)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "[audio]",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-shortest",
        ])
        .args(["-movflags", "+faststart"])
        .arg(&output);
    process::run(
        command,
        &directory.path().join("mix.log"),
        directory.path(),
        120,
    )?;
    Ok(std::fs::read(output)?)
}

pub fn render_pcm(
    root: &PenNode,
    trigger: &ClipTrigger,
    duration_ms: u64,
) -> Result<Vec<u8>, AudioError> {
    let duration_ms = duration_ms.min(media_duration_ms(root, trigger));
    validate(root, trigger)?;
    let sounds = sounds(root, trigger);
    if sounds.is_empty() {
        return Ok(Vec::new());
    }
    let directory = tempfile::tempdir()?;
    let output = directory.path().join("preview.pcm");
    let mut command = Command::new(process::executable("ffmpeg"));
    command.args(["-v", "error", "-nostdin", "-y"]);
    let filter = add_audio_inputs(&mut command, directory.path(), &sounds, 0)?;
    command
        .arg("-filter_complex")
        .arg(filter)
        .args(["-map", "[audio]", "-t"])
        .arg(format!("{:.3}", duration_ms as f64 / 1000.0))
        .args(["-ar", "44100", "-ac", "2", "-f", "s16le"])
        .arg(&output);
    process::run(
        command,
        &directory.path().join("preview.log"),
        directory.path(),
        120,
    )?;
    Ok(std::fs::read(output)?)
}

fn validate(root: &PenNode, trigger: &ClipTrigger) -> Result<(), AudioError> {
    let tracks: Vec<_> = collect_audio_tracks(root, trigger)
        .into_iter()
        .filter(|(_, track)| !track.muted)
        .map(|(_, track)| track.clone())
        .collect();
    Ok(validate_audio_tracks(&tracks)?)
}

/// Add one input per distinct source, numbered from `first`, and return the
/// filter that places every sound and ends in `[audio]`.
fn add_audio_inputs(
    command: &mut Command,
    directory: &std::path::Path,
    sounds: &[Sound<'_>],
    first: usize,
) -> Result<String, AudioError> {
    let mut inputs: Vec<&str> = Vec::new();
    let mut filter = Vec::new();
    let mut labels = String::new();
    for (index, sound) in sounds.iter().enumerate() {
        let known = inputs
            .iter()
            .position(|source| std::ptr::eq(*source, sound.source));
        let input = match known {
            Some(input) => input,
            None => {
                let (bytes, format) = decoded_source(sound.source)?;
                let path = directory.join(format!("audio-{}.bin", inputs.len()));
                std::fs::write(&path, bytes)?;
                command
                    .args(["-protocol_whitelist", "file,pipe", "-f", format, "-i"])
                    .arg(path);
                inputs.push(sound.source);
                inputs.len() - 1
            }
        };
        let seconds = |ms: u64| format!("{:.3}", ms as f64 / 1000.0);
        let start = seconds(sound.trim_start_ms);
        // Sound may begin after the picture; silence keeps the two together.
        let (aligned, end) = match sound.length_ms {
            Some(length) => (
                "aresample=async=1:first_pts=0,",
                format!(":end={}", seconds(sound.trim_start_ms + length)),
            ),
            None => ("", String::new()),
        };
        filter.push(format!(
            "[{}:a:0]{aligned}atrim=start={start}{end},asetpts=PTS-STARTPTS,volume={},adelay={}:all=1[s{index}]",
            input + first,
            sound.volume,
            sound.start_ms
        ));
        labels.push_str(&format!("[s{index}]"));
    }
    filter.push(format!(
        "{labels}amix=inputs={}:duration=longest:normalize=0,alimiter=limit=0.95:level=false,apad[audio]",
        sounds.len()
    ));
    Ok(filter.join(";"))
}
