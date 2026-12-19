//! Tests of `Headset` over the serial transport, against a pseudo-terminal
//! that plays bytes captured from the headset at the headset's pace (see
//! `tests/common/pty_device.rs`). The timeouts are real: tests that wait for
//! the 5-second silence limit take that long.
#![cfg(all(unix, feature = "serial"))]

mod common;

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use common::fixture;
use common::pty_device::PtyDevice;
use common::temp::TempDir;
use open_eno::chunk::Chunk;
use open_eno::error::Error;
use open_eno::headset::{Headset, Stream};
use open_eno::packet::{Decoder, Event};
use open_eno::record::Meta;
use open_eno::replay::read_recording;
use open_eno::transport::SerialTransport;

const FIXTURE: &str = "start_6s.bin";
const FIXTURE_ROWS: usize = 1409;

fn start(device: &PtyDevice) -> Result<Headset, Error> {
    let transport = SerialTransport::open(&device.path()).expect("open the pty device");
    Headset::start(Box::new(transport))
}

/// The rows the decoder gives for `bytes`.
fn decoded(bytes: &[u8]) -> Vec<[f64; 4]> {
    Decoder::new()
        .push(bytes)
        .into_iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.microvolts),
            Event::Lost { .. } => None,
        })
        .collect()
}

/// Every item of `stream` to its end: the chunks, and the error if one came.
/// Fails if anything follows the error.
fn drain(stream: Stream) -> (Vec<Chunk>, Option<Error>) {
    let mut chunks = Vec::new();
    let mut error = None;
    for item in stream {
        assert!(error.is_none(), "an item came after {error:?}: {item:?}");
        match item {
            Ok(chunk) => chunks.push(chunk),
            Err(e) => error = Some(e),
        }
    }
    (chunks, error)
}

fn read_meta(dir: &Path) -> Meta {
    serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap()).unwrap()
}

#[test]
fn the_first_chunk_starts_at_sample_zero() {
    let device = PtyDevice::playing(fixture(FIXTURE));
    let headset = start(&device).unwrap();
    assert!(headset.sample_index() >= 1);
    // Chunks made before the first stream is opened are kept for it.
    thread::sleep(Duration::from_millis(500));
    assert!(headset.sample_index() >= 100);
    let mut stream = headset.stream(100);
    let first = stream.next().unwrap().unwrap();
    assert_eq!(first.index, 0);
    assert_eq!(first.first_sample, 0);
    assert_eq!(first.data.len(), 25);
    headset.close().unwrap();
    device.check();
}

#[test]
fn the_stream_to_its_end_equals_the_decoder_output() {
    let bytes = fixture(FIXTURE);
    let device = PtyDevice::playing(bytes.clone());
    let headset = start(&device).unwrap();
    // Opened a second into the stream, the first stream still gets it whole.
    thread::sleep(Duration::from_secs(1));
    let (chunks, error) = drain(headset.stream(1000));
    assert_eq!(
        error,
        Some(Error::Disconnected("no data for 5 seconds".to_string()))
    );
    let rows: Vec<[f64; 4]> = chunks.iter().flat_map(|c| c.data.clone()).collect();
    assert_eq!(rows.len(), FIXTURE_ROWS);
    assert_eq!(rows, decoded(&bytes));
    let mut next_sample = 0;
    for (i, chunk) in chunks.iter().enumerate() {
        assert_eq!(chunk.index, i as u64);
        assert_eq!(chunk.first_sample, next_sample);
        assert_eq!(chunk.lost, 0);
        next_sample += chunk.data.len() as u64;
    }
    assert_eq!(headset.sample_index(), FIXTURE_ROWS as u64);
    // The link dropped, so close has nothing left to do.
    headset.close().unwrap();
    device.check();
}

#[test]
fn not_ready_pattern() {
    let device = PtyDevice::not_ready();
    let began = Instant::now();
    match start(&device) {
        Err(Error::NotReady(message)) => assert!(!message.is_empty()),
        Err(other) => panic!("expected NotReady, got {other:?}"),
        Ok(_) => panic!("started on a headset that is not ready"),
    }
    assert!(began.elapsed() < Duration::from_secs(5));
    // The transport was closed: the port can be opened again.
    SerialTransport::open(&device.path()).unwrap();
    device.check();
}

