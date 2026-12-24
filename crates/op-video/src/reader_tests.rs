use super::*;

/// Picture `n` of the fixture is a flat grey that brightens with `n`.
fn reader() -> PictureReader {
    let data = include_bytes!("../fixtures/levels.mp4").to_vec();
    PictureReader::new(Arc::new(Recording::parse(data).unwrap()), 7, 4096)
}

fn number(picture: &VideoFrame) -> i32 {
    let grey = f64::from(picture.rgba[0]);
    ((grey * 219.0 / 255.0 + 16.0 - 20.0) / 8.0).round() as i32
}

#[test]
fn every_position_shows_its_own_picture_in_any_order() {
    let mut reader = reader();
    let forwards = 0..24;
    let backwards = (0..24).rev();
    let jumps = [3, 20, 4, 13, 12, 11, 23, 0, 17];
    for wanted in forwards.chain(backwards).chain(jumps) {
        let picture = reader.picture_at(f64::from(wanted) * 100.0 + 40.0).unwrap();
        assert_eq!(number(&picture), wanted);
        assert_eq!((picture.width, picture.height), (64, 32));
    }
}

#[test]
fn positions_outside_the_recording_hold_its_ends() {
    let mut reader = reader();
    assert_eq!(number(&reader.picture_at(-50.0).unwrap()), 0);
    assert_eq!(number(&reader.picture_at(99_000.0).unwrap()), 23);
}

#[test]
fn a_picture_keeps_its_identity_until_the_next_one() {
    let reader = reader();
    assert_eq!(reader.picture_id(100.0), reader.picture_id(199.0));
    assert_ne!(reader.picture_id(100.0), reader.picture_id(200.0));
}

#[test]
fn a_turned_recording_is_decoded_upright() {
    let data = include_bytes!("../fixtures/rotated.mov").to_vec();
    let recording = Arc::new(Recording::parse(data).unwrap());
    let picture = PictureReader::new(recording, 0, 4096)
        .picture_at(0.0)
        .unwrap();
    assert_eq!((picture.width, picture.height), (32, 64));
}
