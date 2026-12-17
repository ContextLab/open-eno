//! A recording folder, written from the raw byte stream.
//!
//! The folder holds `raw.bin` (every byte passed to [`RecordingWriter::write`],
//! exactly as received), `meta.json` ([`Meta`]), `markers.jsonl` (one
//! [`Marker`] per line), `clock.jsonl` (about one `{"sample", "unix_time"}`
//! line a second, only for samples that arrived) and `recording.bdf`, the BDF+ export that `close` derives from
//! the other files ([`crate::bdf`]); a recording with no samples has none,
//! nor has one with more lost samples than the export allows
//! ([`crate::bdf::TooManyLost`]).
//! A closed recording without the export gives the reason in `meta.json`
//! ([`Meta::bdf_not_written`]).
//! `raw.bin` with `meta.json` is the source of truth; the rest is derived.
//!
//! `raw.bin`, `markers.jsonl` and `clock.jsonl` are written on every call, so a
//! crash loses at most the call in progress. `meta.json` says
//! `"finished": false` from the start and is rewritten by
//! [`RecordingWriter::close`]; it and `recording.bdf` are written under a
//! temporary name (`<name>.tmp`, or `<name>.1.tmp` and so on when a directory
//! is in the way), created new and renamed, so never through a symbolic
//! link. A folder that already holds any of the five
//! files is refused with [`io::ErrorKind::AlreadyExists`], and nothing in it
//! is changed.
//!
//! The writing methods return no error: the first I/O error is kept, later
//! writes are skipped, and `close` returns it.
//!
//! Sample numbers are in the recording's own frame: sample 0 is the first
//! sample the decoder emits from `raw.bin`, the same index
//! [`crate::replay`] gives; lost samples count.

use crate::bdf::write_bdf_to;
use crate::packet::{Decoder, Event, CHANNELS, MICROVOLTS_PER_COUNT, SAMPLE_RATE};
use crate::replay::{read_recording, ReadError};
use crate::timing::ClockModel;
use crate::whole::{create_new, write_whole};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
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

/// [`Meta::bdf_not_written`] of a recording that was closed with no samples.
pub const NO_SAMPLES: &str = "the recording has no samples";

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
    /// Why the folder has no `recording.bdf`, set by `close`: the text of the
    /// error `close` returned for the export, or that the recording has no
    /// samples. `None` when the file was written, in a recording that was
    /// never closed, and in one written before this field existed.
    #[serde(default)]
    pub bdf_not_written: Option<String>,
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
            bdf_not_written: None,
        }
    }
}

/// A line of `markers.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub label: String,
    /// Index the next sample had when the marker was placed (0 is the first
    /// sample of the recording; lost samples count).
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

fn write_meta(dir: &Path, meta: &Meta) -> io::Result<()> {
    let text = serde_json::to_vec_pretty(meta).map_err(io::Error::other)?;
    write_whole(&dir.join("meta.json"), |mut file| file.write_all(&text))
}

/// Writes a recording folder from the bytes of a live stream.
pub struct RecordingWriter {
    dir: PathBuf,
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
        // A line at the first sample and then at every `step`-th position.
        // Only a sample that arrived gets a line: when the position a line
        // is due at was lost, the line goes to the next sample received, and
        // the ones after it stay on the multiples of `step`. So the lines
        // number at most one for each sample received, whatever the packet
        // counters say was lost in between.
        let step = SAMPLE_RATE as u64;
        let mut next = self.next_clock_line.unwrap_or(0);
        for event in events {
            if let Event::Sample(s) = event {
                if s.index >= next {
                    self.write_clock(s.index);
                    next = (s.index / step + 1) * step;
                }
            }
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

    /// Write the last clock line, rewrite `meta.json` with `finished: true`,
    /// write `recording.bdf` (not for a recording with no samples) and return
    /// the metadata.
    ///
    /// If the export fails, or is refused because the recording counts more
    /// lost samples than an export allows ([`crate::bdf::TooManyLost`]), the
    /// recording is closed all the same: the other files stay as written,
    /// `meta.json` has `finished: true` and the error's text in
    /// `bdf_not_written` ([`Meta::bdf_not_written`]), and the error is
    /// returned. A write error from earlier calls is returned first, before
    /// anything else is written.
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
        self.meta.finished = true;
        self.meta.samples = end;
        self.meta.lost = self.decoder.lost();
        // A recording without samples has nothing to export.
        self.meta.bdf_not_written = (end == 0).then(|| NO_SAMPLES.to_string());
        write_meta(&self.dir, &self.meta)?;
        if end > 0 {
            if let Err(e) = self.export_bdf() {
                // The folder is finished without the export: say why in it.
                // The export's error is the one returned, also if this
                // second write of `meta.json` fails (the first one stands).
                self.meta.bdf_not_written = Some(e.to_string());
                let _ = write_meta(&self.dir, &self.meta);
                return Err(e);
            }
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
        write_whole(&self.dir.join("recording.bdf"), |file| {
            write_bdf_to(file, &rec)
        })
    }
}
