//! The exact picture of every timeline video at each exported frame.

use crate::ExportError;
use jian_core::motion::ClipTrigger;
use op_editor_ui::layout_scene::SceneNode;

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod decoded {
    use super::*;
    use op_editor_ui::widgets::video_frames::{fill_video_frames, PictureRequest};
    use op_video::{source_identity, PictureReader, Recording, VideoError};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;

    /// One reader per place, so two videos never seek each other's decoder.
    #[derive(Default)]
    pub(crate) struct VideoPictures {
        readers: RefCell<HashMap<u64, PictureReader>>,
    }

    impl VideoPictures {
        pub(crate) fn fill(
            &self,
            root: &mut SceneNode,
            trigger: &ClipTrigger,
            time_ms: u64,
        ) -> Result<(), ExportError> {
            let mut readers = self.readers.borrow_mut();
            let mut picture = |request: PictureRequest<'_>| {
                let reader = match readers.entry(request.place) {
                    std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let recording = Arc::new(Recording::from_data_url(request.source)?);
                        let identity = source_identity(request.source);
                        entry.insert(PictureReader::new(recording, identity, u32::MAX))
                    }
                };
                reader.picture_at(request.position_ms).map(Some)
            };
            fill_video_frames(root, trigger, time_ms as f64, &mut picture).map_err(
                |error: VideoError| ExportError::MotionEncoding {
                    format: "video",
                    reason: error.to_string(),
                },
            )
        }
    }
}

/// Phones have no decoder yet; exporting a poster as if it were the video
/// would look like a success.
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
mod decoded {
    use super::*;

    #[derive(Default)]
    pub(crate) struct VideoPictures;

    impl VideoPictures {
        pub(crate) fn fill(
            &self,
            root: &mut SceneNode,
            trigger: &ClipTrigger,
            _time_ms: u64,
        ) -> Result<(), ExportError> {
            if op_editor_ui::widgets::video_frames::plays_video(root, trigger) {
                return Err(ExportError::UnsupportedFormat {
                    format: "video on this platform",
                });
            }
            Ok(())
        }
    }
}

pub(crate) use decoded::VideoPictures;