#[test]
fn a_silent_device_is_no_data() {
    let device = PtyDevice::silent();
    let began = Instant::now();
    let result = start(&device);
    let waited = began.elapsed();
    assert!(
        matches!(result, Err(Error::NoData)),
        "got {:?}",
        result.err()
    );
    assert!(
        waited >= Duration::from_secs(5) && waited <= Duration::from_secs(6),
        "waited {waited:?}"
    );
    SerialTransport::open(&device.path()).unwrap();
    device.check();
}

#[test]
fn link_drop_closes_recording() {
    let bytes = fixture(FIXTURE);
    let device = PtyDevice::playing_until(bytes.clone(), 10_000);
    let headset = start(&device).unwrap();
    let tmp = TempDir::new("link-drop");
    let dir = tmp.join("session");
    let recording = headset.record(&dir, Some("P01")).unwrap();
    recording.mark("eyes open").unwrap();
    let mut stream = headset.stream(1000);
    let mut rows = 0;
    let error = loop {
        match stream.next() {
            Some(Ok(chunk)) => rows += chunk.data.len(),
            Some(Err(e)) => break e,
            None => panic!("the stream ended without an error"),
        }
    };
    let ended = Instant::now();
    assert_eq!(
        error,
        Error::Disconnected("no data for 5 seconds".to_string())
    );
    assert!(stream.next().is_none());
    assert!(stream.next().is_none());
    let silent_from = device.finished_at().expect("the device played everything");
    let after = ended - silent_from;
    assert!(
        after >= Duration::from_secs(5) && after <= Duration::from_millis(6500),
        "ended {after:?} after the last byte"
    );
    assert_eq!(rows, decoded(&bytes[..10_000]).len());

    // Closed by the reader thread before the stream ended.
    let meta = read_meta(&dir);
    assert!(meta.finished);
    assert_eq!(meta.participant.as_deref(), Some("P01"));
    let raw = std::fs::read(dir.join("raw.bin")).unwrap();
    assert_eq!(raw.len(), 10_000);
    assert_eq!(raw, device.played());
    assert_eq!(raw, bytes[..10_000]);
    assert!(dir.join("recording.bdf").exists());

    // A marker after the drop is refused with the reason, and not saved.
    let reason = Error::Disconnected("no data for 5 seconds".to_string());
    assert!(recording.is_closed());
    assert_eq!(recording.link_failure(), Some(reason.clone()));
    assert_eq!(recording.mark("after the drop"), Err(reason));

    let closed = recording.close().unwrap();
    assert_eq!(closed, meta);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.data, decoded(&bytes[..10_000]));
    assert_eq!(rec.markers.len(), 1);
    assert_eq!(rec.markers[0].label, "eyes open");

    // After the drop: a new stream ends at once with the same error, and
    // recording is refused.
    let (chunks, error) = drain(headset.stream(10));
    assert!(chunks.is_empty());
    assert_eq!(
        error,
        Some(Error::Disconnected("no data for 5 seconds".to_string()))
    );
    assert!(matches!(
        headset.record(&tmp.join("later"), None),
        Err(Error::Disconnected(_))
    ));
    headset.close().unwrap();
    device.check();
}

#[test]
fn slow_consumer_loses_no_recorded_samples() {
    let bytes = fixture(FIXTURE);
    let device = PtyDevice::playing(bytes.clone());
    let headset = start(&device).unwrap();
    let tmp = TempDir::new("slow-consumer");
    let dir = tmp.join("session");
    let recording = headset.record(&dir, None).unwrap();
    let slow = headset.stream(2);
    let fast = headset.stream(1000);
    let slow_reader = thread::spawn(move || {
        let mut indexes = Vec::new();
        for item in slow {
            match item {
                Ok(chunk) => indexes.push(chunk.index),
                Err(e) => return (indexes, Some(e)),
            }
            thread::sleep(Duration::from_millis(500));
        }
        (indexes, None)
    });
    let fast_reader = thread::spawn(move || drain(fast));
    let (slow_indexes, slow_error) = slow_reader.join().unwrap();
    let (fast_chunks, fast_error) = fast_reader.join().unwrap();

    let chunk_count = FIXTURE_ROWS.div_ceil(25) as u64;
    let fast_indexes: Vec<u64> = fast_chunks.iter().map(|c| c.index).collect();
    assert_eq!(fast_indexes, (0..chunk_count).collect::<Vec<_>>());
    assert!(matches!(fast_error, Some(Error::Disconnected(_))));
    assert!(matches!(slow_error, Some(Error::Disconnected(_))));
    assert!(!slow_indexes.is_empty());
    assert!(
        slow_indexes.windows(2).any(|w| w[1] > w[0] + 1),
        "the slow stream saw every chunk: {slow_indexes:?}"
    );
    assert!(slow_indexes.windows(2).all(|w| w[1] > w[0]));

    let meta = recording.close().unwrap();
    assert!(meta.finished);
    assert_eq!(meta.samples, FIXTURE_ROWS as u64);
    assert_eq!(meta.lost, 0);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.data.len(), FIXTURE_ROWS);
    assert_eq!(rec.data, decoded(&bytes));
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), bytes);
    headset.close().unwrap();
    device.check();
}

