//! A recording folder, written from the raw byte stream.
//!
//! The folder holds `raw.bin` (every byte passed to [`RecordingWriter::write`],
//! exactly as received), `meta.json` ([`Meta`]), `markers.jsonl` (one
//! [`Marker`] per line), `clock.jsonl` (about one `{"sample", "unix_time"}`
//! line a second) and `recording.bdf`, the BDF+ export that `close` derives from
//! the other files ([`crate::bdf`]); a recording with no samples has none.
//! `raw.bin` with `meta.json` is the source of truth; the rest is derived.
//!
//! `raw.bin`, `markers.jsonl` and `clock.jsonl` are written on every call, so a
//! crash loses at most the call in progress. `meta.json` says
//! `"finished": false` from the start and is rewritten by
//! [`RecordingWriter::close`]. A folder that already holds any of the five
//! files is refused with [`io::ErrorKind::AlreadyExists`], and nothing in it
//! is changed.
//!
//! The writing methods return no error: the first I/O error is kept, later
//! writes are skipped, and `close` returns it.
//!
//! Sample numbers are in the recording's own frame: sample 0 is the first
//! sample the decoder emits from `raw.bin`, the same index
//! [`crate::replay`] gives; lost samples count.

use crate::bdf::write_bdf_into;
use crate::packet::{Decoder, Event, CHANNELS, MICROVOLTS_PER_COUNT, SAMPLE_RATE};
use crate::replay::{read_recording, ReadError};
use crate::timing::ClockModel;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Every file a recording folder can hold.
pub const FILES: [&str; 5] = [
    "raw.bin",
    "meta.json",
    "markers.jsonl",
    "clock.jsonl",
    "recording.bdf",
];

/// Value of [`Meta::format`].
pub const FORMAT: &str = "open-eno-recording";

/// The contents of `meta.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub format: String,
    pub version: u32,
    pub device: String,
    pub sample_rate: f64,
    pub channels: Vec<String>,
    pub microvolts_per_count: f64,
    pub participant: Option<String>,
    /// Seconds since the Unix epoch at the start of the recording.
    pub started_unix: f64,
    /// False until `close` has run; a recording that was never closed keeps
    /// `false` and its `samples` and `lost` are those of the start (0).
    pub finished: bool,
    /// Sample positions: the index the next sample would get, so lost
    /// samples are counted. Samples received is `samples - lost`.
    pub samples: u64,
    /// Samples lost, from counter gaps.
    pub lost: u64,
    pub library_version: String,
}

impl Meta {
    fn new(participant: Option<&str>, started_unix: f64) -> Meta {
        Meta {
            format: FORMAT.to_string(),
            version: 1,
            device: "enophone".to_string(),
            sample_rate: SAMPLE_RATE,
            channels: CHANNELS.iter().map(|c| c.to_string()).collect(),
            microvolts_per_count: MICROVOLTS_PER_COUNT,
            participant: participant.map(str::to_string),
            started_unix,
            finished: false,
            samples: 0,
            lost: 0,
            library_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

/// A line of `markers.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub label: String,
    /// Index the next sample had when the marker was placed (0 is the first
    /// sample of the recording; lost samples count). A marker placed with
    /// [`RecordingWriter::mark_at_start`] has 0 whenever it was placed.
    pub sample: u64,
    /// Host time (seconds since the Unix epoch) when it was placed.
    pub unix_time: f64,
}

/// A line of `clock.jsonl`: the clock model's host time of one sample.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClockPoint {
    pub sample: u64,
    pub unix_time: f64,
}

/// The error of [`RecordingWriter::close`] when the recording's folder is no
/// longer the folder the recording was begun in: it was moved, removed, or
/// replaced by another folder or by a link. Nothing was written. It is the
/// payload of the [`io::Error`]; see [`folder_changed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderChanged;

impl std::fmt::Display for FolderChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the recording's folder is no longer the folder the recording was begun in; \
             the recording was left unclosed"
        )
    }
}

impl std::error::Error for FolderChanged {}

/// True if `error` is [`FolderChanged`].
pub fn folder_changed(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.downcast_ref::<FolderChanged>().is_some())
}

/// Which folder a path names. On Unix its device and file numbers; elsewhere
/// only that it is a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity {
    #[cfg(unix)]
    numbers: (u64, u64),
}

/// The identity of `dir`, if it is a folder itself and not a link to one.
fn identity(dir: &Path) -> io::Result<Option<Identity>> {
    let meta = dir.symlink_metadata()?;
    if !meta.file_type().is_dir() {
        return Ok(None);
    }
    #[cfg(unix)]
    let identity = {
        use std::os::unix::fs::MetadataExt;
        Identity {
            numbers: (meta.dev(), meta.ino()),
        }
    };
    #[cfg(not(unix))]
    let identity = Identity {};
    Ok(Some(identity))
}

