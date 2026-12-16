use std::fmt;

/// Errors that can occur while parsing Furnace files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file ended before the requested number of bytes could be read.
    UnexpectedEof {
        offset: usize,
        requested: usize,
        available: usize,
    },
    /// The file contains invalid or inconsistent data.
    InvalidData { offset: usize, message: String },
    /// A zlib compressed stream could not be decoded.
    Decompression(String),
}

impl Error {
    pub(crate) fn invalid(offset: usize, message: impl Into<String>) -> Self {
        Self::InvalidData {
            offset,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof {
                offset,
                requested,
                available,
            } => write!(
                f,
                "unexpected end of file at offset 0x{offset:x}: requested {requested} byte(s), {available} available"
            ),
            Self::InvalidData { offset, message } => {
                write!(f, "invalid data at offset 0x{offset:x}: {message}")
            }
            Self::Decompression(message) => write!(f, "zlib decompression failed: {message}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
