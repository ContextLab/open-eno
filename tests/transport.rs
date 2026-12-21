//! Tests of the serial transport against a pseudo-terminal that plays bytes
//! captured from the headset (see `tests/common/pty_device.rs`).
//!
//! No test here opens a real serial port.
#![cfg(all(unix, feature = "serial"))]

mod common;

use std::time::{Duration, Instant};

use common::fixture;
use common::pty_device::{PtyDevice, START_BYTE};
use open_eno::error::Error;
use open_eno::transport::{SerialTransport, Transport};

fn open(device: &PtyDevice) -> SerialTransport {
    SerialTransport::open(&device.path()).expect("open the pty device")
}

/// Wait up to `limit` for `done` to hold.
fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    done()
}

#[test]
fn start_byte_is_the_only_byte_written() {
    let device = PtyDevice::playing(fixture("start_6s.bin"));
    let mut transport = open(&device);
    transport.write_start_byte().unwrap();
    assert!(wait_for(Duration::from_secs(2), || !device
        .received()
        .is_empty()));
    // Anything else would have arrived by now.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(device.received(), [START_BYTE]);
    transport.close().unwrap();
    device.check();
}

#[test]
fn a_second_start_byte_is_refused() {
    let device = PtyDevice::silent();
    let mut transport = open(&device);
    transport.write_start_byte().unwrap();
    assert!(transport.write_start_byte().is_err());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(device.received(), [START_BYTE]);
    transport.close().unwrap();
    device.check();
}

#[test]
fn bytes_read_equal_the_fixture() {
    let bytes = fixture("start_6s.bin");
    let device = PtyDevice::playing(bytes.clone());
    let mut transport = open(&device);
    transport.write_start_byte().unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(20);
    while got.len() < bytes.len() && Instant::now() < deadline {
        let n = transport
            .read(&mut buf, Duration::from_millis(200))
            .unwrap();
        got.extend_from_slice(&buf[..n]);
    }
    assert_eq!(got.len(), bytes.len());
    assert_eq!(got, bytes);
    transport.close().unwrap();
    device.check();
}

#[test]
fn read_with_nothing_pending_returns_zero_after_the_timeout() {
    let device = PtyDevice::silent();
    let mut transport = open(&device);
    transport.write_start_byte().unwrap();
    let mut buf = [0u8; 64];
    let began = Instant::now();
    let n = transport
        .read(&mut buf, Duration::from_millis(300))
        .unwrap();
    let waited = began.elapsed();
    assert_eq!(n, 0);
    assert!(
        waited >= Duration::from_millis(290) && waited < Duration::from_secs(1),
        "waited {waited:?}"
    );
    transport.close().unwrap();
    device.check();
}

#[test]
fn read_after_close_is_disconnected() {
    let device = PtyDevice::silent();
    let mut transport = open(&device);
    transport.write_start_byte().unwrap();
    transport.close().unwrap();
    let mut buf = [0u8; 64];
    assert!(matches!(
        transport.read(&mut buf, Duration::from_millis(50)),
        Err(Error::Disconnected(_))
    ));
    // Closing twice is harmless and writes nothing.
    transport.close().unwrap();
    device.check();
}

#[test]
fn the_port_is_held_exclusively_until_closed() {
    let device = PtyDevice::silent();
    let mut transport = open(&device);
    assert!(matches!(
        SerialTransport::open(&device.path()),
        Err(Error::OpenError(_))
    ));
    transport.close().unwrap();
    let mut again = open(&device);
    again.close().unwrap();
    assert!(device.received().is_empty());
}

#[test]
fn opening_a_missing_path_is_an_open_error() {
    let missing = std::env::temp_dir().join("open-eno-no-such-port");
    match SerialTransport::open(missing.to_str().unwrap()) {
        Err(Error::OpenError(message)) => assert!(!message.is_empty()),
        Err(other) => panic!("expected OpenError, got {other:?}"),
        Ok(_) => panic!("opened a path that does not exist"),
    }
}

#[test]
fn describe_names_the_port() {
    let device = PtyDevice::silent();
    let mut transport = open(&device);
    assert!(transport.describe().contains(&device.path()));
    transport.close().unwrap();
}

/// Writes `bytes` to the device's port directly, bypassing the library.
fn write_directly(device: &PtyDevice, bytes: &[u8]) {
    use std::io::Write;
    let mut port = std::fs::OpenOptions::new()
        .write(true)
        .open(device.path())
        .unwrap();
    port.write_all(bytes).unwrap();
    std::thread::sleep(Duration::from_millis(100));
}

#[test]
#[should_panic(expected = "not one")]
fn the_device_fails_the_test_on_a_second_byte() {
    let device = PtyDevice::silent();
    write_directly(&device, &[START_BYTE, 0x14]);
    device.check();
}

#[test]
#[should_panic(expected = "not 0xaa")]
fn the_device_fails_the_test_on_a_wrong_byte() {
    let device = PtyDevice::silent();
    write_directly(&device, &[0x55]);
    device.check();
}
