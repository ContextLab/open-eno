//! Python bindings: the `open_eno._core` extension module.
//!
//! Built by maturin with the `python` feature. The public Python names are
//! re-exported by `python/open_eno/__init__.py`.
//!
//! Locking rule: a [`Mutex`] taken while the thread is detached from the
//! interpreter (`Python::detach`) is always released before re-attaching, so
//! a thread holding the interpreter never waits for a lock whose holder is
//! waiting for the interpreter. Every call that can block (waiting for a
//! chunk, connecting, closing, opening a recording, reading a recording)
//! runs detached.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use numpy::ndarray::Array2;
use numpy::{IntoPyArray, PyArray2, PyUntypedArrayMethods};
use pyo3::create_exception;
use pyo3::exceptions::{
    PyException, PyFileExistsError, PyFileNotFoundError, PyOSError, PyValueError,
};
use pyo3::prelude::*;

use crate::chunk::Chunk;
use crate::error::Error as LinkError;
use crate::headset::{Headset, RecordingHandle, Stream, Wait, SAMPLES_PER_CHUNK};
use crate::packet::{CHANNELS, SAMPLE_RATE};
use crate::record::{Marker, FILES};
use crate::replay::{ReadError, Replay};
use crate::transport::rules::normalize_address;
use crate::transport::SerialTransport;

/// Longest a `next()` waits before checking for Ctrl-C.
const POLL: Duration = Duration::from_millis(100);

create_exception!(
    open_eno,
    Error,
    PyException,
    "Base class of the errors raised by open_eno."
);
create_exception!(open_eno, NoHeadset, Error, "No paired enophone was found.");
create_exception!(
    open_eno,
    SeveralHeadsets,
    Error,
    "More than one paired enophone was found; the message lists them."
);
create_exception!(
    open_eno,
    NotReady,
    Error,
    "The headset answered as in pairing mode; switch it on normally and try again."
);
create_exception!(
    open_eno,
    OpenError,
    Error,
    "The port could not be opened or set up."
);
create_exception!(
    open_eno,
    NoData,
    Error,
    "The port opened, but no data arrived within 5 seconds."
);
create_exception!(
    open_eno,
    Disconnected,
    Error,
    "The connection to the headset was lost."
);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn link_error(e: LinkError) -> PyErr {
    let message = e.to_string();
    match e {
        LinkError::NoHeadset => NoHeadset::new_err(message),
        LinkError::SeveralHeadsets(_) => SeveralHeadsets::new_err(message),
        LinkError::NotReady(_) => NotReady::new_err(message),
        LinkError::OpenError(_) => OpenError::new_err(message),
        LinkError::NoData => NoData::new_err(message),
        LinkError::Disconnected(_) => Disconnected::new_err(message),
        LinkError::Closed(_) => Error::new_err(message),
    }
}

fn read_error(e: ReadError) -> PyErr {
    match e {
        ReadError::Io(e) => PyErr::from(e),
        ReadError::Missing(_) => PyFileNotFoundError::new_err(e.to_string()),
        ReadError::BadMeta(_) => PyOSError::new_err(e.to_string()),
    }
}

fn closed(what: &str) -> PyErr {
    Error::new_err(format!("the {what} is closed"))
}

/// A marker saved with a recording.
#[pyclass(frozen, name = "Marker", module = "open_eno")]
pub struct PyMarker {
    inner: Marker,
}

#[pymethods]
impl PyMarker {
    /// The text given to `Recording.mark`.
    #[getter]
    fn label(&self) -> String {
        self.inner.label.clone()
    }

    /// The sample number of the next sample the recording took when the
    /// marker was placed (lost samples count).
    #[getter]
    fn sample(&self) -> u64 {
        self.inner.sample
    }

    /// Host time (seconds since the Unix epoch) when the marker was placed.
    #[getter]
    fn unix_time(&self) -> f64 {
        self.inner.unix_time
    }

    fn __repr__(&self) -> String {
        format!(
            "Marker(label={:?}, sample={}, unix_time={})",
            self.inner.label, self.inner.sample, self.inner.unix_time
        )
    }
}

