use super::*;

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn converter_installed() -> bool {
    Command::new(op_audio::process::executable("ffmpeg"))
        .arg("-version")
        .output()
        .is_ok()
}

#[test]
fn a_readable_file_is_embedded_unchanged() {
    let video = import_video(&fixture("levels.mp4")).unwrap();
    assert_eq!(video.name, "levels.mp4");
    assert_eq!((video.width, video.height), (64, 32));
    assert_eq!(video.duration_ms, 2400);
    assert!(video.has_audio);
    assert!(video.poster.starts_with("data:image/png;base64,"));
    let original = std::fs::read(fixture("levels.mp4")).unwrap();
    assert_eq!(crate::embedded_bytes(&video.source).unwrap(), original);
}

#[test]
fn other_codecs_are_converted_or_name_the_missing_tool() {
    for name in ["hevc.mov", "interlaced.mp4"] {
        match import_video(&fixture(name)) {
            Ok(video) => {
                assert_eq!((video.width, video.height), (64, 32));
                assert!(Recording::from_data_url(&video.source).is_ok());
            }
            Err(VideoError::ConverterMissing(_)) => assert!(!converter_installed()),
            Err(error) => panic!("{name}: {error}"),
        }
    }
}

#[test]
fn files_outside_the_limits_are_refused() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("large.mp4");
    let file = std::fs::File::create(&path).unwrap();
    assert_eq!(
        import_video(&path).unwrap_err(),
        VideoError::FileSize { bytes: 0 }
    );
    file.set_len(MAX_VIDEO_BYTES + 1).unwrap();
    assert!(matches!(
        import_video(&path).unwrap_err(),
        VideoError::FileSize { .. }
    ));
}

#[test]
fn converted_files_fit_the_size_limit() {
    for duration_ms in [1_000, 60_000, MAX_VIDEO_DURATION_MS] {
        let bits = (bit_rate(duration_ms) + AUDIO_BIT_RATE) * duration_ms / 1000;
        assert!(bits / 8 <= MAX_VIDEO_BYTES, "{duration_ms} ms");
    }
}

#[test]
fn a_failed_conversion_is_told_in_a_few_words() {
    let report = "[mov @ 0x1] moov atom not found\nError opening input file /tmp/a.mp4.\n\
        Error opening input files: Invalid data found when processing input\n";
    assert_eq!(
        last_reason(report),
        "Invalid data found when processing input"
    );
    assert_eq!(last_reason(""), "");
}
