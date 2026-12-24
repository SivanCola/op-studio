//! Embedded video on the desktop: pick or drop a file, check and convert it
//! on a worker, place it, and decode the pictures the canvas shows.

use crate::{DesktopApp, DesktopEvent};
use op_editor_core::video_import::{NativeVideoRequest, VideoAsset, VideoPlace};
use op_editor_core::{CollabEditSource, CollabGateAction, CollabGateReason, Locale};
use op_editor_ui::widgets::motion_timeline_video::VIDEO_EDIT;
use op_editor_ui::widgets::video_frames::{self, FilmStrip};
use op_video::{VideoError, VideoPlayer};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use winit::event_loop::EventLoopProxy;

const ADD_VIDEO: CollabGateAction = CollabGateAction::Document(VIDEO_EDIT);

struct Pending {
    epoch: u64,
    request: NativeVideoRequest,
    path: PathBuf,
}

struct Job {
    pending: Pending,
    result: Receiver<Result<VideoAsset, VideoError>>,
}

#[derive(Default)]
pub(crate) struct VideoHost {
    job: Option<Job>,
    /// Files dropped together wait for their turn.
    waiting: VecDeque<Pending>,
    player: Option<Rc<RefCell<VideoPlayer>>>,
}

impl VideoHost {
    /// Decode for this thread's canvas, waking the window for each picture.
    fn start_player(&mut self, proxy: EventLoopProxy<DesktopEvent>) {
        let player = Rc::new(RefCell::new(VideoPlayer::new(move || {
            let _ = proxy.send_event(DesktopEvent::VideoReady);
        })));
        let source = player.clone();
        video_frames::set_canvas_pictures(Box::new(move |request| {
            source
                .borrow_mut()
                .picture(request.place, request.source, request.position_ms)
        }));
        let films = player.clone();
        video_frames::set_film_strips(Box::new(move |source| {
            let film = films.borrow_mut().film(source)?;
            Some(FilmStrip {
                frame: film.frame,
                count: film.count,
                ready: film.ready,
            })
        }));
        self.player = Some(player);
    }

    fn take_failures(&self) -> Vec<VideoError> {
        self.player
            .as_ref()
            .map(|player| player.borrow_mut().take_failures())
            .unwrap_or_default()
    }
}

/// What went wrong, in the user's language.
fn explain(locale: Locale, error: &VideoError) -> String {
    let key = match error {
        VideoError::FileSize { bytes } if *bytes > op_video::MAX_VIDEO_BYTES => "video.errorSize",
        VideoError::Duration => "video.errorDuration",
        VideoError::ConverterMissing(_) => "video.errorConverter",
        _ => "video.errorUnreadable",
    };
    op_i18n::translate(locale, key).replace("{{detail}}", &error.to_string())
}

fn show_error(app: &DesktopApp, name: &str, error: &VideoError) {
    let locale = app.host.editor_state().editor_ui.locale;
    let mut text = explain(locale, error);
    if !name.is_empty() {
        text = format!("{name}\n\n{text}");
    }
    let title = op_i18n::translate(locale, "video.title");
    crate::message_dialog::alert(title, &text, rfd::MessageLevel::Error);
}

fn allowed(app: &mut DesktopApp) -> bool {
    app.host
        .gate_collaboration_action(ADD_VIDEO, CollabEditSource::Import)
}

/// A shared edit still being confirmed, or a gesture in progress, ends with
/// another redraw, which tries again.
fn must_wait(app: &DesktopApp) -> bool {
    let collab = &app.host.editor_state().editor_ui.collab;
    app.collab_runtime.local_edit_in_flight()
        || collab.gate(ADD_VIDEO, CollabEditSource::Import) == Err(CollabGateReason::PendingEdit)
}

impl DesktopApp {
    /// Import a dropped video at `point`, a logical window position.
    pub(crate) fn drop_video(&mut self, path: PathBuf, point: Option<(f32, f32)>) {
        let (width, height) = (self.viewport_width, self.viewport_height);
        let place = point
            .and_then(|(x, y)| self.host.canvas_doc_point(x, y, width, height))
            .map_or(VideoPlace::View, |(x, y)| VideoPlace::Point(x, y));
        let request = self.host.editor_state().video_request(place);
        self.queue_video(request, path);
    }

