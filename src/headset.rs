//! The live connection to a headset.
//!
//! [`Headset::start`] writes the start byte through a [`Transport`] and starts
//! a reader thread. For each read the thread hands the bytes, in this order,
//! to every open recording (so a slow or full stream can never cost recorded
//! bytes), to the decoder, and then offers the chunks completed to every
//! [`Stream`]'s bounded queue without waiting: a chunk that does not fit is
//! dropped for that stream only.
//!
//! The first recording opened gets every byte received after the start byte,
//! exactly as received: until then the headset keeps those bytes, up to
//! [`BACKLOG_LIMIT`]. A recording opened later, or after the limit was passed,
//! starts with the bytes read after it was opened.
//!
//! [`SILENCE_LIMIT`] without a byte ends the connection: every stream yields
//! [`Error::Disconnected`] once and then ends, open recordings are closed,
//! and the transport is closed. [`Headset::close`], or dropping the
//! [`Headset`], does the same without the error.

use crate::chunk::{Chunk, Chunker};
use crate::error::Error;
use crate::record::{Meta, RecordingWriter};
use crate::transport::Transport;
use std::any::Any;
use std::io;
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Samples per live chunk: 0.1 s.
pub const SAMPLES_PER_CHUNK: usize = 25;
/// How long one read waits for bytes.
pub const READ_TIMEOUT: Duration = Duration::from_millis(200);
/// No sample this long after the start byte is [`Error::NoData`]; no byte
/// this long after the stream started is [`Error::Disconnected`].
pub const SILENCE_LIMIT: Duration = Duration::from_secs(5);
/// What a headset in pairing mode sends ("device not ready").
pub const NOT_READY_REPLY: [u8; 10] = [0xFF, 0x01, 0x00, 0x02, 0x00, 0x0A, 0x10, 0x05, 0x01, 0x00];
/// Bytes kept for the first recording until it is opened: 60 seconds of
/// stream (20-byte packets, 250 a second).
pub const BACKLOG_LIMIT: usize = 300_000;

const NOT_READY_MESSAGE: &str = "it answered as a headset in pairing mode does; \
     switch it off, switch it on normally (not into pairing mode) and connect again";
const SILENCE_MESSAGE: &str = "no data for 5 seconds";

/// Lock a mutex, carrying on if a panic elsewhere poisoned it: every value
/// guarded here stays consistent between statements.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// One recording, shared by its handle and the reader thread.
enum Slot {
    Open(Box<RecordingWriter>),
    Closed {
        /// What closing gave, until the handle takes it.
        result: Option<io::Result<Meta>>,
        /// Sample positions in the recording when it closed (0 on error).
        end: u64,
    },
}

impl Slot {
    /// Close the writer if it is still open, keeping the result.
    fn close(&mut self) {
        if matches!(self, Slot::Open(_)) {
            let closed = Slot::Closed {
                result: None,
                end: 0,
            };
            if let Slot::Open(writer) = mem::replace(self, closed) {
                let result = writer.close();
                let end = result.as_ref().map_or(0, |meta| meta.samples);
                *self = Slot::Closed {
                    result: Some(result),
                    end,
                };
            }
        }
    }
}

/// The bytes read since the start byte, kept for the first recording.
struct Backlog {
    /// Host time just after the start byte was written.
    started_unix: f64,
    reads: Vec<(Vec<u8>, f64)>,
    bytes: usize,
}

struct Recorders {
    /// `None` once the first recording took it or it passed the limit.
    backlog: Option<Backlog>,
    slots: Vec<Arc<Mutex<Slot>>>,
    /// Set when the reader has ended: why no recording can start.
    ended: Option<Error>,
}

struct Streams {
    senders: Vec<SyncSender<Chunk>>,
    /// The reader has ended; a new stream is closed at once.
    ended: bool,
    /// Why the reader ended, if the link failed. Set before the senders are
    /// dropped, so a stream that sees its queue close finds it here.
    failure: Option<Error>,
}

/// State shared by the [`Headset`], its reader thread, its streams and its
/// recordings. Lock order: `recorders` before a slot; `streams` is never
/// held with another lock.
struct Shared {
    recorders: Mutex<Recorders>,
    streams: Mutex<Streams>,
    sample_index: AtomicU64,
    stop: AtomicBool,
    /// An error from closing the transport, for [`Headset::close`].
    close_error: Mutex<Option<Error>>,
}