fn markers_of(markers: &[Marker]) -> Vec<PyMarker> {
    markers
        .iter()
        .map(|m| PyMarker { inner: m.clone() })
        .collect()
}

/// An array of shape (rows, 4) holding `rows`.
fn matrix<'py>(py: Python<'py>, rows: Vec<[f64; 4]>) -> PyResult<Bound<'py, PyArray2<f64>>> {
    let n = rows.len();
    let flat: Vec<f64> = rows.into_iter().flatten().collect();
    let array = Array2::from_shape_vec((n, 4), flat)
        .map_err(|e| PyValueError::new_err(format!("samples do not fit an array: {e}")))?;
    Ok(array.into_pyarray(py))
}

/// A run of consecutive samples.
#[pyclass(frozen, name = "Chunk", module = "open_eno")]
pub struct PyChunk {
    index: u64,
    first_sample: u64,
    samples: usize,
    time: f64,
    lost: u64,
    data: Py<PyArray2<f64>>,
}

impl PyChunk {
    fn new(py: Python<'_>, chunk: Chunk) -> PyResult<PyChunk> {
        let samples = chunk.data.len();
        Ok(PyChunk {
            index: chunk.index,
            first_sample: chunk.first_sample,
            samples,
            time: chunk.time,
            lost: chunk.lost,
            data: matrix(py, chunk.data)?.unbind(),
        })
    }
}

#[pymethods]
impl PyChunk {
    /// Number of chunks made before this one on its stream. Chunks dropped
    /// because the consumer fell behind show as jumps in the index.
    #[getter]
    fn index(&self) -> u64 {
        self.index
    }

    /// Sample number of row 0 (0 is the first sample of the connection).
    #[getter]
    fn first_sample(&self) -> u64 {
        self.first_sample
    }

    /// Number of rows in `data`.
    #[getter]
    fn samples(&self) -> usize {
        self.samples
    }

    /// Host time (seconds since the Unix epoch) of row 0.
    #[getter]
    fn time(&self) -> f64 {
        self.time
    }

    /// Samples lost immediately before the first row or inside the chunk.
    #[getter]
    fn lost(&self) -> u64 {
        self.lost
    }

    /// Microvolts, float64, C-contiguous, shape `(samples, 4)`; columns are in
    /// the order of `CHANNELS`.
    #[getter]
    fn data<'py>(&self, py: Python<'py>) -> Bound<'py, PyArray2<f64>> {
        self.data.bind(py).clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "Chunk(index={}, first_sample={}, samples={}, lost={})",
            self.index, self.first_sample, self.samples, self.lost
        )
    }
}

/// What a closed-or-refused `Headset.record` call found.
enum RecordFailure {
    Closed,
    Exists(String),
    Link(LinkError),
}

/// An open connection to a headset. Use `connect` to make one.
#[pyclass(frozen, name = "Headset", module = "open_eno")]
pub struct PyHeadset {
    inner: Mutex<Option<Headset>>,
    port: Option<String>,
}

impl PyHeadset {
    /// Close the headset (if open) with the interpreter released.
    fn shut(&self, py: Python<'_>) -> Result<(), LinkError> {
        py.detach(|| {
            // Taken first, so the lock is released before the close runs:
            // other threads can read `sample_index` or `repr` meanwhile.
            let taken = lock(&self.inner).take();
            match taken {
                Some(headset) => headset.close(),
                None => Ok(()),
            }
        })
    }
}

#[pymethods]
impl PyHeadset {
    /// Names of the four channels, in the order of the columns of `Chunk.data`.
    #[getter]
    fn channel_names(&self) -> Vec<String> {
        CHANNELS.iter().map(|c| c.to_string()).collect()
    }

    /// Samples per second.
    #[getter]
    fn sample_rate(&self) -> f64 {
        SAMPLE_RATE
    }

    /// The port given to `connect`; `None` for a direct connection.
    #[getter]
    fn port(&self) -> Option<String> {
        self.port.clone()
    }

    /// Index of the next sample: samples received plus samples lost. Raises
    /// `Error` once the headset is closed.
    #[getter]
    fn sample_index(&self) -> PyResult<u64> {
        match lock(&self.inner).as_ref() {
            Some(headset) => Ok(headset.sample_index()),
            None => Err(closed("headset")),
        }
    }

