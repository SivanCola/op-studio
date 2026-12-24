//! Decodes the pictures a canvas is showing without holding up its paint.

use crate::{film, Film, PictureReader, Recording, VideoError};
use jian_widgets::VideoFrame;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// Longest edge of a picture decoded for the canvas.
const CANVAS_EDGE: u32 = 1920;

/// How long a video that left the screen keeps its decoder.
const IDLE: Duration = Duration::from_secs(10);

/// Films kept at most; the least recently shown one goes first.
const MAX_FILMS: usize = 16;

type Wake = Arc<dyn Fn() + Send + Sync>;
type OpenRecordings = Arc<Mutex<HashMap<u64, Weak<Recording>>>>;

/// One decoding thread per place a video plays in. Asking for a picture never
/// waits: it returns the newest one ready and calls `wake` when a newer one is.
pub struct VideoPlayer {
    places: HashMap<u64, Place>,
    /// The most recently shown last.
    films: Vec<FilmJob>,
    open: OpenRecordings,
    failures: Arc<Mutex<Vec<VideoError>>>,
    wake: Wake,
}

/// A film being decoded. Its thread ends once nothing else holds `film`.
struct FilmJob {
    source: Arc<str>,
    film: Arc<Mutex<Option<Film>>>,
}

struct Place {
    source: Arc<str>,
    shared: Arc<Shared>,
    used: Instant,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    wanted: Option<f64>,
    picture: Option<VideoFrame>,
    closed: bool,
}

