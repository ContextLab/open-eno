//! Where a session's link comes from. In this stage: a recording played as if it were the
//! headset.
//!
//! [`ReplayTransport`] is a [`Transport`] that reads a recording's `raw.bin` at a chosen
//! speed, so the bytes take the path a live link's do: the library's reader thread, its
//! recorder, its chunks. It writes nothing anywhere. A [`Source`] hands out one link for each
//! part it was given, with a gap between them, and has a clock that runs at the speed.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use open_eno::error::Error;
use open_eno::headset::Headset;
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
                self.given += take as u64;
                return Ok(take);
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
