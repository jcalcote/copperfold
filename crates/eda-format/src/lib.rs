pub mod cfb;
pub mod history;
pub mod manifest;
pub mod migration;
pub mod model_codec;
pub mod native;
pub mod project_io;
pub mod spice;

#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid native data: {0}")]
    Invalid(String),
    #[error("missing stream: {0}")]
    MissingStream(String),
    #[error("stream integrity failure: {0}")]
    Integrity(String),
    #[error("unsupported file version")]
    UnsupportedVersion,
    #[error("truncated record")]
    Truncated,
    #[error("record too large")]
    TooLarge,
    #[error("interrupted Save All: {0}")]
    InterruptedSave(String),
}

pub mod recovery;
#[cfg(test)]
mod save_crash_tests;