/// Write the file `name` of `dir` whole: under `<name>.tmp`, made new after
/// anything left under that name is removed, then renamed. Neither name is
/// followed if it is a link: a link there is removed or replaced itself.
fn replace_file(
    dir: &Path,
    name: &str,
    write: impl FnOnce(&mut dyn FnMut() -> io::Result<File>) -> io::Result<()>,
) -> io::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut made = false;
    let result = write(&mut || {
        let file = create_new(&tmp)?;
        made = true;
        Ok(file)
    })
    .and_then(|()| fs::rename(&tmp, dir.join(name)));
    if result.is_err() && made {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_meta(dir: &Path, meta: &Meta) -> io::Result<()> {
    let text = serde_json::to_vec_pretty(meta).map_err(io::Error::other)?;
    replace_file(dir, "meta.json", |open| open()?.write_all(&text))
}

/// Create `path`, failing if anything has the name (a link included, which
/// is not followed).
fn create_new(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    // Creating new already refuses a link under the name; said outright too
    // where the flag's value is known.
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        const O_NOFOLLOW: i32 = 0x0100;
        options.custom_flags(O_NOFOLLOW);
    }
    options.open(path)
}

/// Writes a recording folder from the bytes of a live stream.
pub struct RecordingWriter {
    dir: PathBuf,
    /// The folder `dir` named when the recording was begun.
    identity: Identity,
    meta: Meta,
    raw: File,
    markers: File,
    clock_file: File,
    decoder: Decoder,
    clock: ClockModel,
    /// Samples received so far (lost ones not counted).
    received: u64,
    /// Host time of the last write, for the samples `close` releases.
    last_received: f64,
    /// Sample of the next periodic clock line; `None` before the first.
    next_clock_line: Option<u64>,
    last_clock_line: Option<(u64, f64)>,
    error: Option<io::Error>,
}

