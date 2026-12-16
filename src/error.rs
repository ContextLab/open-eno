//! Errors of the live connection to a headset.

use std::fmt;

/// Why connecting to, or streaming from, a headset failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No paired enophone was found.
    NoHeadset,
    /// More than one paired enophone was found; their names or addresses.
    SeveralHeadsets(Vec<String>),
    /// The headset answered as in pairing mode ("device not ready").
    NotReady(String),
    /// The port or recording folder could not be opened, or the transport
    /// refused an operation.
    OpenError(String),
    /// Opened, but no sample arrived within 5 seconds of the start byte.
    NoData,
    /// The link failed or went silent after the stream had started.
    Disconnected(String),
    /// The object was already closed (for example a recording closed when
    /// its headset was closed).
    Closed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoHeadset => write!(f, "no paired enophone was found"),
            Error::SeveralHeadsets(found) => write!(
                f,
                "several enophones were found ({}); pass address to choose one",
                found.join(", ")
            ),
            Error::NotReady(message) => write!(f, "the headset is not ready: {message}"),
            Error::OpenError(message) => write!(f, "could not open: {message}"),
            Error::NoData => write!(
                f,
                "the headset was opened but sent no data within 5 seconds"
            ),
            Error::Disconnected(reason) => write!(f, "the headset disconnected: {reason}"),
            Error::Closed(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {}
