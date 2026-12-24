/// Why a recording cannot be embedded or shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoError {
    /// Empty, or larger than [`crate::MAX_VIDEO_BYTES`].
    FileSize {
        bytes: u64,
    },
    /// Longer than [`crate::MAX_VIDEO_DURATION_MS`], or without a length.
    Duration,
    /// The file is not a readable MP4 or MOV recording.
    Malformed(&'static str),
    /// Readable, but stored in a way the built-in decoder does not cover.
    Unsupported(String),
    /// Conversion is needed and FFmpeg is not installed.
    ConverterMissing(String),
    Converter(String),
    Decode(String),
    Io(String),
}

impl std::fmt::Display for VideoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FileSize { bytes } => write!(
                f,
                "video file is {bytes} bytes; use a nonempty file up to {} MiB",
                crate::MAX_VIDEO_BYTES / (1024 * 1024)
            ),
            Self::Duration => f.write_str("video must be between zero and ten minutes long"),
            Self::Malformed(what) => write!(f, "the video file is damaged: {what}"),
            Self::Unsupported(what) => write!(f, "unsupported video: {what}"),
            Self::ConverterMissing(what) => {
                write!(f, "{what} must be converted, which needs FFmpeg")
            }
            Self::Converter(detail) => write!(f, "converting the video failed: {detail}"),
            Self::Decode(detail) => write!(f, "decoding the video failed: {detail}"),
            Self::Io(detail) => write!(f, "video I/O failed: {detail}"),
        }
    }
}

impl std::error::Error for VideoError {}

impl From<std::io::Error> for VideoError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}