#[test]
fn close_ends_streams_cleanly_and_closes_the_recording() {
    let device = PtyDevice::playing(fixture(FIXTURE));
    let headset = start(&device).unwrap();
    let tmp = TempDir::new("close");
    let dir = tmp.join("session");
    let recording = headset.record(&dir, None).unwrap();
    let mut stream = headset.stream(1000);
    for _ in 0..4 {
        stream.next().unwrap().unwrap();
    }
    let began = Instant::now();
    headset.close().unwrap();
    assert!(began.elapsed() < Duration::from_secs(2));
    let (_rest, error) = drain(stream);
    assert_eq!(error, None);
    let meta = read_meta(&dir);
    assert!(meta.finished);
    assert!(meta.samples >= 100);
    // A mark after the close is refused and not saved; the recording was
    // closed by the headset, not by a link drop.
    assert!(recording.is_closed());
    assert_eq!(recording.link_failure(), None);
    match recording.mark("too late") {
        Err(Error::Closed(message)) => assert!(message.contains("closed"), "{message}"),
        other => panic!("expected Closed, got {other:?}"),
    }
    assert_eq!(recording.close().unwrap(), meta);
    assert!(read_recording(&dir).unwrap().markers.is_empty());
    SerialTransport::open(&device.path()).unwrap();
    device.check();
}

#[test]
fn dropping_the_headset_stops_the_reader_and_releases_the_port() {
    let device = PtyDevice::playing(fixture(FIXTURE));
    let headset = start(&device).unwrap();
    let stream = headset.stream(1000);
    // The headset holds the port exclusively while open.
    assert!(SerialTransport::open(&device.path()).is_err());
    let began = Instant::now();
    drop(headset);
    assert!(began.elapsed() < Duration::from_secs(2));
    SerialTransport::open(&device.path()).unwrap();
    let (_chunks, error) = drain(stream);
    assert_eq!(error, None);
    device.check();
}

#[test]
fn a_recording_closed_by_its_handle_stops_taking_bytes() {
    let bytes = fixture(FIXTURE);
    let device = PtyDevice::playing(bytes.clone());
    let headset = start(&device).unwrap();
    let tmp = TempDir::new("handle-close");
    let dir = tmp.join("session");
    let recording = headset.record(&dir, None).unwrap();
    thread::sleep(Duration::from_millis(500));
    assert!(!recording.is_closed());
    let sample = recording.mark("half a second").unwrap();
    assert!(sample > 0);
    let meta = recording.close().unwrap();
    assert!(meta.finished);
    let raw = std::fs::read(dir.join("raw.bin")).unwrap();
    assert!(raw.len() < bytes.len());
    assert_eq!(raw, bytes[..raw.len()]);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), raw);
    // Only the first recording gets the bytes from the start byte on; a later
    // one starts when it is opened.
    let later_dir = tmp.join("later");
    let later = headset.record(&later_dir, None).unwrap();
    thread::sleep(Duration::from_millis(300));
    let later_meta = later.close().unwrap();
    let later_raw = std::fs::read(later_dir.join("raw.bin")).unwrap();
    assert!(!later_raw.is_empty());
    let played = device.played();
    assert!(played
        .windows(later_raw.len())
        .any(|w| w == later_raw.as_slice()));
    assert!(later_meta.started_unix > meta.started_unix);
    // A folder that already holds a recording is refused.
    assert!(matches!(
        headset.record(&dir, None),
        Err(Error::OpenError(_))
    ));
    headset.close().unwrap();
    device.check();
}