    /// A new iterator over chunks as they arrive, with its own queue of up to
    /// `maxsize` chunks. A chunk that finds the queue full is dropped for this
    /// stream only (recordings are not affected) and shows as a jump in
    /// `Chunk.index`. The first stream of a connection begins with the chunks
    /// made before it was opened (up to 60 seconds of them, as many as
    /// `maxsize` holds), so it starts at sample 0; later streams begin with
    /// the next chunk made. Each wait for data lasts at most 100 ms between checks
    /// for Ctrl-C. When the link drops, `next()` raises `Disconnected` once;
    /// after `close()` the iterator ends.
    #[pyo3(signature = (maxsize = 100))]
    fn stream(&self, maxsize: usize) -> PyResult<PyStream> {
        if maxsize == 0 {
            return Err(PyValueError::new_err("maxsize must be at least 1"));
        }
        match lock(&self.inner).as_ref() {
            Some(headset) => Ok(PyStream {
                inner: Mutex::new(headset.stream(maxsize)),
            }),
            None => Err(closed("headset")),
        }
    }

    /// Start recording into `directory` (created if needed). Raises
    /// `FileExistsError`, changing nothing, if it already holds a recording.
    ///
    /// The recording is written from the raw bytes, so it does not depend on
    /// anyone iterating a stream. The first recording opened within 60
    /// seconds of connecting holds the stream from its first byte. Use it as a
    /// context manager or call `close()`.
    #[pyo3(signature = (directory, participant = None))]
    fn record(
        &self,
        py: Python<'_>,
        directory: PathBuf,
        participant: Option<String>,
    ) -> PyResult<PyRecording> {
        let opened = py.detach(|| {
            let guard = lock(&self.inner);
            let headset = guard.as_ref().ok_or(RecordFailure::Closed)?;
            if let Some(file) = existing_file(&directory) {
                return Err(RecordFailure::Exists(format!(
                    "{} already exists",
                    file.display()
                )));
            }
            headset
                .record(&directory, participant.as_deref())
                .map_err(RecordFailure::Link)
        });
        match opened {
            Ok(handle) => Ok(PyRecording {
                inner: Mutex::new(Some(handle)),
                directory,
            }),
            Err(RecordFailure::Closed) => Err(closed("headset")),
            Err(RecordFailure::Exists(message)) => Err(PyFileExistsError::new_err(message)),
            Err(RecordFailure::Link(LinkError::OpenError(message))) => {
                Err(PyOSError::new_err(message))
            }
            Err(RecordFailure::Link(e)) => Err(link_error(e)),
        }
    }

    /// Stop the reader thread, close open recordings and close the port.
    /// Closing again does nothing.
    fn close(&self, py: Python<'_>) -> PyResult<()> {
        self.shut(py).map_err(link_error)
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    #[pyo3(signature = (*_args))]
    fn __exit__(&self, py: Python<'_>, _args: &Bound<'_, pyo3::types::PyTuple>) -> PyResult<bool> {
        self.close(py)?;
        Ok(false)
    }

    fn __repr__(&self) -> String {
        let state = if lock(&self.inner).is_some() {
            "open"
        } else {
            "closed"
        };
        match &self.port {
            Some(port) => format!("Headset(port={port:?}, {state})"),
            None => format!("Headset(port=None, {state})"),
        }
    }
}

impl Drop for PyHeadset {
    fn drop(&mut self) {
        // Not closed explicitly: stop the reader thread and release the port
        // anyway, with the interpreter released while the thread is joined.
        let headset = self
            .inner
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(headset) = headset {
            Python::attach(|py| py.detach(move || drop(headset)));
        }
    }
}

/// The first file of a recording that `directory` already holds.
fn existing_file(directory: &Path) -> Option<PathBuf> {
    FILES
        .iter()
        .map(|name| directory.join(name))
        .find(|path| path.symlink_metadata().is_ok())
}

/// Iterator returned by `Headset.stream()`.
#[pyclass(frozen, name = "Stream", module = "open_eno")]
pub struct PyStream {
    inner: Mutex<Stream>,
}

#[pymethods]
impl PyStream {
    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __next__(&self, py: Python<'_>) -> PyResult<Option<PyChunk>> {
        loop {
            match py.detach(|| lock(&self.inner).next_timeout(POLL)) {
                Wait::Item(Ok(chunk)) => return PyChunk::new(py, chunk).map(Some),
                Wait::Item(Err(e)) => return Err(link_error(e)),
                Wait::TimedOut => py.check_signals()?,
                Wait::End => return Ok(None),
            }
        }
    }
}

/// A recording in progress. Returned by `Headset.record()`.
#[pyclass(frozen, name = "Recording", module = "open_eno")]
pub struct PyRecording {
    inner: Mutex<Option<RecordingHandle>>,
    directory: PathBuf,
}

#[pymethods]
impl PyRecording {
    /// The recording folder.
    #[getter]
    fn directory(&self) -> PathBuf {
        self.directory.clone()
    }