impl Shared {
    fn new(started_unix: f64) -> Shared {
        Shared {
            recorders: Mutex::new(Recorders {
                backlog: Some(Backlog {
                    started_unix,
                    reads: Vec::new(),
                    bytes: 0,
                }),
                slots: Vec::new(),
                ended: None,
            }),
            streams: Mutex::new(Streams {
                senders: Vec::new(),
                ended: false,
                failure: None,
            }),
            sample_index: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            close_error: Mutex::new(None),
        }
    }

    /// Give `bytes` to the backlog and every open recording.
    fn record(&self, bytes: &[u8], received_at: f64) {
        let mut recorders = lock(&self.recorders);
        if let Some(backlog) = recorders.backlog.as_mut() {
            if backlog.bytes + bytes.len() > BACKLOG_LIMIT {
                recorders.backlog = None;
            } else {
                backlog.bytes += bytes.len();
                backlog.reads.push((bytes.to_vec(), received_at));
            }
        }
        for slot in &recorders.slots {
            if let Slot::Open(writer) = &mut *lock(slot) {
                writer.write(bytes, received_at);
            }
        }
    }

    /// Offer each chunk to every stream that has room; forget streams that
    /// were dropped.
    fn publish(&self, chunks: Vec<Chunk>) {
        if chunks.is_empty() {
            return;
        }
        let mut streams = lock(&self.streams);
        for chunk in chunks {
            streams
                .senders
                .retain(|tx| match tx.try_send(chunk.clone()) {
                    Ok(()) | Err(TrySendError::Full(_)) => true,
                    Err(TrySendError::Disconnected(_)) => false,
                });
        }
    }

    /// Close every open recording; refuse new ones with `reason`.
    fn close_recordings(&self, reason: Error) {
        let slots = {
            let mut recorders = lock(&self.recorders);
            recorders.backlog = None;
            recorders.ended = Some(reason);
            mem::take(&mut recorders.slots)
        };
        for slot in slots {
            lock(&slot).close();
        }
    }

    /// End every stream: queued chunks stay readable, then `failure` (if
    /// any) once, then the end.
    fn end_streams(&self, failure: Option<Error>) {
        let mut streams = lock(&self.streams);
        streams.failure = failure;
        streams.ended = true;
        streams.senders.clear();
    }
}

/// The reader thread. However it ends (stopped, link failure, panic), the
/// rows not yet cut are sent as a last chunk, recordings are closed, the
/// transport is closed and then the streams end.
fn run_reader(
    shared: &Shared,
    mut transport: Box<dyn Transport>,
    started: Sender<Result<(), Error>>,
) {
    let mut chunker = Chunker::new(SAMPLES_PER_CHUNK);
    let mut started = Some(started);
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
        read_loop(shared, transport.as_mut(), &mut chunker, &mut started)
    }));
    let (failure, panicked) = match outcome {
        Ok(Ok(())) => (None, false),
        Ok(Err(e)) => (Some(e), false),
        Err(payload) => (
            Some(Error::Disconnected(format!(
                "the reader thread panicked: {}",
                panic_message(payload.as_ref())
            ))),
            true,
        ),
    };
    // Every step below runs even if one before it panics, so the streams
    // always end and `Headset::start` is always answered.
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(tx) = started.take() {
            let reason = failure.clone().unwrap_or_else(|| {
                Error::Disconnected("stopped before the first sample".to_string())
            });
            let _ = tx.send(Err(reason));
        }
        if !panicked {
            shared.publish(chunker.finish().into_iter().collect());
        }
    }));
    let reason = failure
        .clone()
        .unwrap_or_else(|| Error::Disconnected("the headset was closed".to_string()));
    let _ = panic::catch_unwind(AssertUnwindSafe(|| shared.close_recordings(reason)));
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Err(e) = transport.close() {
            *lock(&shared.close_error) = Some(e);
        }
        drop(transport);
    }));
    shared.end_streams(failure);
}

