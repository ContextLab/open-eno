//! Where a session's link comes from. In this stage: a recording played as if it were the
//! headset.
//!
//! [`ReplayTransport`] is a [`Transport`] that reads a recording's `raw.bin` at a chosen
//! speed, so the bytes take the path a live link's do: the library's reader thread, its
//! recorder, its chunks. It writes nothing anywhere. A [`Source`] hands out one link for each
//! part it was given, with a gap between them, and has a clock that runs at the speed.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use open_eno::error::Error;
use open_eno::headset::Headset;
use open_eno::packet::Decoder;
use open_eno::replay::ReadError;
use open_eno::transport::Transport;

use crate::say::say;
use crate::session_files::folder_name;

/// Bytes a second of the headset's stream: 250 packets of 20 bytes.
const BYTES_PER_SECOND: f64 = 5000.0;
/// Bytes of one packet: a read waits until this many are due.
const PACKET_BYTES: u64 = 20;
/// What a replayed link ends with.
pub const RECORDING_ENDED: &str = "the recording ended";
/// What a source says while the next link is not there yet.
pub const WAITING: &str = "Waiting for the signal to come back.";

/// The most sample positions of a recording that is played: 24 hours at 250 a second. The
/// library's reader holds a whole recording in memory (its bytes and its samples, about
/// 1.1 GB at this limit), and a headset's battery lasts hours.
pub const MAX_REPLAY_SAMPLES: u64 = 24 * 3600 * 250;
/// The largest `raw.bin` that is played: 20 bytes for each sample of [`MAX_REPLAY_SAMPLES`],
/// and 1 MiB for the start-up packets and bytes that are no packet.
pub const MAX_RAW_FILE: u64 = MAX_REPLAY_SAMPLES * 20 + 1024 * 1024;
/// The largest `meta.json` or `markers.jsonl` of a recording that is played: 4 MiB. The
/// library's own are a few hundred bytes and a line for each marker.
pub const MAX_SMALL_RECORDING_FILE: u64 = 4 * 1024 * 1024;
/// The largest `clock.jsonl` of a recording that is played: 16 MiB. The library writes
/// about one line of some 50 bytes a second, 4.3 MB in 24 hours.
pub const MAX_CLOCK_FILE: u64 = 16 * 1024 * 1024;

/// What ends a replayed link whose bytes decode to more than [`MAX_REPLAY_SAMPLES`].
pub const TOO_LONG: &str = "the recording holds more than 24 hours, the longest that is played";

/// What the bytes of a recording decode to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// Sample positions, lost ones counted: what `samples` of the metadata means.
    pub positions: u64,
    /// Samples lost.
    pub lost: u64,
}

