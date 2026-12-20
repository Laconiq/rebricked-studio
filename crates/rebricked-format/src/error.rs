use std::io;

/// Errors of the format crate. Offsets are byte offsets in the file being read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("unexpected end of data at {0:#x}")]
    Eof(usize),
    #[error("at {at:#x}: {what}")]
    Format { at: usize, what: String },
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn format<T>(at: usize, what: impl Into<String>) -> Result<T> {
    Err(Error::Format {
        at,
        what: what.into(),
    })
}
