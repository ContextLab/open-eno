//! The byte link to a headset.
//!
//! A [`Transport`] reads the headset's byte stream and can write one thing to
//! it: the start byte, [`START_BYTE`], once. There is no other write method,
//! so no code path can send the headset anything else.

use crate::error::Error;
use std::time::Duration;

pub mod rules;

#[cfg(feature = "serial")]
mod serial;
#[cfg(feature = "serial")]
pub use serial::SerialTransport;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{find_headsets, MacTransport, WORKER_THREAD_NAME};

/// The byte that starts the stream, the only byte ever written to a headset.
pub const START_BYTE: u8 = 0xAA;

/// A link to a headset.
pub trait Transport: Send {
    /// Read the bytes that are available into `buf`, waiting up to `timeout`
    /// for the first. Returns `Ok(0)` if none arrived in that time. A link
    /// that has failed or been closed is [`Error::Disconnected`].
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, Error>;

    /// Write exactly one byte, [`START_BYTE`]. A transport writes it at most
    /// once and refuses a second call.
    fn write_start_byte(&mut self) -> Result<(), Error>;

    /// Close the link. Writes nothing. Closing again does nothing.
    fn close(&mut self) -> Result<(), Error>;

    /// What this link is connected to, for messages (e.g. the port path).
    fn describe(&self) -> String;
}