/// Check a recording folder before anything in it is played. The folder is input that
/// cannot be trusted (a person chose it, and may have got it from someone else): it must be
/// a real folder, the files the reader opens must be plain files and not links, none may be
/// larger than a recording of 24 hours can have, and its metadata must not count more
/// samples than that.
///
/// The limit is then held on what the bytes themselves decode to, not on what the metadata
/// says: `raw.bin` is passed through the library's decoder, a piece at a time with nothing
/// kept but its counts, and refused as soon as its positions (samples and lost samples)
/// pass the limit. A few bytes can claim hours, since every packet can say that 65 535
/// samples were lost before it. A closed recording's metadata must then agree exactly with
/// the counts decoded (the library's writer takes them from the same decoder); a recording
/// that was never closed has no counts in its metadata, and the decoded ones stand.
///
/// Gives the decoded counts. The error is a sentence that names no path.
pub fn check_recording(folder: &Path) -> Result<Counts, String> {
    let name = folder_name(folder);
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.file_type().is_dir() => {}
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "{name} is a link to another place and is not opened."
            ))
        }
        Ok(_) => return Err(format!("{name} is not a folder.")),
        Err(_) => return Err(format!("There is no folder named {name}.")),
    }
    let files = [
        ("raw.bin", MAX_RAW_FILE, true),
        ("meta.json", MAX_SMALL_RECORDING_FILE, true),
        ("markers.jsonl", MAX_SMALL_RECORDING_FILE, false),
        ("clock.jsonl", MAX_CLOCK_FILE, false),
    ];
    for (file, limit, required) in files {
        let meta = match fs::symlink_metadata(folder.join(file)) {
            Ok(meta) => meta,
            Err(_) if !required => continue,
            Err(_) => {
                return Err(format!(
                    "The folder {name} is not a recording: it has no {file}."
                ))
            }
        };
        if !meta.file_type().is_file() {
            return Err(format!(
                "The file {file} of the recording {name} is not a plain file (it may be a link to another place) and is not opened."
            ));
        }
        if meta.len() > limit {
            return Err(if file == "raw.bin" {
                format!(
                    "The file {file} of the recording {name} is larger than a recording of 24 hours, the longest that is played."
                )
            } else {
                format!(
                    "The file {file} of the recording {name} is larger than such a file of a recording can be ({} MB).",
                    limit / (1024 * 1024)
                )
            });
        }
    }
    // The metadata's own counts, read within the limit that was just checked.
    let mut text = String::new();
    File::open(folder.join("meta.json"))
        .and_then(|file| {
            file.take(MAX_SMALL_RECORDING_FILE)
                .read_to_string(&mut text)
        })
        .map_err(|e| format!("The recording {name} could not be read: {e}."))?;
    let meta: open_eno::record::Meta = serde_json::from_str(&text).map_err(|e| {
        format!("The folder {name} is not a recording: its meta.json cannot be used ({e}).")
    })?;
    let too_long = || {
        format!(
            "The recording {name} holds more samples than 24 hours do, the longest that is \
             played."
        )
    };
    // `samples` counts positions, the lost ones among them.
    if meta.samples > MAX_REPLAY_SAMPLES {
        return Err(too_long());
    }
    let disagrees = || {
        format!(
            "The recording {name} cannot be played: its meta.json does not agree with what \
             its raw.bin holds."
        )
    };
    if meta.lost > meta.samples {
        return Err(disagrees());
    }
    // What the bytes decode to. Only the counts are kept.
    let mut raw = File::open(folder.join("raw.bin"))
        .map_err(|e| format!("The recording {name} could not be read: {e}."))?
        .take(MAX_RAW_FILE);
    let mut decoder = Decoder::new();
    let mut piece = vec![0u8; 64 * 1024];
    loop {
        let read = raw
            .read(&mut piece)
            .map_err(|e| format!("The recording {name} could not be read: {e}."))?;
        if read == 0 {
            break;
        }
        // Packet by packet, so that the count is looked at after each jump.
        for packet in piece[..read].chunks(PACKET_BYTES as usize) {
            decoder.push(packet);
            if decoder.samples() > MAX_REPLAY_SAMPLES {
                return Err(too_long());
            }
        }
    }
    decoder.finish();
    let counts = Counts {
        positions: decoder.samples(),
        lost: decoder.lost(),
    };
    if counts.positions > MAX_REPLAY_SAMPLES {
        return Err(too_long());
    }
    if meta.finished && (meta.samples, meta.lost) != (counts.positions, counts.lost) {
        return Err(disagrees());
    }
    Ok(counts)
}

/// Why `folder` cannot be played, as a sentence that names the folder and not its path.
fn refusal(folder: &Path, error: &ReadError) -> String {
    let name = folder_name(folder);
    match error {
        ReadError::Missing(file) => format!(
            "The folder {name} is not a recording: it has no {}.",
            folder_name(file)
        ),
        ReadError::BadMeta(what) => format!("The folder {name} is not a recording: {what}."),
        ReadError::Io(e) => format!("The recording {name} could not be read: {e}."),
    }
}

/// A recording's bytes, given at `speed` times the rate they were recorded at.
pub struct ReplayTransport {
    file: File,
    name: String,
    speed: f64,
    /// Bytes in `raw.bin`.
    len: u64,
    /// Bytes given so far.
    given: u64,
    /// When the first read was made.
    began: Option<Instant>,
    start_byte_asked: bool,
    /// Whether a read has waited at the end of the recording.
    end_waited: bool,
    /// Counts the positions of the bytes given, so that the limit of
    /// [`MAX_REPLAY_SAMPLES`] holds whatever the file holds by now.
    decoder: Decoder,
    /// The bytes passed the limit: the link has ended.
    over: bool,
}