    /// Place a marker at the next sample of the recording and return that
    /// sample number. Raises `Disconnected` if the link dropped (the recording
    /// ended then), and `Error` once the recording is closed. A marker that
    /// raises is not saved.
    fn mark(&self, py: Python<'_>, label: &str) -> PyResult<u64> {
        // The reader thread holds the recording while it writes the files, so
        // wait for it with the interpreter released.
        match py.detach(|| lock(&self.inner).as_ref().map(|handle| handle.mark(label))) {
            Some(Ok(sample)) => Ok(sample),
            Some(Err(e)) => Err(link_error(e)),
            None => Err(closed("recording")),
        }
    }

    /// True once the recording takes no more data: after `close()`, after the
    /// headset was closed, or after the link dropped.
    #[getter]
    fn closed(&self, py: Python<'_>) -> bool {
        py.detach(|| {
            lock(&self.inner)
                .as_ref()
                .is_none_or(RecordingHandle::is_closed)
        })
    }

    /// Stop recording and complete the files. Raises `OSError` if any write
    /// failed or `recording.bdf` was not written (the other files are
    /// complete then), and `Disconnected` if the recording had already been
    /// ended by a link drop (its files are complete and closed all the same).
    /// Closing again does nothing.
    fn close(&self, py: Python<'_>) -> PyResult<()> {
        self.finish(py, true)
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    /// Leaving the `with` block closes the recording as `close()` does. If
    /// the block is already raising an exception, a link drop is not raised
    /// over it.
    #[pyo3(signature = (exc_type, _exc, _tb))]
    fn __exit__(
        &self,
        py: Python<'_>,
        exc_type: &Bound<'_, PyAny>,
        _exc: &Bound<'_, PyAny>,
        _tb: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        self.finish(py, exc_type.is_none())?;
        Ok(false)
    }

    fn __repr__(&self) -> String {
        let state = if lock(&self.inner).is_some() {
            "open"
        } else {
            "closed"
        };
        format!("Recording({:?}, {state})", self.directory)
    }
}

impl PyRecording {
    /// Close the recording (if open); with `report_drop`, raise
    /// `Disconnected` if a link drop had ended it.
    fn finish(&self, py: Python<'_>, report_drop: bool) -> PyResult<()> {
        // Taken with the interpreter released: `mark` may hold the lock while
        // the reader thread finishes a write.
        let closed = py.detach(|| {
            let handle = lock(&self.inner).take();
            handle.map(|handle| {
                let failure = handle.link_failure();
                (handle.close(), failure)
            })
        });
        match closed {
            Some((Err(e), _)) => Err(PyOSError::new_err(format!(
                "recording in {}: {e}",
                self.directory.display()
            ))),
            Some((Ok(_), Some(failure))) if report_drop => Err(Disconnected::new_err(format!(
                "{failure}; the recording in {} ended then, and its files are complete",
                self.directory.display()
            ))),
            _ => Ok(()),
        }
    }
}

impl Drop for PyRecording {
    fn drop(&mut self) {
        // Not closed explicitly: complete the files anyway, with the
        // interpreter released. An error here cannot be raised; `close()` is
        // the way to see it.
        let handle = self
            .inner
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(handle) = handle {
            Python::attach(|py| py.detach(move || drop(handle)));
        }
    }
}

/// The metadata of a recording as a dict.
fn meta_dict<'py>(py: Python<'py>, meta: &crate::record::Meta) -> PyResult<Bound<'py, PyAny>> {
    let text = serde_json::to_string(meta)
        .map_err(|e| PyValueError::new_err(format!("metadata cannot be shown: {e}")))?;
    py.import("json")?.call_method1("loads", (text,))
}

