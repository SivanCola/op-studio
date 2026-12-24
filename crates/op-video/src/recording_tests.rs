use super::*;

const LEVELS: &[u8] = include_bytes!("../fixtures/levels.mp4");

#[test]
fn a_file_with_reordered_pictures_is_described() {
    let recording = Recording::parse(LEVELS.to_vec()).unwrap();
    assert_eq!((recording.width, recording.height), (64, 32));
    assert_eq!(recording.rotation, Rotation::None);
    assert_eq!(recording.duration_ms, 2400);
    assert!(recording.has_audio);
    assert_eq!(recording.picture_count(), 24);
    let times: Vec<f64> = recording.picture_times_ms().collect();
    for (index, time) in times.iter().enumerate() {
        assert!(
            (time - index as f64 * 100.0).abs() < 0.01,
            "{index}: {time}"
        );
    }
    // Stored order differs from shown order, and two pictures allow a restart.
    assert!(!recording.shown.is_sorted());
    assert_eq!(recording.samples.iter().filter(|s| s.restart).count(), 2);
}

#[test]
fn a_turned_recording_reports_its_upright_size() {
    let data = include_bytes!("../fixtures/rotated.mov").to_vec();
    let recording = Recording::parse(data).unwrap();
    assert_eq!((recording.width, recording.height), (32, 64));
    assert_eq!(recording.rotation, Rotation::ThreeQuarter);
    assert!(!recording.has_audio);
}

#[test]
fn other_codecs_are_named() {
    let data = include_bytes!("../fixtures/hevc.mov").to_vec();
    let error = Recording::parse(data).unwrap_err();
    assert_eq!(error, VideoError::Unsupported("HEVC (H.265)".into()));
}

#[test]
fn damaged_files_are_refused_without_a_panic() {
    assert!(Recording::parse(Vec::new()).is_err());
    for length in (0..LEVELS.len()).step_by(97) {
        let _ = Recording::parse(LEVELS[..length].to_vec());
    }
    // Overwrite each part of the header in turn with extreme values.
    let header = LEVELS.windows(4).position(|w| w == b"moov").unwrap();
    for at in header..LEVELS.len() - 4 {
        let mut data = LEVELS.to_vec();
        data[at..at + 4].fill(0xff);
        let _ = Recording::parse(data);
    }
}

#[test]
fn only_embedded_video_is_read() {
    assert!(Recording::from_data_url("https://example.com/a.mp4").is_err());
    assert!(Recording::from_data_url("data:image/png;base64,AAAA").is_err());
    let encoded = base64::engine::general_purpose::STANDARD.encode(LEVELS);
    let url = format!("data:video/mp4;base64,{encoded}");
    assert_eq!(embedded_bytes(&url).unwrap(), LEVELS);
    assert_eq!(Recording::from_data_url(&url).unwrap().picture_count(), 24);
}