/// Read until stopped (`Ok`) or until the link fails or goes silent. Before
/// the first sample, `started` is `Some` and the start is judged here.
fn read_loop(
    shared: &Shared,
    transport: &mut dyn Transport,
    chunker: &mut Chunker,
    started: &mut Option<Sender<Result<(), Error>>>,
) -> Result<(), Error> {
    let mut buf = vec![0u8; 4096];
    let began = Instant::now();
    let mut last_bytes = began;
    // The first bytes, one more than the not-ready reply at most.
    let mut early: Vec<u8> = Vec::with_capacity(NOT_READY_REPLY.len() + 1);
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        let n = transport.read(&mut buf, READ_TIMEOUT)?;
        if n > 0 {
            let received_at = now_unix();
            last_bytes = Instant::now();
            let bytes = &buf[..n];
            shared.record(bytes, received_at);
            let chunks = chunker.push(bytes, received_at);
            shared
                .sample_index
                .store(chunker.samples(), Ordering::SeqCst);
            shared.publish(chunks);
            if started.is_some() {
                let room = (NOT_READY_REPLY.len() + 1).saturating_sub(early.len());
                early.extend_from_slice(&bytes[..n.min(room)]);
                if !chunker.before_first_sample() {
                    if let Some(tx) = started.take() {
                        let _ = tx.send(Ok(()));
                    }
                }
            }
        }
        if started.is_some() {
            let not_ready = early == NOT_READY_REPLY;
            // Exactly the reply, and nothing more for a whole read.
            if not_ready && n == 0 {
                return Err(Error::NotReady(NOT_READY_MESSAGE.to_string()));
            }
            if began.elapsed() >= SILENCE_LIMIT {
                return Err(if not_ready {
                    Error::NotReady(NOT_READY_MESSAGE.to_string())
                } else {
                    Error::NoData
                });
            }
        } else if last_bytes.elapsed() >= SILENCE_LIMIT {
            return Err(Error::Disconnected(SILENCE_MESSAGE.to_string()));
        }
    }
}

/// A connected headset with its reader thread.
pub struct Headset {
    shared: Arc<Shared>,
    reader: Option<JoinHandle<()>>,
}

impl Headset {
    /// Write the start byte, start the reader thread and return once the
    /// first sample has been decoded.
    ///
    /// Fails with [`Error::NotReady`] if the bytes received are exactly
    /// [`NOT_READY_REPLY`], and with [`Error::NoData`] if no sample arrives
    /// within [`SILENCE_LIMIT`]. On failure the reader thread has ended and
    /// the transport is closed.
    pub fn start(mut transport: Box<dyn Transport>) -> Result<Headset, Error> {
        if let Err(e) = transport.write_start_byte() {
            let _ = transport.close();
            return Err(e);
        }
        let shared = Arc::new(Shared::new(now_unix()));
        let (tx, rx) = mpsc::channel();
        let worker = Arc::clone(&shared);
        // If the thread cannot be made, the closure, and the transport in
        // it, is dropped, which closes the port.
        let reader = thread::Builder::new()
            .name("open-eno reader".to_string())
            .spawn(move || run_reader(&worker, transport, tx))
            .map_err(|e| Error::OpenError(format!("could not start the reader thread: {e}")))?;
        let mut headset = Headset {
            shared,
            reader: Some(reader),
        };
        match rx.recv() {
            Ok(Ok(())) => Ok(headset),
            Ok(Err(e)) => {
                let _ = headset.shutdown();
                Err(e)
            }
            // The reader always answers before it ends; this is a fallback.
            Err(_) => {
                let _ = headset.shutdown();
                Err(Error::Disconnected(
                    "the reader thread ended before the first sample".to_string(),
                ))
            }
        }
    }

    /// A new stream of live chunks, with its own queue of up to `maxsize`
    /// chunks (at least 1). A chunk that arrives while the queue is full is
    /// dropped for this stream only; the gap shows in [`Chunk::index`].
    ///
    /// After [`Headset::close`] the stream ends once its queued chunks are
    /// read. After the link drops it yields [`Error::Disconnected`] once and
    /// then ends. A stream opened after the link dropped does that at once.
    pub fn stream(&self, maxsize: usize) -> Stream {
        let (tx, rx) = mpsc::sync_channel(maxsize.max(1));
        {
            let mut streams = lock(&self.shared.streams);
            if !streams.ended {
                streams.senders.push(tx);
            }
            // Otherwise `tx` is dropped here, which closes the queue.
        }
        Stream {
            rx,
            shared: Arc::clone(&self.shared),
            done: false,
        }
    }