/// A saved recording, iterated as chunks. Returned by `replay()`.
#[pyclass(frozen, name = "Replay", module = "open_eno")]
pub struct PyReplay {
    inner: Mutex<Replay>,
    markers: Vec<Marker>,
    meta: crate::record::Meta,
}

#[pymethods]
impl PyReplay {
    /// The markers of the recording.
    #[getter]
    fn markers(&self) -> Vec<PyMarker> {
        markers_of(&self.markers)
    }

    /// The contents of `meta.json` as a dict.
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        meta_dict(py, &self.meta)
    }

    fn __iter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __next__(&self, py: Python<'_>) -> PyResult<Option<PyChunk>> {
        py.check_signals()?;
        // With `realtime` this sleeps until the chunk is due.
        let next = py.detach(|| {
            let mut replay = lock(&self.inner);
            match replay.next() {
                Some(chunk) => Ok(Some(chunk)),
                None => match replay.read_error() {
                    Some(e) => Err(format!("reading raw.bin failed: {e}")),
                    None => Ok(None),
                },
            }
        });
        match next {
            Ok(Some(chunk)) => PyChunk::new(py, chunk).map(Some),
            Ok(None) => Ok(None),
            Err(message) => Err(PyOSError::new_err(message)),
        }
    }
}

/// A recording read whole by `read_recording`.
#[pyclass(frozen, name = "RecordingData", module = "open_eno")]
pub struct PyRecordingData {
    data: Py<PyArray2<f64>>,
    markers: Vec<Marker>,
    meta: crate::record::Meta,
    lost: Vec<(u64, u64)>,
}

#[pymethods]
impl PyRecordingData {
    /// Microvolts, float64, shape `(n, 4)`: one row per sample received.
    #[getter]
    fn data<'py>(&self, py: Python<'py>) -> Bound<'py, PyArray2<f64>> {
        self.data.bind(py).clone()
    }

    /// The markers of the recording, as `Marker` objects.
    #[getter]
    fn markers(&self) -> Vec<PyMarker> {
        markers_of(&self.markers)
    }

    /// The contents of `meta.json` as a dict.
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        meta_dict(py, &self.meta)
    }

    /// Lost samples as a list of `(sample, count)`.
    #[getter]
    fn lost(&self) -> Vec<(u64, u64)> {
        self.lost.clone()
    }

    fn __repr__(&self, py: Python<'_>) -> String {
        format!(
            "RecordingData(samples={}, markers={}, lost_runs={})",
            self.data.bind(py).shape()[0],
            self.markers.len(),
            self.lost.len()
        )
    }
}

/// A paired headset found by `find_headsets`.
#[pyclass(frozen, name = "HeadsetInfo", module = "open_eno")]
pub struct PyHeadsetInfo {
    name: String,
    address: String,
    connected: bool,
}

#[pymethods]
impl PyHeadsetInfo {
    /// The name the headset is paired under.
    #[getter]
    fn name(&self) -> String {
        self.name.clone()
    }

    /// Its Bluetooth address, six lowercase hex pairs separated by `-`.
    #[getter]
    fn address(&self) -> String {
        self.address.clone()
    }

    /// Whether the computer currently has a Bluetooth connection to it.
    #[getter]
    fn connected(&self) -> bool {
        self.connected
    }

    fn __repr__(&self) -> String {
        format!(
            "HeadsetInfo(name={:?}, address={:?}, connected={})",
            self.name,
            self.address,
            if self.connected { "True" } else { "False" }
        )
    }
}

/// The paired headsets. macOS only; an empty list elsewhere.
#[pyfunction]
fn find_headsets(py: Python<'_>) -> PyResult<Vec<PyHeadsetInfo>> {
    #[cfg(target_os = "macos")]
    {
        let found = py
            .detach(crate::transport::find_headsets)
            .map_err(link_error)?;
        Ok(found
            .into_iter()
            .map(|info| PyHeadsetInfo {
                name: info.name,
                address: info.address,
                connected: info.connected,
            })
            .collect())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = py;
        Ok(Vec::new())
    }
}

