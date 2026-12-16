//! Reading a recording folder back (see [`crate::record`]).
//!
//! [`read_recording`] decodes `raw.bin` whole. [`replay`] gives the same
//! samples as [`Chunk`]s, optionally at the speed they were recorded. A
//! chunk's time is the host time of its first sample from `clock.jsonl`
//! (interpolated between its lines, extrapolated at 250 samples a second
//! beyond them, never decreasing); without usable lines it is
//! `started_unix + first_sample / sample_rate`.

use crate::chunk::{Chunk, Chunker};
use crate::packet::SAMPLE_RATE;
use crate::packet::{Decoder, Event};
use crate::record::{ClockPoint, Marker, Meta, FORMAT};
use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const READ_SIZE: usize = 4096;

#[derive(Debug)]
pub enum ReadError {
    /// A file the folder must hold (`meta.json`, `raw.bin`) is not there.
    Missing(PathBuf),
    /// `meta.json` or `markers.jsonl` cannot be used.
    BadMeta(String),
    Io(io::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Missing(p) => write!(f, "{} is missing", p.display()),
            ReadError::BadMeta(e) => write!(f, "bad recording metadata: {e}"),
            ReadError::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        ReadError::Io(e)
    }
}

/// A recording read back whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub meta: Meta,
    pub markers: Vec<Marker>,
    /// Microvolts, one row per sample received.
    pub data: Vec<[f64; 4]>,
    /// Lost samples as (sample index, count).
    pub lost_runs: Vec<(u64, u64)>,
}

fn open_required(path: &Path) -> Result<File, ReadError> {
    File::open(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            ReadError::Missing(path.to_path_buf())
        } else {
            ReadError::Io(e)
        }
    })
}

fn read_meta(dir: &Path) -> Result<Meta, ReadError> {
    let path = dir.join("meta.json");
    let mut bytes = Vec::new();
    open_required(&path)?.read_to_end(&mut bytes)?;
    let meta: Meta =
        serde_json::from_slice(&bytes).map_err(|e| ReadError::BadMeta(e.to_string()))?;
    if meta.format != FORMAT {
        return Err(ReadError::BadMeta(format!(
            "format is {:?}, not {FORMAT:?}",
            meta.format
        )));
    }
    if !meta.started_unix.is_finite() {
        return Err(ReadError::BadMeta("started_unix is not finite".into()));
    }
    Ok(meta)
}

fn read_markers(dir: &Path) -> Result<Vec<Marker>, ReadError> {
    let text = match fs::read_to_string(dir.join("markers.jsonl")) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| {
            serde_json::from_str(line)
                .map_err(|e| ReadError::BadMeta(format!("markers.jsonl line {}: {e}", i + 1)))
        })
        .collect()
}

/// The lines of `clock.jsonl`; none if the file is absent. Sample numbers must
/// increase and times be finite. A last line without a newline that does not
/// parse was cut short by a crash: it is left out and reported in the second
/// value. Any other bad line is an error.
fn read_clock(dir: &Path) -> Result<(Vec<ClockPoint>, Option<String>), ReadError> {
    let text = match fs::read_to_string(dir.join("clock.jsonl")) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), None)),
        Err(e) => return Err(e.into()),
    };
    let mut points: Vec<ClockPoint> = Vec::new();
    let lines = text.lines().count();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let bad = |what: &str| ReadError::BadMeta(format!("clock.jsonl line {}: {what}", i + 1));
        let point: ClockPoint = match serde_json::from_str(line) {
            Ok(p) => p,
            Err(_) if i + 1 == lines && !text.ends_with('\n') => {
                return Ok((points, Some(format!("line {}: cut short", i + 1))));
            }
            Err(e) => return Err(bad(&e.to_string())),
        };
        if !point.unix_time.is_finite() {
            return Err(bad("unix_time is not finite"));
        }
        if points.last().is_some_and(|l| point.sample <= l.sample) {
            return Err(bad("sample not after the line before"));
        }
        points.push(point);
    }
    Ok((points, None))
}

/// Host time of `sample`: interpolated between clock lines, extrapolated at
/// 250 samples a second beyond the first and last. Without lines, nominal
/// from `started_unix`.
fn time_of(points: &[ClockPoint], started_unix: f64, rate: f64, sample: u64) -> f64 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return started_unix + sample as f64 / rate;
    };
    let from = |p: &ClockPoint| p.unix_time + (sample as f64 - p.sample as f64) / SAMPLE_RATE;
    if sample <= first.sample {
        return from(first);
    }
    if sample >= last.sample {
        return from(last);
    }
    let k = points.partition_point(|p| p.sample <= sample);
    let (a, b) = (&points[k - 1], &points[k]);
    let f = (sample - a.sample) as f64 / (b.sample - a.sample) as f64;
    a.unix_time + f * (b.unix_time - a.unix_time)
}