    fn queue_video(&mut self, request: NativeVideoRequest, path: PathBuf) {
        if allowed(self) {
            self.video.waiting.push_back(Pending {
                epoch: self.host.document_epoch(),
                request,
                path,
            });
        }
        self.request_redraw(true);
    }

    fn pick_video(&mut self) -> Option<PathBuf> {
        let locale = self.host.editor_state().editor_ui.locale;
        rfd::FileDialog::new()
            .set_title(op_i18n::translate(locale, "video.import"))
            .add_filter(
                op_i18n::translate(locale, "video.title"),
                op_video::VIDEO_EXTENSIONS,
            )
            .pick_file()
    }

    /// Advance imports and report failures. Returns whether anything changed.
    pub(crate) fn drain_video(&mut self) -> bool {
        if self.video.player.is_none() {
            if let Some(proxy) = self.mcp_wake_proxy.clone() {
                self.video.start_player(proxy);
            }
        }
        for error in self.video.take_failures() {
            show_error(self, "", &error);
        }
        let mut changed = false;
        if self.video.job.is_some() && !must_wait(self) {
            changed |= self.finish_video_job();
        }
        let timeline = &mut self.host.editor_state_mut().editor_ui.motion_timeline;
        if let Some(request) = timeline.video_request.take() {
            changed = true;
            if allowed(self) {
                if let Some(path) = self.pick_video() {
                    self.queue_video(request, path);
                }
            }
        }
        if self.video.job.is_none() {
            if let Some(pending) = self.video.waiting.pop_front() {
                changed = true;
                self.start_video_job(pending);
            }
        }
        let busy = self.video.job.is_some();
        self.host
            .editor_state_mut()
            .editor_ui
            .motion_timeline
            .video_busy = busy;
        if changed {
            self.host.mark_editor_state_dirty();
        }
        changed
    }

    fn start_video_job(&mut self, pending: Pending) {
        let (sender, result) = mpsc::channel();
        let path = pending.path.clone();
        let proxy = self.mcp_wake_proxy.clone();
        let spawned = std::thread::Builder::new()
            .name("op-video-import".into())
            .spawn(move || {
                let _ = sender.send(op_video::import_video(&path));
                if let Some(proxy) = proxy {
                    let _ = proxy.send_event(DesktopEvent::VideoReady);
                }
            });
        match spawned {
            Ok(_) => self.video.job = Some(Job { pending, result }),
            Err(error) => show_error(self, file_name(&pending.path), &error.into()),
        }
    }

    fn finish_video_job(&mut self) -> bool {
        let Some(job) = self.video.job.take() else {
            return false;
        };
        let result = match job.result.try_recv() {
            Err(TryRecvError::Empty) => {
                self.video.job = Some(job);
                return false;
            }
            Err(TryRecvError::Disconnected) => Err(VideoError::Io("import stopped".into())),
            Ok(result) => result,
        };
        let Pending {
            epoch,
            request,
            path,
        } = job.pending;
        let same_document = epoch == self.host.document_epoch()
            && request.document_generation == self.host.editor_state().document_generation();
        if !same_document {
            return true;
        }
        match result {
            Ok(asset) if allowed(self) => {
                let placed = self.with_shared_edit(|app| {
                    app.host
                        .editor_state_mut()
                        .insert_video(asset, &request)
                        .is_some()
                });
                if !placed {
                    eprintln!("[video] the document refused {}", path.display());
                }
            }
            Ok(_) => {}
            Err(error) => show_error(self, file_name(&path), &error),
        }
        true
    }
}

fn file_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_is_explained_in_the_editor_language() {
        let locale = Locale::EnUs;
        let large = VideoError::FileSize { bytes: 1 << 30 };
        assert!(explain(locale, &large).contains("32 MB"));
        assert!(explain(locale, &VideoError::Duration).contains("10 minutes"));
        let missing = VideoError::ConverterMissing("HEVC".into());
        assert!(explain(locale, &missing).contains("FFmpeg"));
        let empty = explain(locale, &VideoError::FileSize { bytes: 0 });
        assert!(
            empty.contains("0 bytes") && !empty.contains("{{"),
            "{empty}"
        );
        assert!(explain(locale, &VideoError::Malformed("moov")).contains("moov"));
    }
}