/// Open the headset: write the start byte and wait for the first sample (at
/// most 5 seconds).
///
/// With `port`, the headset is opened on that serial port. Without it, on
/// macOS, the paired headset is opened directly (`address` picks one when
/// several are paired); on other platforms that raises `OpenError`. Giving
/// both raises `ValueError`; a malformed `address` raises `OpenError`.
///
/// Raises `NotReady` if the headset answers as in pairing mode, `NoData` if
/// nothing arrives, `NoHeadset` if no paired headset is found, `SeveralHeadsets`
/// if several are paired and not exactly one is connected, and `OpenError` if
/// the link cannot be opened.
#[pyfunction]
#[pyo3(signature = (port = None, *, address = None))]
fn connect(py: Python<'_>, port: Option<String>, address: Option<String>) -> PyResult<PyHeadset> {
    if port.is_some() && address.is_some() {
        return Err(PyValueError::new_err(
            "give a serial port or a Bluetooth address, not both",
        ));
    }
    let address = address
        .map(|a| normalize_address(&a))
        .transpose()
        .map_err(link_error)?;
    let headset = py
        .detach(|| match &port {
            Some(port) => {
                let transport = SerialTransport::open(port)?;
                Headset::start(Box::new(transport))
            }
            None => Headset::connect(address.as_deref()),
        })
        .map_err(link_error)?;
    Ok(PyHeadset {
        inner: Mutex::new(Some(headset)),
        port,
    })
}

/// Open the recording in `directory` as chunks of 25 samples; the last chunk
/// can be shorter. With `realtime`, each chunk is released when it is due.
#[pyfunction]
#[pyo3(signature = (directory, realtime = false))]
fn replay(py: Python<'_>, directory: PathBuf, realtime: bool) -> PyResult<PyReplay> {
    let replay = py
        .detach(|| crate::replay::replay(&directory, realtime, SAMPLES_PER_CHUNK))
        .map_err(read_error)?;
    Ok(PyReplay {
        markers: replay.markers().to_vec(),
        meta: replay.meta().clone(),
        inner: Mutex::new(replay),
    })
}

/// Read the whole recording in `directory`.
#[pyfunction]
fn read_recording(py: Python<'_>, directory: PathBuf) -> PyResult<PyRecordingData> {
    let recording = py
        .detach(|| crate::replay::read_recording(&directory))
        .map_err(read_error)?;
    Ok(PyRecordingData {
        data: matrix(py, recording.data)?.unbind(),
        markers: recording.markers,
        meta: recording.meta,
        lost: recording.lost_runs,
    })
}

/// Compiled part of open_eno; use the `open_eno` package.
#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("CHANNELS", CHANNELS.to_vec())?;
    m.add("SAMPLE_RATE", SAMPLE_RATE)?;
    m.add("Error", py.get_type::<Error>())?;
    m.add("NoHeadset", py.get_type::<NoHeadset>())?;
    m.add("SeveralHeadsets", py.get_type::<SeveralHeadsets>())?;
    m.add("NotReady", py.get_type::<NotReady>())?;
    m.add("OpenError", py.get_type::<OpenError>())?;
    m.add("NoData", py.get_type::<NoData>())?;
    m.add("Disconnected", py.get_type::<Disconnected>())?;
    m.add_class::<PyMarker>()?;
    m.add_class::<PyChunk>()?;
    m.add_class::<PyHeadset>()?;
    m.add_class::<PyHeadsetInfo>()?;
    m.add_class::<PyStream>()?;
    m.add_class::<PyRecording>()?;
    m.add_class::<PyReplay>()?;
    m.add_class::<PyRecordingData>()?;
    m.add_function(wrap_pyfunction!(connect, m)?)?;
    m.add_function(wrap_pyfunction!(find_headsets, m)?)?;
    m.add_function(wrap_pyfunction!(replay, m)?)?;
    m.add_function(wrap_pyfunction!(read_recording, m)?)?;
    Ok(())
}