impl RecordingWriter {
    /// Create `dir` (and parents) and the recording's files in it. Fails with
    /// [`io::ErrorKind::AlreadyExists`], changing nothing, if `dir` already
    /// holds any of [`FILES`].
    pub fn create(
        dir: &Path,
        participant: Option<&str>,
        started_unix: f64,
    ) -> io::Result<RecordingWriter> {
        fs::create_dir_all(dir)?;
        let Some(identity) = identity(dir)? else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the recording folder is a link or not a folder; a recording is made in a folder itself",
            ));
        };
        for name in FILES {
            let path = dir.join(name);
            if path.symlink_metadata().is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} already exists", path.display()),
                ));
            }
        }
        // `raw.bin` first, with create_new: of two writers started at once in
        // one folder only one gets past this line.
        let raw = create_new(&dir.join("raw.bin"))?;
        let markers = create_new(&dir.join("markers.jsonl"))?;
        let clock_file = create_new(&dir.join("clock.jsonl"))?;
        let meta = Meta::new(participant, started_unix);
        write_meta(dir, &meta)?;
        Ok(RecordingWriter {
            dir: dir.to_path_buf(),
            identity,
            meta,
            raw,
            markers,
            clock_file,
            decoder: Decoder::new(),
            clock: ClockModel::new(),
            received: 0,
            last_received: f64::NAN,
            next_clock_line: None,
            last_clock_line: None,
            error: None,
        })
    }

    /// The first error from any write so far.
    pub fn error(&self) -> Option<&io::Error> {
        self.error.as_ref()
    }

    fn keep(&mut self, result: io::Result<()>) {
        if let Err(e) = result {
            if self.error.is_none() {
                self.error = Some(e);
            }
        }
    }

    /// Save `bytes`, read at host time `received_at` (seconds since the Unix
    /// epoch), exactly as received, and keep count of the samples in them.
    pub fn write(&mut self, bytes: &[u8], received_at: f64) {
        if self.error.is_none() {
            let r = self.raw.write_all(bytes);
            self.keep(r);
        }
        self.last_received = received_at;
        let events = self.decoder.push(bytes);
        self.take(&events, received_at);
    }

    /// Count the samples of `events`, read at `received_at`, and write the
    /// clock lines they complete.
    fn take(&mut self, events: &[Event], received_at: f64) {
        // Every sample of the read is observed before any time is taken.
        for event in events {
            if let Event::Sample(s) = event {
                self.clock.observe(s.index, received_at);
                self.received += 1;
            }
        }
        if events.is_empty() || !received_at.is_finite() {
            return;
        }
        let end = self.decoder.samples();
        let step = SAMPLE_RATE as u64;
        let mut next = match self.next_clock_line {
            Some(next) => next,
            None => {
                self.write_clock(0);
                step
            }
        };
        while next < end {
            self.write_clock(next);
            next += step;
        }
        self.next_clock_line = Some(next);
    }

    fn write_clock(&mut self, sample: u64) {
        // Never earlier than the line before.
        let floor = self.last_clock_line.map_or(f64::NEG_INFINITY, |(_, t)| t);
        let unix_time = self.clock.time_of(sample).max(floor);
        self.last_clock_line = Some((sample, unix_time));
        if self.error.is_none() {
            let line = ClockPoint { sample, unix_time };
            let r = serde_json::to_string(&line)
                .map_err(io::Error::other)
                .and_then(|text| writeln!(self.clock_file, "{text}"));
            self.keep(r);
        }
    }

    /// Place a marker at the next sample index, seen at host time
    /// `unix_time`; returns that sample number. Packets the decoder still
    /// holds back at the start of a recording that began part-way through the
    /// stream count (see [`Decoder::samples`]).
    pub fn mark(&mut self, label: &str, unix_time: f64) -> u64 {
        let sample = self.decoder.samples();
        if self.error.is_none() {
            let marker = Marker {
                label: label.to_string(),
                sample,
                unix_time,
            };
            let r = serde_json::to_string(&marker)
                .map_err(io::Error::other)
                .and_then(|text| writeln!(self.markers, "{text}"));
            self.keep(r);
        }
        sample
    }

    /// Place a marker at sample 0, seen at host time `unix_time`: for
    /// something that held from the recording's first sample and is written
    /// down later (for example the task that was already running when a
    /// recording began). The line is added to `markers.jsonl` after the
    /// markers placed before it, so the file is then not in order of sample.
    pub fn mark_at_start(&mut self, label: &str, unix_time: f64) {
        if self.error.is_none() {
            let marker = Marker {
                label: label.to_string(),
                sample: 0,
                unix_time,
            };
            let r = serde_json::to_string(&marker)
                .map_err(io::Error::other)
                .and_then(|text| writeln!(self.markers, "{text}"));
            self.keep(r);
        }
    }

    /// Fails with [`FolderChanged`] unless the recording's path still names
    /// the folder the recording was begun in (a folder itself, not a link; on
    /// Unix the same device and file numbers).
    fn check_folder(&self) -> io::Result<()> {
        match identity(&self.dir) {
            Ok(Some(found)) if found == self.identity => Ok(()),
            _ => Err(io::Error::other(FolderChanged)),
        }
    }

    /// Write the last clock line, rewrite `meta.json` with `finished: true`,
    /// write `recording.bdf` (not for a recording with no samples) and return the
    /// metadata. If the export fails the
    /// other files stay as written and the error is returned. A write error from earlier calls is returned first, before
    /// anything else is written.
    ///
    /// `meta.json` and `recording.bdf` are written by the folder's path, so the
    /// folder is looked at first: if the path no longer names the folder the
    /// recording was begun in, neither is written and the error is
    /// [`FolderChanged`] (see [`folder_changed`]); the folder the recording was
    /// begun in then holds a recording that was never closed.
    pub fn close(mut self) -> io::Result<Meta> {
        // A recording that started part-way through the stream and ended
        // within its first second still has its packets held back: they are
        // samples too.
        let events = self.decoder.finish();
        self.take(&events, self.last_received);
        let end = self.decoder.samples();
        if self.received > 0 && self.last_clock_line.is_some_and(|(last, _)| last < end) {
            self.write_clock(end);
        }
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        self.check_folder()?;
        self.meta.finished = true;
        self.meta.samples = end;
        self.meta.lost = self.decoder.lost();
        write_meta(&self.dir, &self.meta)?;
        // A recording without samples has nothing to export.
        if end > 0 {
            self.check_folder()?;
            self.export_bdf()?;
        }
        Ok(self.meta)
    }

    /// Write `recording.bdf` from the files already on disk. It is written
    /// under another name and renamed, so a failure leaves no partial
    /// `recording.bdf` and touches none of the other files.
    fn export_bdf(&self) -> io::Result<()> {
        let rec = read_recording(&self.dir).map_err(|e| match e {
            ReadError::Io(e) => e,
            other => io::Error::other(other),
        })?;
        replace_file(&self.dir, "recording.bdf", |open| {
            write_bdf_into(&rec, open)
        })
    }
}
