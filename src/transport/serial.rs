//! The headset through a serial port: on macOS the Bluetooth serial port
//! (`/dev/cu.enophone...`) the system creates for a paired headset.

use super::{Transport, START_BYTE};
use crate::error::Error;
use serialport::{ClearBuffer, DataBits, FlowControl, Parity, SerialPort, StopBits};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// A Bluetooth serial port ignores the rate; 115200 is a standard one that
/// every serial driver accepts.
const BAUD_RATE: u32 = 115_200;
/// Timeout of the port until the first `read` sets its own.
const INITIAL_TIMEOUT: Duration = Duration::from_millis(200);
/// How long [`Transport::write_start_byte`] waits for the byte to leave the
/// computer's output queue.
const START_BYTE_LEAVES: Duration = Duration::from_secs(1);

/// Whether `path` names a pseudo-terminal: macOS `/dev/ttys<N>` or Linux
/// `/dev/pts/<N>`. Only the name is examined.
fn is_pseudo_terminal(path: &Path) -> bool {
    let Some(path) = path.to_str() else {
        return false;
    };
    let number = |rest: &str| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
    path.strip_prefix("/dev/ttys").is_some_and(number)
        || path.strip_prefix("/dev/pts/").is_some_and(number)
}

/// Whether opening `path` may leave the rate unset: only when the path, with
/// symlinks resolved, is positively a pseudo-terminal (used for testing).
fn relaxes_port_settings(path: &str) -> bool {
    fs::canonicalize(path).is_ok_and(|resolved| is_pseudo_terminal(&resolved))
}

/// A headset's serial port, opened 8N1 with no flow control.
///
/// The only write it can make is the start byte, once
/// ([`Transport::write_start_byte`]). The port is opened exclusively and
/// closed by [`Transport::close`] or on drop.
pub struct SerialTransport {
    path: String,
    port: Option<Box<dyn SerialPort>>,
    timeout: Duration,
    start_byte_written: bool,
}

impl SerialTransport {
    /// Open the serial port at `path`. Modem control lines are left as the
    /// operating system sets them on opening.
    pub fn open(path: &str) -> Result<Self, Error> {
        let builder = serialport::new(path, BAUD_RATE)
            .data_bits(DataBits::Eight)
            .parity(Parity::None)
            .stop_bits(StopBits::One)
            .flow_control(FlowControl::None)
            .timeout(INITIAL_TIMEOUT);
        let port = match builder.clone().open() {
            Ok(port) => port,
            // macOS sets the rate with an ioctl that pseudo-terminals reject
            // (ENOTTY) inside open(); baud 0 tells serialport to leave the
            // rate alone. Only a path that resolves to a pty is let off.
            Err(first) if relaxes_port_settings(path) => builder
                .baud_rate(0)
                .open()
                .map_err(|_| Error::OpenError(format!("{path}: {first}")))?,
            Err(e) => return Err(Error::OpenError(format!("{path}: {e}"))),
        };
        Ok(SerialTransport {
            path: path.to_string(),
            port: Some(port),
            timeout: INITIAL_TIMEOUT,
            start_byte_written: false,
        })
    }
}

impl Transport for SerialTransport {
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, Error> {
        let Some(port) = self.port.as_mut() else {
            return Err(Error::Disconnected(format!("{} is closed", self.path)));
        };
        if buf.is_empty() {
            return Ok(0);
        }
        if timeout != self.timeout {
            port.set_timeout(timeout)
                .map_err(|e| Error::Disconnected(e.to_string()))?;
            self.timeout = timeout;
        }
        match port.read(buf) {
            // A read that returns nothing after the port reported data: the
            // other end has gone.
            Ok(0) => Err(Error::Disconnected(format!("{} closed", self.path))),
            Ok(n) => Ok(n),
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock
                ) =>
            {
                Ok(0)
            }
            Err(e) => Err(Error::Disconnected(e.to_string())),
        }
    }

    fn write_start_byte(&mut self) -> Result<(), Error> {
        if self.start_byte_written {
            return Err(Error::OpenError(
                "the start byte has already been written".to_string(),
            ));
        }
        let Some(port) = self.port.as_mut() else {
            return Err(Error::Disconnected(format!("{} is closed", self.path)));
        };
        // Set before writing: even a failed write is never tried again.
        self.start_byte_written = true;
        // The write is bounded by the port's timeout.
        port.write_all(&[START_BYTE])
            .map_err(|e| Error::Disconnected(e.to_string()))?;
        // Wait, for a bounded time, until the byte has left the output queue,
        // so a close soon after (which discards queued output) cannot drop
        // it. Not `flush`: that waits (tcdrain) without a bound, and a busy
        // port can hold it for tens of seconds. Asking the queue length
        // writes nothing.
        let deadline = Instant::now() + START_BYTE_LEAVES;
        while port.bytes_to_write().is_ok_and(|n| n > 0) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), Error> {
        if let Some(port) = self.port.take() {
            // If the start byte is still queued, discard it (this sends
            // nothing), so closing cannot wait on it. Only then: on Linux a
            // pty reports an empty queue as soon as the byte is written, yet
            // flushing the output also drops it from the other end's unread
            // input, so an unconditional flush loses a byte already sent. If
            // the queue cannot be read, flush, so close stays bounded.
            if port.bytes_to_write().map_or(true, |n| n > 0) {
                let _ = port.clear(ClearBuffer::Output);
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("serial port {}", self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pseudo_terminal_names() {
        assert!(is_pseudo_terminal(Path::new("/dev/ttys004")));
        assert!(is_pseudo_terminal(Path::new("/dev/pts/12")));
        assert!(!is_pseudo_terminal(Path::new("/dev/ttys")));
        assert!(!is_pseudo_terminal(Path::new("/dev/cu.enophone")));
        assert!(!is_pseudo_terminal(Path::new("/dev/tty.enophone-SPPDev")));
        assert!(!is_pseudo_terminal(Path::new("/dev/pts/1x")));
    }
}