#[test]
fn only_the_first_stream_gets_the_chunks_made_before_it() {
    let device = PtyDevice::playing(fixture(FIXTURE));
    let headset = start(&device).unwrap();
    thread::sleep(Duration::from_millis(500));
    let mut first = headset.stream(1000);
    thread::sleep(Duration::from_millis(500));
    // About 250 samples (10 chunks) have been made by now.
    let at = headset.sample_index();
    assert!(at >= 200, "sample index {at}");
    let mut second = headset.stream(1000);
    let a = first.next().unwrap().unwrap();
    assert_eq!((a.index, a.first_sample), (0, 0));
    // A later stream starts at the present: with the chunk that holds the
    // samples arriving when it was opened (one chunk may have been completed
    // but not yet handed out).
    let b = second.next().unwrap().unwrap();
    assert_eq!(b.first_sample, 25 * b.index);
    assert!(
        b.first_sample + 50 >= at,
        "the second stream began at sample {} with {at} made",
        b.first_sample
    );
    headset.close().unwrap();
    device.check();
}

#[test]
fn a_marker_at_the_start_goes_through_the_handle() {
    let device = PtyDevice::playing(fixture(FIXTURE));
    let headset = start(&device).unwrap();
    let tmp = TempDir::new("handle-mark-at-start");
    let dir = tmp.join("session");
    let recording = headset.record(&dir, None).unwrap();
    thread::sleep(Duration::from_millis(400));
    let later = recording.mark("later").unwrap();
    assert!(later > 0);
    recording.mark_at_start("from the start").unwrap();
    recording.close().unwrap();
    let markers = read_recording(&dir).unwrap().markers;
    let placed: Vec<(&str, u64)> = markers
        .iter()
        .map(|m| (m.label.as_str(), m.sample))
        .collect();
    assert_eq!(placed, [("later", later), ("from the start", 0)]);

    // Once the headset has closed the recording, the marker is refused.
    let other = headset.record(&tmp.join("other"), None).unwrap();
    headset.close().unwrap();
    assert!(matches!(
        other.mark_at_start("too late"),
        Err(Error::Closed(_))
    ));
}

#[test]
fn an_abandoned_recording_gets_no_closing_files() {
    let device = PtyDevice::playing(fixture(FIXTURE));
    let headset = start(&device).unwrap();
    let tmp = TempDir::new("handle-abandon");
    let dir = tmp.join("session");
    let recording = headset.record(&dir, None).unwrap();
    thread::sleep(Duration::from_millis(400));
    // The folder is moved away and another takes its name: what is written by the
    // folder's path from now on would land in the other one.
    let away = tmp.join("away");
    std::fs::rename(&dir, &away).unwrap();
    std::fs::create_dir(&dir).unwrap();
    recording.abandon();
    headset.close().unwrap();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    // What was begun is a recording that was never closed, and reads as one.
    let back = read_recording(&away).unwrap();
    assert!(!back.meta.finished);
    assert!(!back.data.is_empty());
    assert!(!away.join("recording.bdf").exists());
}

/// The recording's folder is swapped while the link is up; the link then drops, and the
/// reader thread is the one that closes the recording.
#[cfg(unix)]
fn swapped_before_the_link_drops(tag: &str, swap: impl FnOnce(&Path, &Path)) {
    let device = PtyDevice::playing_until(fixture(FIXTURE), 10_000);
    let headset = start(&device).unwrap();
    let tmp = TempDir::new(tag);
    let dir = tmp.join("session");
    let recording = headset.record(&dir, None).unwrap();
    thread::sleep(Duration::from_millis(400));
    let away = tmp.join("away");
    std::fs::rename(&dir, &away).unwrap();
    let other = tmp.join("other");
    std::fs::create_dir(&other).unwrap();
    swap(&other, &dir);
    let (_, error) = drain(headset.stream(1000));
    assert!(matches!(error, Some(Error::Disconnected(_))));
    assert!(recording.is_closed());
    // Nothing went into what took the name, and the handle says why.
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    let error = recording.close().unwrap_err();
    assert!(open_eno::record::folder_changed(&error), "{error}");
    let back = read_recording(&away).unwrap();
    assert!(!back.meta.finished);
    assert_eq!(std::fs::read(away.join("raw.bin")).unwrap().len(), 10_000);
    assert!(!away.join("recording.bdf").exists());
}

#[test]
#[cfg(unix)]
fn a_link_drop_does_not_close_into_a_folder_that_took_the_name() {
    swapped_before_the_link_drops("drop-swap-dir", |other, dir| {
        std::fs::rename(other, dir).unwrap();
        // `other` is looked at afterwards: it leads to the one at the recording's name.
        std::os::unix::fs::symlink(dir, other).unwrap();
    });
}

#[test]
#[cfg(unix)]
fn a_link_drop_does_not_close_through_a_link_that_took_the_name() {
    swapped_before_the_link_drops("drop-swap-link", |other, dir| {
        std::os::unix::fs::symlink(other, dir).unwrap();
    });
}