impl ReplayTransport {
    /// Open the recording folder `recording` for playing at `speed` times its own pace.
    pub fn open(recording: &Path, speed: f64) -> Result<ReplayTransport, String> {
        if !(speed.is_finite() && speed > 0.0) {
            return Err("The replay speed must be a positive number.".into());
        }
        // The library's own check of the folder: its metadata, markers and clock lines.
        open_eno::replay::replay(recording, false, 25).map_err(|e| refusal(recording, &e))?;
        let io = |e: std::io::Error| refusal(recording, &ReadError::Io(e));
        let mut file = File::open(recording.join("raw.bin")).map_err(io)?;
        let len = file.seek(SeekFrom::End(0)).map_err(io)?;
        file.seek(SeekFrom::Start(0)).map_err(io)?;
        Ok(ReplayTransport {
            file,
            name: folder_name(recording),
            speed,
            len,
            given: 0,
            began: None,
            start_byte_asked: false,
            end_waited: false,
            decoder: Decoder::new(),
            over: false,
        })
    }

    /// Bytes due `elapsed` after the first read.
    fn due(&self, elapsed: Duration) -> u64 {
        let due = (BYTES_PER_SECOND * self.speed * elapsed.as_secs_f64()).floor();
        if due >= self.len as f64 {
            self.len
        } else {
            due as u64
        }
    }

    /// When byte number `count` (from 1) is due, after the first read.
    fn due_at(&self, count: u64) -> Duration {
        Duration::try_from_secs_f64(count as f64 / (BYTES_PER_SECOND * self.speed))
            .unwrap_or(Duration::MAX)
    }
}

impl Transport for ReplayTransport {
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, Error> {
        let asked = Instant::now();
        let began = *self.began.get_or_insert(asked);
        loop {
            if self.over {
                return Err(Error::Disconnected(TOO_LONG.to_string()));
            }
            if self.given >= self.len {
                // The end is noticed as the loss of a link is: first by a read that waits
                // its time out and gets nothing, then as the link's end. A link, however
                // short, so outlives its last byte by one read.
                if !self.end_waited {
                    self.end_waited = true;
                    std::thread::sleep((asked + timeout).saturating_duration_since(Instant::now()));
                    return Ok(0);
                }
                return Err(Error::Disconnected(RECORDING_ENDED.to_string()));
            }
            let now = Instant::now();
            let available = self.due(now - began) - self.given;
            // A whole packet is due, or the rest of the file is.
            let target = (self.given + PACKET_BYTES).min(self.len);
            if self.given + available >= target {
                let take = available.min(buf.len() as u64) as usize;
                if take == 0 {
                    return Ok(0);
                }
                self.file.read_exact(&mut buf[..take]).map_err(|e| {
                    Error::Disconnected(format!("the recording could not be read: {e}"))
                })?;
                // The file was checked when the source was made, and may have changed since:
                // only bytes that keep the link within the limit are given.
                let mut within = 0;
                for packet in buf[..take].chunks(PACKET_BYTES as usize) {
                    self.decoder.push(packet);
                    if self.decoder.samples() > MAX_REPLAY_SAMPLES {
                        self.over = true;
                        break;
                    }
                    within += packet.len();
                }
                if within == 0 {
                    continue;
                }
                self.given += within as u64;
                return Ok(within);
            }
            let deadline = asked + timeout;
            if now >= deadline {
                return Ok(0);
            }
            let next = began
                .checked_add(self.due_at(target))
                .map_or(deadline, |at| at.min(deadline));
            std::thread::sleep(
                next.saturating_duration_since(now)
                    .max(Duration::from_micros(50)),
            );
        }
    }

    /// A replay has nothing to write to: nothing is written, the first call succeeds and a
    /// second is refused, as every transport refuses it.
    fn write_start_byte(&mut self) -> Result<(), Error> {
        if self.start_byte_asked {
            return Err(Error::OpenError(
                "the start byte was already asked for".to_string(),
            ));
        }
        self.start_byte_asked = true;
        Ok(())
    }

    fn close(&mut self) -> Result<(), Error> {
        Ok(())
    }

    fn describe(&self) -> String {
        format!("replay of {}", self.name)
    }
}