    /// Start recording into `dir` (see [`crate::record`]). The first
    /// recording of a connection holds every byte received after the start
    /// byte, if opened within [`BACKLOG_LIMIT`] bytes of stream; others start
    /// when opened. Several recordings may be open at once.
    ///
    /// Fails with [`Error::OpenError`] if the folder cannot be made or
    /// already holds a recording, and with [`Error::Disconnected`] after the
    /// link dropped.
    pub fn record(&self, dir: &Path, participant: Option<&str>) -> Result<RecordingHandle, Error> {
        let mut recorders = lock(&self.shared.recorders);
        if let Some(reason) = &recorders.ended {
            return Err(reason.clone());
        }
        let started_unix = recorders
            .backlog
            .as_ref()
            .map_or_else(now_unix, |b| b.started_unix);
        let mut writer = RecordingWriter::create(dir, participant, started_unix)
            .map_err(|e| Error::OpenError(format!("recording folder {}: {e}", dir.display())))?;
        if let Some(backlog) = recorders.backlog.take() {
            for (bytes, received_at) in &backlog.reads {
                writer.write(bytes, *received_at);
            }
        }
        let slot = Arc::new(Mutex::new(Slot::Open(Box::new(writer))));
        recorders.slots.push(Arc::clone(&slot));
        Ok(RecordingHandle {
            slot,
            shared: Arc::clone(&self.shared),
        })
    }

    /// Index of the next sample: samples decoded plus samples lost.
    pub fn sample_index(&self) -> u64 {
        self.shared.sample_index.load(Ordering::SeqCst)
    }

    /// Stop the reader thread, close open recordings and the transport.
    /// Returns an error only if closing the transport failed.
    pub fn close(mut self) -> Result<(), Error> {
        self.shutdown()
    }

    fn shutdown(&mut self) -> Result<(), Error> {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(reader) = self.reader.take() {
            // The reader catches its own panics, so join cannot fail.
            let _ = reader.join();
        }
        match lock(&self.shared.close_error).take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

impl Drop for Headset {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// Live chunks from a [`Headset`] (see [`Headset::stream`]). Iterating blocks
/// until the next chunk or the end.
pub struct Stream {
    rx: Receiver<Chunk>,
    shared: Arc<Shared>,
    done: bool,
}

/// The result of [`Stream::next_timeout`].
#[derive(Debug, Clone, PartialEq)]
pub enum Wait {
    /// What [`Iterator::next`] would have returned: a chunk or the failure.
    Item(Result<Chunk, Error>),
    /// Nothing arrived within the time given; the stream is still open.
    TimedOut,
    /// The stream has ended.
    End,
}

impl Stream {
    /// Like [`Iterator::next`], but gives up after `timeout` with
    /// [`Wait::TimedOut`], so a caller can do other things (such as check for
    /// an interrupt) between waits.
    pub fn next_timeout(&mut self, timeout: Duration) -> Wait {
        if self.done {
            return Wait::End;
        }
        match self.rx.recv_timeout(timeout) {
            Ok(chunk) => Wait::Item(Ok(chunk)),
            Err(mpsc::RecvTimeoutError::Timeout) => Wait::TimedOut,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.done = true;
                match lock(&self.shared.streams).failure.clone() {
                    Some(e) => Wait::Item(Err(e)),
                    None => Wait::End,
                }
            }
        }
    }
}

impl Iterator for Stream {
    type Item = Result<Chunk, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.rx.recv() {
            Ok(chunk) => Some(Ok(chunk)),
            Err(_) => {
                self.done = true;
                lock(&self.shared.streams).failure.clone().map(Err)
            }
        }
    }
}

/// An open recording (see [`Headset::record`]). Dropping it closes the
/// recording, as [`RecordingHandle::close`] does.
pub struct RecordingHandle {
    slot: Arc<Mutex<Slot>>,
    shared: Arc<Shared>,
}

impl RecordingHandle {
    /// Place a marker at the next sample of the recording and return that
    /// sample number. Once the recording has been closed (by the headset
    /// closing or the link dropping) the marker is not saved and the number
    /// of sample positions the recording ended with is returned.
    pub fn mark(&self, label: &str) -> u64 {
        match &mut *lock(&self.slot) {
            Slot::Open(writer) => writer.mark(label, now_unix()),
            Slot::Closed { end, .. } => *end,
        }
    }

    /// Close the recording (see [`RecordingWriter::close`]) and return its
    /// metadata. If the headset already closed it, returns what that gave.
    pub fn close(self) -> io::Result<Meta> {
        self.finish()
    }

    fn finish(&self) -> io::Result<Meta> {
        lock(&self.shared.recorders)
            .slots
            .retain(|s| !Arc::ptr_eq(s, &self.slot));
        let mut slot = lock(&self.slot);
        slot.close();
        match &mut *slot {
            Slot::Closed { result, .. } => result
                .take()
                .unwrap_or_else(|| Err(io::Error::other("the recording was already closed"))),
            Slot::Open(_) => unreachable!("closed just above"),
        }
    }
}

impl Drop for RecordingHandle {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