/// Read the whole recording in `dir`.
pub fn read_recording(dir: &Path) -> Result<Recording, ReadError> {
    let meta = read_meta(dir)?;
    let markers = read_markers(dir)?;
    let mut file = open_required(&dir.join("raw.bin"))?;
    let mut decoder = Decoder::new();
    let mut data = Vec::new();
    let mut lost_runs = Vec::new();
    let mut buf = [0u8; READ_SIZE];
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        for event in decoder.push(&buf[..n]) {
            match event {
                Event::Sample(s) => data.push(s.microvolts),
                Event::Lost { at_index, count } => lost_runs.push((at_index, count)),
            }
        }
    }
    // Packets still held back at the end (a recording that started part-way
    // through the stream and is shorter than a second) are samples too.
    for event in decoder.finish() {
        match event {
            Event::Sample(s) => data.push(s.microvolts),
            Event::Lost { at_index, count } => lost_runs.push((at_index, count)),
        }
    }
    Ok(Recording {
        meta,
        markers,
        data,
        lost_runs,
    })
}

/// A recording folder read as the chunks a live stream gives.
pub struct Replay {
    file: File,
    meta: Meta,
    markers: Vec<Marker>,
    clock: Vec<ClockPoint>,
    clock_error: Option<String>,
    last_time: f64,
    read_error: Option<io::Error>,
    chunker: Chunker,
    realtime: bool,
    began: Option<Instant>,
    queue: VecDeque<Chunk>,
    done: bool,
}

/// Open the recording in `dir` as chunks of `samples_per_chunk` samples. With
/// `realtime`, each chunk is released when its last sample is due, counted
/// from the first call to `next`.
pub fn replay(dir: &Path, realtime: bool, samples_per_chunk: usize) -> Result<Replay, ReadError> {
    if samples_per_chunk == 0 {
        return Err(ReadError::BadMeta(
            "samples_per_chunk must be positive".into(),
        ));
    }
    let meta = read_meta(dir)?;
    let markers = read_markers(dir)?;
    let (clock, clock_error) = read_clock(dir)?;
    let file = open_required(&dir.join("raw.bin"))?;
    Ok(Replay {
        file,
        meta,
        markers,
        clock,
        clock_error,
        last_time: f64::NEG_INFINITY,
        read_error: None,
        chunker: Chunker::new(samples_per_chunk),
        realtime,
        began: None,
        queue: VecDeque::new(),
        done: false,
    })
}

impl Replay {
    pub fn meta(&self) -> &Meta {
        &self.meta
    }

    pub fn markers(&self) -> &[Marker] {
        &self.markers
    }

    /// The error that ended the replay early, if `raw.bin` could not be read.
    /// `None` after a clean replay: check it once the iterator has returned
    /// `None` to tell a complete recording from one cut off by a read error.
    pub fn read_error(&self) -> Option<&io::Error> {
        self.read_error.as_ref()
    }

    /// What was left out of `clock.jsonl` (for example `line 3: cut short`);
    /// `None` when the file was whole or absent.
    pub fn clock_error(&self) -> Option<&str> {
        self.clock_error.as_deref()
    }

    /// Seconds after the recording's start at which the last row of `chunk`
    /// was sampled.
    fn due(&self, chunk: &Chunk) -> f64 {
        (chunk.first_sample + chunk.data.len() as u64) as f64 / self.meta.sample_rate
    }

    fn stamp(&mut self, mut chunk: Chunk) -> Chunk {
        let t = time_of(
            &self.clock,
            self.meta.started_unix,
            self.meta.sample_rate,
            chunk.first_sample,
        );
        self.last_time = t.max(self.last_time);
        chunk.time = self.last_time;
        chunk
    }

    fn wait_until(&mut self, seconds: f64) {
        if !self.realtime {
            return;
        }
        let began = *self.began.get_or_insert_with(Instant::now);
        let Ok(offset) = Duration::try_from_secs_f64(seconds) else {
            return;
        };
        let Some(due) = began.checked_add(offset) else {
            return;
        };
        let now = Instant::now();
        if due > now {
            std::thread::sleep(due - now);
        }
    }

    /// Read the next block and queue its chunks; false at the end.
    fn refill(&mut self) -> bool {
        let mut buf = [0u8; READ_SIZE];
        let n = loop {
            match self.file.read(&mut buf) {
                Ok(n) => break n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                // The replay ends here, but not as a clean end: the error
                // stays in `read_error`.
                Err(e) => {
                    self.read_error = Some(e);
                    break 0;
                }
            }
        };
        if n == 0 {
            let rest = self.chunker.finish();
            let any = !rest.is_empty();
            self.queue.extend(rest);
            return any;
        }
        // The chunker's own times are replaced in `stamp`.
        let chunks = self.chunker.push(&buf[..n], self.meta.started_unix);
        self.queue.extend(chunks);
        true
    }
}

impl Iterator for Replay {
    type Item = Chunk;

    fn next(&mut self) -> Option<Chunk> {
        while self.queue.is_empty() && !self.done {
            if !self.refill() {
                self.done = true;
            }
        }
        let chunk = self.queue.pop_front()?;
        let due = self.due(&chunk);
        self.wait_until(due);
        Some(self.stamp(chunk))
    }
}