/// What a replay source plays.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplaySpec {
    /// Recording folders, each played as one link, in order.
    pub parts: Vec<PathBuf>,
    /// How many times faster than recorded: 1.0 to 100.0.
    pub speed: f64,
    /// Seconds between the end of one part and the start of the next, on the source's clock.
    pub gap_s: f64,
    /// Whether the recordings stand in for the headset (a session on them may be saved) or
    /// were opened for viewing (nothing is saved).
    pub as_link: bool,
}

/// One link of a source.
pub struct Link {
    pub headset: Headset,
    /// The gap since the link before ended, on the source's clock; `None` for the first link
    /// and when it is not known.
    pub gap_s: Option<f64>,
    /// Host time at which the link began.
    pub began_unix: f64,
}

/// What [`Source::next`] gives.
pub enum Next {
    Link(Link),
    /// No link yet, with the reason as a sentence; ask again.
    Wait(String),
    /// The source has no further link.
    Finished,
}

/// A replay source: its parts, one link each.
pub struct Source {
    spec: ReplaySpec,
    /// When the source was made: the zero of its clock.
    began: Instant,
    /// The part the next link plays.
    next_part: usize,
    /// When `next` was first asked after the last link was given.
    asked_since: Option<Instant>,
}

fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl Source {
    /// A source that plays `spec`. Refused with a sentence: no parts, a speed outside 1 to
    /// 100, a negative gap, a part that is not a recording folder.
    pub fn replay(spec: ReplaySpec) -> Result<Source, String> {
        if spec.parts.is_empty() {
            return Err("There is no recording to play.".into());
        }
        if !(1.0..=100.0).contains(&spec.speed) {
            return Err("The replay speed must be between 1 and 100.".into());
        }
        if !(spec.gap_s.is_finite() && spec.gap_s >= 0.0) {
            return Err("The gap between the parts cannot be negative.".into());
        }
        for part in &spec.parts {
            check_recording(part)?;
            open_eno::replay::replay(part, false, 25).map_err(|e| refusal(part, &e))?;
        }
        Ok(Source {
            spec,
            began: Instant::now(),
            next_part: 0,
            asked_since: None,
        })
    }

    /// The next link. The first call starts a headset on part 1. After a link, calls give
    /// [`Next::Wait`] until the gap has passed (its seconds divided by the speed, in wall
    /// time, counted from the first call after that link), then the next part; with no part
    /// left, [`Next::Finished`]. A part whose headset cannot be started is a wait with the
    /// reason, and the part after it is next.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Next {
        let Some(part) = self.spec.parts.get(self.next_part) else {
            return Next::Finished;
        };
        let first = self.next_part == 0;
        if !first {
            let since = *self.asked_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_secs_f64() < self.spec.gap_s / self.spec.speed {
                return Next::Wait(WAITING.to_string());
            }
        }
        self.next_part += 1;
        self.asked_since = None;
        let transport = match ReplayTransport::open(part, self.spec.speed) {
            Ok(transport) => transport,
            Err(why) => return Next::Wait(why),
        };
        let began_unix = now_unix();
        match Headset::start(Box::new(transport)) {
            Ok(headset) => Next::Link(Link {
                headset,
                gap_s: (!first).then_some(self.spec.gap_s),
                began_unix,
            }),
            Err(e) => Next::Wait(say(&e)),
        }
    }

    /// The source's clock: seconds since it was made, times the speed.
    pub fn now_s(&self) -> f64 {
        self.began.elapsed().as_secs_f64() * self.spec.speed
    }

    /// How many times faster than the wall clock the source's clock runs.
    pub fn speed(&self) -> f64 {
        self.spec.speed
    }

    /// What the source plays: [`Source::replay`] of it is this source from its first part.
    /// (That checks the recordings again, which takes time for a long one.)
    pub fn spec(&self) -> ReplaySpec {
        self.spec.clone()
    }

    /// The same source from its first part.
    pub fn restart(&self) -> Result<Source, String> {
        Source::replay(self.spec.clone())
    }

    /// `"replay"`.
    pub fn kind(&self) -> &'static str {
        "replay"
    }

    /// Whether a session on this source may be saved.
    pub fn may_save(&self) -> bool {
        self.spec.as_link
    }

    /// The name of the first part's folder.
    pub fn name(&self) -> String {
        folder_name(&self.spec.parts[0])
    }
}
