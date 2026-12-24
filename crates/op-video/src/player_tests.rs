use super::*;
use base64::Engine as _;
use std::sync::mpsc;

fn source(data: &[u8]) -> Arc<str> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    format!("data:video/mp4;base64,{encoded}").into()
}

fn player() -> (VideoPlayer, mpsc::Receiver<()>) {
    let (wake, woken) = mpsc::channel();
    let wake = Mutex::new(wake);
    let player = VideoPlayer::new(move || {
        let _ = lock(&wake).send(());
    });
    (player, woken)
}

const PATIENCE: Duration = Duration::from_secs(20);

#[test]
fn a_picture_arrives_after_the_wake_and_follows_the_position() {
    let source = source(include_bytes!("../fixtures/levels.mp4"));
    let (mut player, woken) = player();
    assert_eq!(player.picture(1, &source, 0.0), None);
    woken.recv_timeout(PATIENCE).unwrap();
    let first = player.picture(1, &source, 1500.0).unwrap();
    let recording = Recording::from_data_url(&source).unwrap();
    let reader = PictureReader::new(Arc::new(recording), source_identity(&source), 4096);
    // Pictures on the way may come before the exact one.
    let later = loop {
        woken.recv_timeout(PATIENCE).unwrap();
        let picture = player.picture(1, &source, 1500.0).unwrap();
        if picture.id == reader.picture_id(1500.0) {
            break picture;
        }
    };
    assert!(later.rgba[0] > first.rgba[0]);
    // The same picture again wakes nobody.
    while woken.try_recv().is_ok() {}
    player.picture(1, &source, 1500.0);
    assert!(woken.recv_timeout(Duration::from_millis(100)).is_err());
    assert!(player.take_failures().is_empty());
}

#[test]
fn a_recording_that_cannot_be_decoded_is_reported_once() {
    let source = source(include_bytes!("../fixtures/hevc.mov"));
    let (mut player, woken) = player();
    assert_eq!(player.picture(1, &source, 0.0), None);
    woken.recv_timeout(PATIENCE).unwrap();
    assert_eq!(player.picture(1, &source, 10.0), None);
    assert_eq!(player.take_failures().len(), 1);
    assert!(player.take_failures().is_empty());
}

#[test]
fn a_film_grows_while_its_owner_keeps_asking() {
    let source = source(include_bytes!("../fixtures/levels.mp4"));
    let (mut player, woken) = player();
    assert!(player.film(&source).is_none());
    let mut ready = 0;
    loop {
        woken.recv_timeout(PATIENCE).unwrap();
        // An equal copy of the source is the same recording.
        let film = player.film(&Arc::from(&*source)).unwrap();
        assert!(film.ready >= ready);
        ready = film.ready;
        if ready == film.count {
            break;
        }
    }
    assert_eq!(player.films.len(), 1);
}

/// Pictures `playhead` shows until it has nothing left to do.
fn settle(playhead: &mut Playhead, reader: &mut PictureReader) -> Vec<VideoFrame> {
    let mut pictures = Vec::new();
    while !playhead.is_idle() {
        pictures.extend(playhead.step(reader).unwrap());
    }
    pictures
}

fn levels_reader() -> PictureReader {
    let data = include_bytes!("../fixtures/levels.mp4").to_vec();
    let mut reader = PictureReader::new(Arc::new(Recording::parse(data).unwrap()), 7, 4096);
    reader.keep_rough_pictures();
    reader
}

#[test]
fn a_distant_picture_is_announced_by_stand_ins_and_ends_exact() {
    let (mut playhead, mut reader) = (Playhead::default(), levels_reader());
    playhead.move_to(2350.0);
    let pictures = settle(&mut playhead, &mut reader);
    let exact = reader.picture_id(2350.0);
    assert!(pictures.len() > 1);
    assert_eq!(pictures.last().unwrap().id, exact);
    assert!(pictures[..pictures.len() - 1].iter().all(|p| p.id != exact));

    // Back where nothing is kept any more, but was decoded on the way.
    playhead.move_to(50.0);
    let pictures = settle(&mut playhead, &mut reader);
    assert_eq!(pictures.last().unwrap().id, reader.picture_id(50.0));
}

#[test]
fn asking_again_while_decoding_shows_nothing_twice() {
    let (mut playhead, mut reader) = (Playhead::default(), levels_reader());
    playhead.move_to(2350.0);
    settle(&mut playhead, &mut reader);
    playhead.move_to(850.0);
    let mut ids = Vec::new();
    while !playhead.is_idle() {
        if let Some(picture) = playhead.step(&mut reader).unwrap() {
            ids.push(picture.id);
            // The repaint this causes asks for the same position.
            playhead.move_to(850.0);
        }
    }
    let count = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), count);
    assert!(count <= 3, "{count}");
}

#[test]
fn playing_forwards_finds_the_next_pictures_ready() {
    let (mut playhead, mut reader) = (Playhead::default(), levels_reader());
    for position in 0..20 {
        let position_ms = f64::from(position) * 100.0 + 10.0;
        if position > 0 {
            assert!(reader.kept_picture(position_ms).is_some(), "{position}");
        }
        playhead.move_to(position_ms);
        settle(&mut playhead, &mut reader);
    }
}