/// Identifies a recording by its embedded data.
pub fn source_identity(source: &str) -> u64 {
    jian_ops_schema::node::image_src::paint_image_id(source)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl VideoPlayer {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            places: HashMap::new(),
            films: Vec::new(),
            open: OpenRecordings::default(),
            failures: Arc::default(),
            wake: Arc::new(wake),
        }
    }

    /// The newest picture ready for `place`, after asking for the one at
    /// `position_ms`. `None` until the first one is decoded.
    pub fn picture(
        &mut self,
        place: u64,
        source: &Arc<str>,
        position_ms: f64,
    ) -> Option<VideoFrame> {
        let now = Instant::now();
        self.places
            .retain(|id, entry| *id == place || now.duration_since(entry.used) < IDLE);
        let same_source =
            (self.places.get_mut(&place)).is_some_and(|entry| is_same(&mut entry.source, source));
        if !same_source {
            let opened = self.open_place(source, now)?;
            self.places.insert(place, opened);
        }
        let entry = self.places.get_mut(&place)?;
        entry.used = now;
        let mut state = lock(&entry.shared.state);
        state.wanted = Some(position_ms);
        entry.shared.changed.notify_one();
        state.picture.clone()
    }

    /// The film of a recording as far as it is decoded, starting it on the
    /// first call. One that cannot be decoded stays as it is: the canvas
    /// reports the same failure.
    pub fn film(&mut self, source: &Arc<str>) -> Option<Film> {
        let known = (self.films.iter_mut()).position(|job| is_same(&mut job.source, source));
        let job = match known {
            Some(index) => self.films.remove(index),
            None => self.shoot(source),
        };
        let film = lock(&job.film).clone();
        self.films.push(job);
        if self.films.len() > MAX_FILMS {
            self.films.remove(0);
        }
        film
    }

    fn shoot(&self, source: &Arc<str>) -> FilmJob {
        let job = FilmJob {
            source: source.clone(),
            film: Arc::default(),
        };
        let shown = Arc::downgrade(&job.film);
        let (source, open, wake) = (source.clone(), self.open.clone(), self.wake.clone());
        let spawned = std::thread::Builder::new()
            .name("op-video-film".into())
            .spawn(move || {
                let identity = source_identity(&source);
                let shot = open_recording(&open, &source, identity).and_then(|recording| {
                    film::shoot(recording, identity, |film| {
                        let Some(shown) = shown.upgrade() else {
                            return false;
                        };
                        *lock(&shown) = Some(film);
                        wake();
                        true
                    })
                });
                if let Err(error) = shot {
                    eprintln!("[video] no film: {error}");
                }
            });
        if let Err(error) = spawned {
            eprintln!("[video] no film: {error}");
        }
        job
    }

    /// Failures since the last call, for the host to report.
    pub fn take_failures(&mut self) -> Vec<VideoError> {
        std::mem::take(&mut *lock(&self.failures))
    }

    fn open_place(&self, source: &Arc<str>, now: Instant) -> Option<Place> {
        let shared = Arc::new(Shared::default());
        let worker = Worker {
            shared: shared.clone(),
            source: source.clone(),
            open: self.open.clone(),
            wake: self.wake.clone(),
        };
        let failures = self.failures.clone();
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("op-video".into())
            .spawn(move || {
                if let Err(error) = worker.run() {
                    lock(&failures).push(error);
                    wake();
                }
            });
        if let Err(error) = spawned {
            lock(&self.failures).push(error.into());
            return None;
        }
        Some(Place {
            source: source.clone(),
            shared,
            used: now,
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        lock(&self.shared.state).closed = true;
        self.shared.changed.notify_one();
    }
}

struct Worker {
    shared: Arc<Shared>,
    source: Arc<str>,
    open: OpenRecordings,
    wake: Wake,
}

impl Worker {
    /// Decode the latest position asked for until the place closes. The first
    /// failure ends it: the canvas then keeps the last picture or the poster.
    fn run(self) -> Result<(), VideoError> {
        let identity = source_identity(&self.source);
        let mut reader = PictureReader::new(
            open_recording(&self.open, &self.source, identity)?,
            identity,
            CANVAS_EDGE,
        );
        reader.keep_rough_pictures();
        let mut playhead = Playhead::default();
        loop {
            match self.next_position(playhead.is_idle()) {
                Request::Closed => return Ok(()),
                Request::Position(position_ms) => playhead.move_to(position_ms),
                Request::None => {}
            }
            if let Some(picture) = playhead.step(&mut reader)? {
                lock(&self.shared.state).picture = Some(picture);
                (self.wake)();
            }
        }
    }

    /// The position asked for since the last call; waits for one if `idle`.
    fn next_position(&self, idle: bool) -> Request {
        let mut state = lock(&self.shared.state);
        loop {
            if state.closed {
                return Request::Closed;
            }
            if let Some(position_ms) = state.wanted.take() {
                return Request::Position(position_ms);
            }
            if !idle {
                return Request::None;
            }
            state = self
                .shared
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

enum Request {
    Closed,
    Position(f64),
    None,
}

/// What a place does between two positions: decode in small steps, so that a
/// new position is followed at once, and show something on the way.
#[derive(Default)]
struct Playhead {
    wanted: Option<f64>,
    /// Whether nothing was done for `wanted` yet.
    fresh: bool,
    /// The picture on screen.
    shown: Option<u64>,
    /// Where that picture was asked for.
    reached_ms: f64,
    /// The position to decode beyond while playing forwards.
    ahead_of: Option<f64>,
    /// When to show how far decoding a distant picture has come.
    progress: Option<Instant>,
}

/// A jump over more pictures than this shows stand-ins on the way.
const LONG_JUMP: usize = 8;

/// The longest move that still counts as playing.
const PLAYING_MS: f64 = 250.0;

/// How often the picture changes on the way to one that takes long.
const PROGRESS: Duration = Duration::from_millis(80);

impl Playhead {
    fn is_idle(&self) -> bool {
        self.wanted.is_none() && self.ahead_of.is_none()
    }

    fn move_to(&mut self, position_ms: f64) {
        self.fresh |= self.wanted != Some(position_ms);
        self.wanted = Some(position_ms);
        self.ahead_of = None;
    }

    /// Do one piece of work. Returns a picture to put on screen.
    fn step(&mut self, reader: &mut PictureReader) -> Result<Option<VideoFrame>, VideoError> {
        let Some(position_ms) = self.wanted else {
            if let Some(position_ms) = self.ahead_of {
                if !reader.look_ahead(position_ms)? {
                    self.ahead_of = None;
                }
            }
            return Ok(None);
        };
        let id = reader.picture_id(position_ms);
        if self.shown == Some(id) {
            self.arrive(position_ms);
            return Ok(None);
        }
        if let Some(picture) = reader.kept_picture(position_ms) {
            self.arrive(position_ms);
            return Ok(self.show(Some(picture)));
        }
        if std::mem::take(&mut self.fresh) {
            let (pictures, starts_over) = reader.distance(position_ms);
            if starts_over || pictures > LONG_JUMP {
                let stand_in = reader.rough_picture(position_ms);
                self.progress = stand_in.is_none().then(Instant::now);
                if stand_in.is_some() {
                    return Ok(self.show(stand_in));
                }
            }
        }
        reader.approach(position_ms)?;
        let now = Instant::now();
        if self.progress.is_some_and(|due| due <= now) {
            self.progress = Some(now + PROGRESS);
            return Ok(self.show(reader.latest_picture()));
        }
        Ok(None)
    }

    /// `picture` unless it is on screen already.
    fn show(&mut self, picture: Option<VideoFrame>) -> Option<VideoFrame> {
        let picture = picture.filter(|picture| self.shown != Some(picture.id))?;
        self.shown = Some(picture.id);
        Some(picture)
    }

    fn arrive(&mut self, position_ms: f64) {
        self.wanted = None;
        self.fresh = false;
        self.progress = None;
        let moved_ms = position_ms - self.reached_ms;
        self.ahead_of = (0.0..=PLAYING_MS)
            .contains(&moved_ms)
            .then_some(position_ms);
        self.reached_ms = position_ms;
    }
}

/// Whether both hold the same recording; if so `known` becomes `source`, which
/// makes the next comparison immediate.
fn is_same(known: &mut Arc<str>, source: &Arc<str>) -> bool {
    if Arc::ptr_eq(known, source) {
        return true;
    }
    let same = *known == *source;
    if same {
        *known = source.clone();
    }
    same
}

/// Everything that decodes one recording shares its data.
fn open_recording(
    open: &OpenRecordings,
    source: &str,
    identity: u64,
) -> Result<Arc<Recording>, VideoError> {
    let mut open = lock(open);
    if let Some(recording) = open.get(&identity).and_then(Weak::upgrade) {
        return Ok(recording);
    }
    let recording = Arc::new(Recording::from_data_url(source)?);
    open.retain(|_, recording| recording.strong_count() > 0);
    open.insert(identity, Arc::downgrade(&recording));
    Ok(recording)
}

#[cfg(test)]
#[path = "player_tests.rs"]
mod tests;
