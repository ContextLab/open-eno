//! The session engine: one thread that owns the link and runs a session on it.
//!
//! The engine holds a real `Headset` of the library. It gives every chunk of the stream to
//! the library's `Analyzer`, which makes one line a second; it writes the session's files
//! itself (`session.json`, `metrics.jsonl`; the recording is the library's, in numbered
//! parts), and hands every event to a sink without ever waiting for whoever reads them.
//!
//! Each line carries two measures: the app-style values against fixed levels and the indices
//! against the session's own baseline. Both are numbers computed from the four signals; a
//! state label is what a rule gave for those numbers, not a measurement of a mental state.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use open_eno::analysis::areas::MODEL;
use open_eno::analysis::filter::{Chain, Mains};
use open_eno::analysis::pipeline::{Analyzer, Config, Metrics};
use open_eno::analysis::quality::Contact;
use open_eno::analysis::state::SessionKind;
use open_eno::chunk::Chunk;
use open_eno::error::Error;
use open_eno::headset::{Headset, RecordingHandle, Stream, Wait};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::gaps::{align_up, between_links, inside_link, unexplained_is_long, GapKind};
use crate::say::{say, say_replay};
use crate::session_files::{
    folder_name, new_folder, part_dir, session_id, sync_dir, sync_files, write_session, EndedBy,
    Jump, Limits, Measure, MetricsLog, Part, Place, SampleRef, Scores, Seconds, SessionFile,
    TaskStretch, FORMAT, METRICS_FILE, SESSION_FILE, VERSION,
};
use crate::settings::Settings;
use crate::source::{Link, Next, Source, RECORDING_ENDED};
use crate::summary::{self, LongestBoth, TaskTotals};

/// Samples a second.
const RATE: f64 = 250.0;
/// Chunks the engine's stream holds before the library drops any: ten minutes of signal.
pub(crate) const STREAM_CHUNKS: usize = 6000;
/// How long the thread waits for a chunk before it looks for commands again.
const CHUNK_WAIT: Duration = Duration::from_millis(100);
/// How long the thread waits between asking the source for the next link.
const LINK_WAIT: Duration = Duration::from_millis(250);
/// The least time between two `link` events that say the session is waiting.
const SAY_WAIT: Duration = Duration::from_secs(1);
/// What a lost link of a replay source is called.
pub(crate) const REPLAY_ENDED: &str = "The recording ended.";
/// Samples in one `trace` event, and in one of its points.
const TRACE_SAMPLES: usize = 125;
const TRACE_SAMPLES_PER_POINT: u32 = 5;
/// The longest task label or marker text, in characters.
const LABEL_MOST_CHARS: usize = 60;

/// What a command says when no session is running.
pub const NO_SESSION: &str = "No session is running.";
/// What a command that needs the link says while it is lost.
pub const NOT_CONNECTED: &str = "The headset is not connected. Try again when the signal is back.";
/// The same while a replay is between two of its parts.
/// The label of the marker at the end of a session.
const SESSION_END: &str = "session end";
pub const NOT_PLAYING: &str = "The replay is between two parts. Try again when it goes on.";
/// What is said when something needs the link and there is none, for a source of `kind`
/// (`replay` or `headset`).
pub fn no_link_sentence(kind: &str) -> &'static str {
    if kind == "replay" {
        NOT_PLAYING
    } else {
        NOT_CONNECTED
    }
}

/// How long the engine goes on taking chunks that come at once after a silence, to see
/// whether they account for it.
const BACKLOG_WAIT: Duration = Duration::from_millis(50);

/// What a session is started with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartArgs {
    pub kind: SessionKind,
    /// The session ends by itself at this second, counted from its start.
    #[serde(default)]
    pub planned_s: Option<u32>,
    /// The first task label.
    #[serde(default)]
    pub task: Option<String>,
    /// Whether to save the session (a recording opened for viewing saves nothing anyway).
    pub save: bool,
    /// The sound settings in use, kept in `session.json` as given.
    #[serde(default)]
    pub sound: Option<Value>,
}

/// What `start` answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionStarted {
    pub id: String,
    pub saved: bool,
    /// The session folder's name inside the sessions folder, when saved.
    pub folder_name: Option<String>,
    pub baseline_s: u32,
    pub measure: Measure,
    /// The head model of the area values.
    pub model: String,
    /// The numbers of the state rule, as the analyzer's configuration serialises them.
    pub numbers: Value,
}

/// Where a marker was placed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MarkerPlaced {
    pub part: u32,
    pub sample: u64,
    pub session_s: f64,
}

/// How far the baseline has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BaselineProgress {
    /// The second at which the baseline closes if it has enough values by then.
    pub setting_s: u32,
    /// Seconds of the open baseline that have an index.
    pub readings_s: u64,
    /// Seconds with an index the baseline needs before it can close.
    pub needed: usize,
    /// The session second at which the baseline closed, in the current part.
    pub closed_at_s: Option<u64>,
}

/// What a session came to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub id: String,
    pub saved: bool,
    pub folder_name: Option<String>,
    /// The first thing that went wrong while saving, as a sentence.
    pub save_error: Option<String>,
    pub actual_s: f64,
    pub ended_by: EndedBy,
    pub measure: Measure,
    pub baseline: BaselineProgress,
    /// The session second at which the first baseline closed.
    pub baseline_end_s: Option<u64>,
    pub seconds: Seconds,
    pub scores: Scores,
    pub longest_s: LongestBoth,
    pub parts: u32,
    pub tasks: Vec<TaskTotals>,
    /// Something else to know, as a sentence: that the session ended at a limit, or that
    /// the analysis stopped for a stretch.
    pub note: Option<String>,
}

/// How the link stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    Connected,
    Lost,
    Reconnecting,
    Ended,
}

/// The `link` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkEvent {
    /// `replay` or `headset`.
    pub source: String,
    pub state: LinkState,
    pub reason: Option<String>,
    /// The part the link records into, from 1; 0 in a preview.
    pub part: u32,
}

/// The `contact` event: the contact class of each sensor in the order A2, A1, C4, C3.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContactEvent {
    pub second: u64,
    pub contact: Option<[Contact; 4]>,
}

/// The `trace` event: filtered signal for the small traces, each point the mean of
/// `samples_per_point` samples, in µV, in the order A2, A1, C4, C3.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraceEvent {
    /// Position on the session timeline of the first sample.
    pub first_sample: u64,
    pub samples_per_point: u32,
    pub points: Vec<[f32; 4]>,
}

/// Where a session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The baseline is open and its setting has not passed.
    Baseline,
    /// The baseline is still open after its setting: it has too few seconds with an index.
    BaselineWaiting,
    Running,
    /// The link is lost; the session waits for it.
    Reconnecting,
    Ended,
}

/// The `session` event: sent once a second and at every change.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionEvent {
    pub id: String,
    pub phase: Phase,
    /// The session second of the newest line; 0 before the first.
    pub second: u64,
    pub task: Option<String>,
    /// Seconds the current task stretch has run.
    pub task_s: f64,
    pub baseline: BaselineProgress,
    /// The session second at which the baseline of `baseline` began: 0, or where the
    /// analysis started again after a long gap.
    pub baseline_from_s: u64,
    pub seconds: Seconds,
    pub saved: bool,
    pub save_error: Option<String>,
    pub ended_by: Option<EndedBy>,
    /// As `note` of the summary.
    pub note: Option<String>,
}

/// Everything the engine sends.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Link(LinkEvent),
    Contact(ContactEvent),
    Trace(TraceEvent),
    Metrics(Box<Metrics>),
    Session(Box<SessionEvent>),
}

impl Event {
    /// The event's name for whoever listens: `link`, `contact`, `trace`, `metrics`, `session`.
    pub fn name(&self) -> &'static str {
        match self {
            Event::Link(_) => "link",
            Event::Contact(_) => "contact",
            Event::Trace(_) => "trace",
            Event::Metrics(_) => "metrics",
            Event::Session(_) => "session",
        }
    }

    /// The event's payload as JSON.
    pub fn payload(&self) -> Value {
        let value = match self {
            Event::Link(e) => serde_json::to_value(e),
            Event::Contact(e) => serde_json::to_value(e),
            Event::Trace(e) => serde_json::to_value(e),
            Event::Metrics(e) => serde_json::to_value(e),
            Event::Session(e) => serde_json::to_value(e),
        };
        value.unwrap_or(Value::Null)
    }
}

/// Where the engine hands its events. It is called from the engine's thread and must not
/// wait.
pub type Sink = Box<dyn Fn(Event) + Send>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `text` with the path of `folder`'s parent taken out, so that a sentence names a file
/// inside the sessions folder and never where that folder is.
fn scrub(text: &str, folder: &Path) -> String {
    let mut text = text.to_string();
    if let Some(parent) = folder.parent() {
        let parent = parent.display().to_string();
        if !parent.is_empty() && parent != "/" {
            text = text.replace(&format!("{parent}/"), "").replace(&parent, "");
        }
    }
    text
}

/// A task label or marker text as it is kept: trimmed. Refused with a sentence when longer
/// than 60 characters or holding a control character.
fn clean(text: &str, what: &str) -> Result<String, String> {
    let text = text.trim();
    if text.chars().count() > LABEL_MOST_CHARS {
        return Err(format!(
            "A {what} can be at most {LABEL_MOST_CHARS} characters long."
        ));
    }
    if text.chars().any(char::is_control) {
        return Err(format!(
            "A {what} cannot hold a line break or another control character."
        ));
    }
    Ok(text.to_string())
}

/// A task label as it is kept; an empty one is no label.
fn clean_label(label: Option<String>) -> Result<Option<String>, String> {
    match label {
        None => Ok(None),
        Some(text) => Ok(Some(clean(&text, "task label")?).filter(|t| !t.is_empty())),
    }
}

/// The marker text of a task label.
fn task_marker(label: Option<&str>) -> String {
    format!("task: {}", label.unwrap_or("(none)"))
}

enum Command {
    SwitchTask(Option<String>, Sender<Result<TaskStretch, String>>),
    AddMarker(String, Sender<Result<MarkerPlaced, String>>),
    SwitchTaskAt(Option<String>, u64),
    End(EndedBy, Sender<SessionSummary>),
}

/// What the engine's thread and its handle share: the summary, once the session has ended.
struct Shared {
    summary: Mutex<Option<SessionSummary>>,
    ended: Condvar,
}

/// A running or ended session.
pub struct Engine {
    commands: Mutex<Sender<Command>>,
    shared: Arc<Shared>,
}

/// The filters and the points of the `trace` event.
pub(crate) struct Trace {
    chains: [Chain; 4],
    reset: [bool; 4],
    /// The session position the next sample is expected at.
    next: u64,
    /// The session position of the first sample of the event being collected.
    first: u64,
    sum: [f64; 4],
    in_point: u32,
    points: Vec<[f32; 4]>,
}

impl Trace {
    pub(crate) fn new(mains: Mains, first_sample: u64) -> Trace {
        Trace {
            chains: std::array::from_fn(|_| Chain::eeg(mains)),
            reset: [true; 4],
            next: first_sample,
            first: first_sample,
            sum: [0.0; 4],
            in_point: 0,
            points: Vec::with_capacity(TRACE_SAMPLES / TRACE_SAMPLES_PER_POINT as usize),
        }
    }

    /// Start again at `first_sample`: after a gap the filters are set to the next sample and
    /// the points collected so far are dropped.
    fn restart(&mut self, first_sample: u64) {
        self.reset = [true; 4];
        self.next = first_sample;
        self.sum = [0.0; 4];
        self.in_point = 0;
        self.points.clear();
    }

    /// Take the rows of one chunk that begins at session position `first_sample`; returns
    /// the events they complete.
    pub(crate) fn feed(
        &mut self,
        first_sample: u64,
        lost: u64,
        rows: &[[f64; 4]],
    ) -> Vec<TraceEvent> {
        if lost > 0 || first_sample != self.next {
            self.restart(first_sample);
        }
        let mut events = Vec::new();
        for row in rows {
            if self.in_point == 0 && self.points.is_empty() {
                self.first = self.next;
            }
            for c in 0..4 {
                // A sample that is not finite is not given to the filter, which starts
                // again from the next one; it counts as 0 in its point.
                if !row[c].is_finite() {
                    self.reset[c] = true;
                    continue;
                }
                if self.reset[c] {
                    self.chains[c].reset_to(row[c]);
                    self.reset[c] = false;
                }
                let y = self.chains[c].step(row[c]);
                if y.is_finite() {
                    self.sum[c] += y;
                } else {
                    self.reset[c] = true;
                }
            }
            self.in_point += 1;
            self.next += 1;
            if self.in_point == TRACE_SAMPLES_PER_POINT {
                let n = f64::from(TRACE_SAMPLES_PER_POINT);
                self.points.push(self.sum.map(|s| (s / n) as f32));
                self.sum = [0.0; 4];
                self.in_point = 0;
                if self.points.len() * TRACE_SAMPLES_PER_POINT as usize == TRACE_SAMPLES {
                    events.push(TraceEvent {
                        first_sample: self.first,
                        samples_per_point: TRACE_SAMPLES_PER_POINT,
                        points: std::mem::take(&mut self.points),
                    });
                }
            }
        }
        events
    }
}

/// Which folder a path names: its device and file numbers, when it is a folder itself.
type Identity = (u64, u64);

/// What a path that should be one of the session's folders is found to be.
enum Seen {
    /// A folder itself (not a link to one), with its identity.
    Folder(Identity),
    /// Nothing, or something that is not a folder itself.
    Other,
    /// It could not be looked at.
    Unknown,
}

fn seen(path: &Path) -> Seen {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() => Seen::Folder((meta.dev(), meta.ino())),
        Ok(_) => Seen::Other,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Seen::Other,
        Err(_) => Seen::Unknown,
    }
}

fn identity(path: &Path) -> Option<Identity> {
    match seen(path) {
        Seen::Folder(identity) => Some(identity),
        _ => None,
    }
}

/// The link the session is on.
struct Live {
    /// The identity of the part's folder when its recording began.
    part_id: Option<Identity>,
    /// `None` once the engine has closed it.
    headset: Option<Headset>,
    stream: Stream,
    /// The part's recording, when the session is saved.
    recording: Option<RecordingHandle>,
    /// The part's own sample position after the last chunk read.
    read_end: u64,
    /// Samples the chunks read so far said were lost.
    lost: u64,
    /// The part follows a kept gap whose positions the analyzer has not been given yet.
    advance_pending: bool,
    /// The source's clock when the last chunk was taken.
    last_arrival_s: Option<f64>,
    /// Whether the stream was found empty since the last chunk was taken. Only then does
    /// the time between two chunks say how far apart they arrived: chunks that waited in
    /// the queue while the engine was busy come out at once.
    idle_seen: bool,
}

/// The state of the engine's thread.
struct Worker {
    source: Source,
    sink: Sink,
    commands: Receiver<Command>,
    shared: Arc<Shared>,
    config: Config,
    baseline_s: u32,
    planned_s: Option<u32>,
    measure: Measure,
    /// The session file as it stands; written to the folder when the session is saved.
    session: SessionFile,
    /// The session folder, when the session is saved.
    folder: Option<PathBuf>,
    metrics: Option<MetricsLog>,
    save_error: Option<String>,
    /// The link, while there is one.
    live: Option<Live>,
    analyzer: Analyzer,
    /// The session position of sample 0 of the current part, for the analyzer in use.
    shift: u64,
    /// Whole seconds added to the `second` of the analyzer's lines: 0 with one analyzer from
    /// the start.
    offset_s: u64,
    trace: Trace,
    /// Of every line so far, what the summary reads ([`summary::slim`]).
    lines: Vec<Value>,
    seconds: Seconds,
    progress: BaselineProgress,
    phase: Phase,
    /// The session second of the newest line.
    second: u64,
    /// Set when the session is to end.
    ending: Option<EndedBy>,
    /// The phase the session was in when the link was lost.
    phase_before: Phase,
    /// While the link is lost: whether the source has said to wait, and when that was last
    /// passed on.
    waiting: bool,
    said_at: Option<Instant>,
    /// The source's clock when the link was lost.
    lost_at_s: Option<f64>,
    limits: Limits,
    /// Lines in a row before which the session's folder was found gone.
    gone_checks: u8,
    /// The folder was found gone for good: nothing more is written under its name.
    folder_gone: bool,
    /// The identity of the session folder when it was made (or taken back, see
    /// [`Worker::folder_is_ours`]).
    folder_id: Option<Identity>,
    /// Task switches asked for a session second that has not come yet.
    switches: Vec<(u64, Option<String>)>,
    /// Lines given so far.
    line_count: usize,
    /// Markers placed so far, in all parts.
    markers: usize,
    note: Option<String>,
    /// The analyzer refused a stretch of the signal: the reason, until the part is ended
    /// for it.
    refused: Option<String>,
    /// The analyzer in use takes no more of this part; the next part starts a new one.
    analysis_stopped: bool,
}

impl Engine {
    /// Start a session on the first link of `source`.
    ///
    /// The session is saved when `args.save` and the source may be saved: the session folder
    /// is made under `sessions_dir` with `part-01` in it, and the recording begins at the
    /// link's first byte. A failure is a sentence, and a folder this call made is removed.
    pub fn start(
        source: Source,
        args: StartArgs,
        settings: &Settings,
        sessions_dir: &Path,
        sink: Sink,
    ) -> Result<(Engine, SessionStarted), String> {
        Engine::start_within(
            source,
            args,
            settings,
            sessions_dir,
            sink,
            Limits::default(),
        )
    }

    /// As [`Engine::start`], with the session kept within `limits` instead of the app's own.
    pub fn start_within(
        mut source: Source,
        args: StartArgs,
        settings: &Settings,
        sessions_dir: &Path,
        sink: Sink,
        limits: Limits,
    ) -> Result<(Engine, SessionStarted), String> {
        let task = clean_label(args.task.clone())?;
        if args.planned_s == Some(0) {
            return Err("The planned length must be at least one second.".into());
        }
        let link = match source.next() {
            Next::Link(link) => link,
            Next::Wait(why) => return Err(why),
            Next::Finished => return Err("There is nothing to start a session on.".into()),
        };
        let saved = args.save && source.may_save();
        let mains = if settings.mains_hz == 50 {
            Mains::Hz50
        } else {
            Mains::Hz60
        };
        let config = Config::new(args.kind)
            .with_mains(mains)
            .with_baseline_seconds(settings.baseline_s);
        let analysis = serde_json::to_value(&config)
            .map_err(|e| format!("The analysis settings could not be written down: {e}."))?;
        let numbers = analysis["numbers"].clone();
        let needed = config.numbers.min_baseline_values;
        let started_unix = link.began_unix;
        let wanted_id = session_id(started_unix, args.kind);

        let mut session = SessionFile {
            format: FORMAT.to_string(),
            version: VERSION,
            id: wanted_id.clone(),
            kind: args.kind,
            started_unix,
            planned_s: args.planned_s,
            actual_s: None,
            finished: false,
            ended_by: None,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            library_version: String::new(),
            model: MODEL.to_string(),
            measure: settings.measure,
            analysis,
            sound: args.sound.clone().unwrap_or(Value::Null),
            source: source.kind().to_string(),
            baseline_end_s: None,
            seconds: None,
            scores: None,
            parts: vec![Part {
                dir: part_dir(1),
                began_unix: started_unix,
                first_session_sample: 0,
                gap_before_s: 0.0,
                new_baseline: true,
                baseline_end_s: None,
                samples: None,
                lost: None,
                unused_rows_at_end: 0,
                recorded: true,
                jumps: Vec::new(),
            }],
            tasks: Vec::new(),
            save_error: None,
            note: None,
        };

        let mut folder = None;
        let mut recording = None;
        let mut metrics = None;
        if saved {
            let name = folder_name(sessions_dir);
            let (id, path) = new_folder(sessions_dir, &wanted_id)
                .map_err(|e| format!("Sessions cannot be saved in the folder {name}: {e}."))?;
            session.id = id;
            let made = (|| -> Result<(RecordingHandle, MetricsLog), String> {
                let cannot = |what: &str, why: String| {
                    scrub(
                        &format!("The session could not be saved: {what}: {why}."),
                        &path,
                    )
                };
                // Before anything else: the first recording of a connection begins at the
                // connection's first byte, so its sample numbers are the stream's.
                let handle = link
                    .headset
                    .record(&path.join(part_dir(1)), None)
                    .map_err(|e| cannot("the recording could not be started", e.to_string()))?;
                // The session begins with the link's first sample, and so does its first
                // task: both markers lie at sample 0, however far the stream has got.
                let mark = |label: &str| {
                    handle
                        .mark_at_start(label)
                        .map_err(|e| cannot("a marker could not be placed", e.to_string()))
                };
                mark("session start")?;
                mark(&task_marker(task.as_deref()))?;
                session.library_version = open_eno::replay::read_recording(&path.join(part_dir(1)))
                    .map(|r| r.meta.library_version)
                    .unwrap_or_default();
                session.tasks = vec![first_stretch(task.clone())];
                write_session(&path, &session).map_err(|e| {
                    cannot(
                        &format!("{SESSION_FILE} could not be written"),
                        e.to_string(),
                    )
                })?;
                let log = MetricsLog::create(&path).map_err(|e| {
                    cannot(&format!("{METRICS_FILE} could not be made"), e.to_string())
                })?;
                Ok((handle, log))
            })();
            match made {
                Ok((handle, log)) => {
                    // The new folder's name is put on the disk with the folder it is in.
                    let _ = sync_dir(sessions_dir);
                    recording = Some(handle);
                    metrics = Some(log);
                    folder = Some(path);
                }
                Err(why) => {
                    drop(link);
                    let _ = std::fs::remove_dir_all(&path);
                    return Err(why);
                }
            }
        } else {
            session.tasks = vec![first_stretch(task.clone())];
        }

        let folder_id = folder.as_deref().and_then(identity);
        let part_id = folder
            .as_deref()
            .and_then(|folder| identity(&folder.join(part_dir(1))));
        let stream = link.headset.stream(STREAM_CHUNKS);
        let started = SessionStarted {
            id: session.id.clone(),
            saved,
            folder_name: saved.then(|| session.id.clone()),
            baseline_s: settings.baseline_s,
            measure: settings.measure,
            model: MODEL.to_string(),
            numbers,
        };
        let shared = Arc::new(Shared {
            summary: Mutex::new(None),
            ended: Condvar::new(),
        });
        let (tx, rx) = channel();
        let worker = Worker {
            source,
            sink,
            commands: rx,
            shared: Arc::clone(&shared),
            analyzer: Analyzer::new(config.clone()),
            trace: Trace::new(config.mains, 0),
            config,
            baseline_s: settings.baseline_s,
            planned_s: args.planned_s,
            measure: settings.measure,
            session,
            folder,
            metrics,
            save_error: None,
            live: Some(Live {
                part_id,
                headset: Some(link.headset),
                stream,
                recording,
                read_end: 0,
                lost: 0,
                advance_pending: false,
                last_arrival_s: None,
                idle_seen: false,
            }),
            shift: 0,
            offset_s: 0,
            lines: Vec::new(),
            seconds: Seconds::default(),
            progress: BaselineProgress {
                setting_s: settings.baseline_s,
                readings_s: 0,
                needed,
                closed_at_s: None,
            },
            phase: Phase::Baseline,
            second: 0,
            ending: None,
            phase_before: Phase::Baseline,
            waiting: false,
            said_at: None,
            lost_at_s: None,
            limits,
            gone_checks: 0,
            folder_gone: false,
            folder_id,
            switches: Vec::new(),
            line_count: 0,
            // `session start` and the first task's marker.
            markers: 2,
            note: None,
            refused: None,
            analysis_stopped: false,
        };
        let fallback = Fallback {
            shared: Arc::clone(&shared),
            summary: Some(worker.summary(EndedBy::SourceEnded, 0.0)),
        };
        std::thread::Builder::new()
            .name("open-eno session".to_string())
            .spawn(move || {
                let fallback = fallback;
                worker.run();
                drop(fallback);
            })
            .map_err(|e| format!("The session could not be started: {e}."))?;
        Ok((
            Engine {
                commands: Mutex::new(tx),
                shared,
            },
            started,
        ))
    }

    fn ask<T>(&self, make: impl FnOnce(Sender<T>) -> Command) -> Option<T> {
        let (tx, rx) = channel();
        lock(&self.commands).send(make(tx)).ok()?;
        rx.recv().ok()
    }

    /// Begin a task stretch with `label` (an empty one is no label) at the newest sample.
    /// With the label the session already has, nothing changes and the current stretch is
    /// returned.
    pub fn switch_task(&self, label: Option<String>) -> Result<TaskStretch, String> {
        self.ask(|tx| Command::SwitchTask(label, tx))
            .unwrap_or_else(|| Err(NO_SESSION.to_string()))
    }

    /// Begin a task stretch with `label` when the line of session second `second` is made:
    /// placed by the session's own position, not by when the call arrives. Nothing happens
    /// if that line has been made already or the switch is refused then.
    pub fn switch_task_at(&self, label: Option<String>, second: u64) {
        let _ = lock(&self.commands).send(Command::SwitchTaskAt(label, second));
    }

    /// Place the marker `marker: <text>` at the newest sample.
    pub fn add_marker(&self, text: String) -> Result<MarkerPlaced, String> {
        self.ask(|tx| Command::AddMarker(text, tx))
            .unwrap_or_else(|| Err(NO_SESSION.to_string()))
    }

    /// End the session and return its summary; once it has ended, the same summary again.
    pub fn end(&self) -> Result<SessionSummary, String> {
        if let Some(summary) = lock(&self.shared.summary).clone() {
            return Ok(summary);
        }
        match self.ask(|tx| Command::End(EndedBy::User, tx)) {
            Some(summary) => Ok(summary),
            // The session ended by itself in the meantime.
            None => Ok(self.wait()),
        }
    }

    /// End the session because the app is quitting, and wait for its end for at most
    /// `within`. `None` when it had not ended by then: the session folder is then in the
    /// state a session is in while it runs, which the Log reads as unfinished.
    pub fn quit(&self, within: Duration) -> Option<SessionSummary> {
        if let Some(summary) = lock(&self.shared.summary).clone() {
            return Some(summary);
        }
        let (tx, _rx) = channel();
        let _ = lock(&self.commands).send(Command::End(EndedBy::Quit, tx));
        let deadline = Instant::now() + within;
        let mut summary = lock(&self.shared.summary);
        loop {
            if let Some(summary) = summary.clone() {
                return Some(summary);
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            summary = self
                .shared
                .ended
                .wait_timeout(summary, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Block until the session has ended, however it ended, and return its summary.
    pub fn wait(&self) -> SessionSummary {
        let mut summary = lock(&self.shared.summary);
        loop {
            if let Some(summary) = summary.clone() {
                return summary;
            }
            summary = self
                .shared
                .ended
                .wait(summary)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Whether the session has not ended yet.
    pub fn is_running(&self) -> bool {
        lock(&self.shared.summary).is_none()
    }
}

/// The first stretch of a session: from the session's first sample.
fn first_stretch(label: Option<String>) -> TaskStretch {
    TaskStretch {
        label,
        start: SampleRef { part: 1, sample: 0 },
        start_s: 0.0,
        end: None,
        end_s: None,
    }
}

/// Stores a summary if the engine's thread ends without one (it panicked), so that no one
/// waits for the end of the session for ever.
struct Fallback {
    shared: Arc<Shared>,
    summary: Option<SessionSummary>,
}

impl Drop for Fallback {
    fn drop(&mut self) {
        let mut stored = lock(&self.shared.summary);
        if stored.is_none() {
            if let Some(mut summary) = self.summary.take() {
                summary.save_error = Some(
                    "The session stopped unexpectedly; what was saved may be incomplete.".into(),
                );
                *stored = Some(summary);
            }
        }
        self.shared.ended.notify_all();
    }
}

impl Worker {
    fn send(&self, event: Event) {
        (self.sink)(event);
    }

    /// The number of the current part, from 1.
    fn part(&self) -> u32 {
        self.session.parts.len() as u32
    }

    fn current_task(&self) -> Option<&TaskStretch> {
        self.session.tasks.last()
    }

    fn send_link(&self, state: LinkState, reason: Option<String>) {
        self.send(Event::Link(LinkEvent {
            source: self.session.source.clone(),
            state,
            reason,
            part: self.part(),
        }));
    }

    fn send_session(&self) {
        let task = self.current_task();
        self.send(Event::Session(Box::new(SessionEvent {
            id: self.session.id.clone(),
            phase: self.phase,
            second: self.second,
            task: task.and_then(|t| t.label.clone()),
            task_s: task.map_or(0.0, |t| (self.second as f64 - t.start_s).max(0.0)),
            baseline: self.progress,
            baseline_from_s: self.offset_s,
            seconds: self.seconds,
            saved: self.folder.is_some(),
            save_error: self.save_error.clone(),
            ended_by: self.session.ended_by,
            note: self.note.clone(),
        })));
    }

    /// Keep the first thing that went wrong while saving.
    fn note_save_error(&mut self, what: &str, why: &dyn std::fmt::Display) {
        self.note_not_saved(format!(
            "{what}: {why}. The session is no longer being saved whole."
        ));
    }

    /// As [`Worker::note_save_error`], with the whole sentence. The sentence goes into the
    /// session file too, at once if the file can be written.
    fn note_not_saved(&mut self, sentence: String) {
        if self.save_error.is_none() {
            let sentence = match &self.folder {
                Some(folder) => scrub(&sentence, folder),
                None => sentence,
            };
            self.save_error = Some(sentence.clone());
            self.session.save_error = Some(sentence);
            self.write_session();
        }
    }

    /// Keep the first thing to know about the session that is not a failure to save.
    fn note(&mut self, sentence: String) {
        if self.note.is_none() {
            self.note = Some(sentence.clone());
            self.session.note = Some(sentence);
        }
    }

    /// What is said when something needs the link and there is none.
    fn no_link(&self) -> String {
        no_link_sentence(&self.session.source).to_string()
    }

    /// Whether the session folder is still the folder the session was made in. This is
    /// asked right before everything that is written into the session folder by its path.
    ///
    /// It is, when the path is a folder itself (not a link) with the identity the folder had
    /// when it was made. A folder of another identity is taken for the session's own only
    /// if its `session.json`, read by the Log's limits, holds this session's id (a drive
    /// that was mounted again); its identity is then the one looked for. Anything else,
    /// found twice a moment apart, is the end of saving: it is said, and from then on
    /// nothing is written under the folder's name. A folder that cannot be looked at just
    /// now is not written into this time, and nothing is concluded.
    fn folder_is_ours(&mut self) -> bool {
        if self.folder_gone {
            return false;
        }
        let Some(folder) = self.folder.clone() else {
            return false;
        };
        for attempt in 0..2 {
            match seen(&folder) {
                Seen::Folder(id) if Some(id) == self.folder_id => return true,
                Seen::Unknown => return false,
                found => {
                    let own =
                        crate::log::session_id_at(&folder).is_some_and(|id| id == self.session.id);
                    if let (Seen::Folder(id), true) = (found, own) {
                        self.folder_id = Some(id);
                        return true;
                    }
                    if attempt == 0 {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        }
        self.folder_gone = true;
        self.metrics = None;
        self.note_not_saved(
            "The session's folder is no longer where it was made. The session is no longer \
             being saved whole."
                .to_string(),
        );
        false
    }

    /// Whether the open part's folder is still the folder its recording was begun in, in a
    /// session folder that [`Worker::folder_is_ours`].
    fn part_is_ours(&mut self) -> bool {
        if !self.folder_is_ours() {
            return false;
        }
        let part = self.part();
        let began = self.live.as_ref().and_then(|live| live.part_id);
        match (&self.folder, began) {
            (Some(folder), Some(began)) => identity(&folder.join(part_dir(part))) == Some(began),
            _ => false,
        }
    }

    /// Rewrite `session.json`, when the session is saved and its folder is still its own:
    /// nothing is written into what took the folder's name.
    fn write_session(&mut self) {
        if self.folder.is_some() && !self.folder_is_ours() {
            return;
        }
        if let Some(folder) = &self.folder {
            if let Err(e) = write_session(folder, &self.session) {
                self.note_save_error(&format!("{SESSION_FILE} could not be written"), &e);
            }
        }
    }

    /// Place a marker at the newest sample of the part: in the recording when the session
    /// is saved, otherwise only counted. Returns the part's sample.
    fn mark(&mut self, label: &str) -> Result<u64, String> {
        let no_link = self.no_link();
        let Some(live) = self.live.as_ref() else {
            return Err(no_link);
        };
        // The last marker a session can hold is kept for `session end`.
        let most = if label == SESSION_END {
            self.limits.markers
        } else {
            self.limits.markers.saturating_sub(1)
        };
        if self.markers >= most {
            return Err(format!(
                "A session can hold at most {} markers.",
                self.limits.markers
            ));
        }
        // A marker is written into the part's folder: only while that is the part's own.
        let recorded = live.recording.is_some();
        let write = recorded && self.part_is_ours();
        let Some(live) = self.live.as_ref() else {
            return Err(no_link);
        };
        let sample = match (&live.recording, &live.headset) {
            (Some(_), Some(headset)) if !write => headset.sample_index(),
            // The recording closes when the link drops: the marker has no sample to sit on.
            (Some(recording), _) => recording.mark(label).map_err(|_| no_link)?,
            (None, Some(headset)) => headset.sample_index(),
            (None, None) => return Err(no_link),
        };
        self.markers += 1;
        Ok(sample)
    }

    /// The session time of `sample` of the current part.
    fn session_s(&self, sample: u64) -> f64 {
        (self.shift + sample) as f64 / RATE
    }

    fn switch_task(&mut self, label: Option<String>) -> Result<TaskStretch, String> {
        if self.live.is_none() {
            return Err(self.no_link());
        }
        let label = clean_label(label)?;
        if let Some(current) = self.current_task() {
            if current.label == label {
                return Ok(current.clone());
            }
        }
        if self.session.tasks.len() >= self.limits.tasks {
            return Err(format!(
                "A session can hold at most {} tasks.",
                self.limits.tasks
            ));
        }
        let sample = self.mark(&task_marker(label.as_deref()))?;
        let at = SampleRef {
            part: self.part(),
            sample,
        };
        let at_s = self.session_s(sample);
        if let Some(current) = self.session.tasks.last_mut() {
            current.end = Some(at);
            current.end_s = Some(at_s);
        }
        let stretch = TaskStretch {
            label,
            start: at,
            start_s: at_s,
            end: None,
            end_s: None,
        };
        self.session.tasks.push(stretch.clone());
        self.write_session();
        self.send_session();
        Ok(stretch)
    }

    fn add_marker(&mut self, text: &str) -> Result<MarkerPlaced, String> {
        if self.live.is_none() {
            return Err(self.no_link());
        }
        let text = clean(text, "marker")?;
        if text.is_empty() {
            return Err("A marker needs a text.".to_string());
        }
        let sample = self.mark(&format!("marker: {text}"))?;
        Ok(MarkerPlaced {
            part: self.part(),
            sample,
            session_s: self.session_s(sample),
        })
    }

    /// Answer one command. Returns the reply channel of an `End`, which is answered once
    /// the session has ended.
    fn answer(&mut self, command: Command) -> Option<(EndedBy, Sender<SessionSummary>)> {
        match command {
            Command::SwitchTask(label, reply) => {
                let _ = reply.send(self.switch_task(label));
            }
            Command::AddMarker(text, reply) => {
                let _ = reply.send(self.add_marker(&text));
            }
            Command::SwitchTaskAt(label, second) => self.switches.push((second, label)),
            Command::End(by, reply) => return Some((by, reply)),
        }
        None
    }

    /// Answer the commands that are waiting; as [`Worker::answer`] for an `End`.
    fn answer_commands(&mut self) -> Option<(EndedBy, Sender<SessionSummary>)> {
        while let Ok(command) = self.commands.try_recv() {
            if let Some(reply) = self.answer(command) {
                return Some(reply);
            }
        }
        None
    }

    /// Start the analysis again at session position `first`, a whole second: a new
    /// analyzer, so a new baseline, new latches and a new app-style window. The seconds
    /// between the newest line and `first` have no line and are counted as no reading.
    fn new_analysis(&mut self, first: u64) {
        self.analyzer = Analyzer::starting_at(self.config.clone(), first);
        self.offset_s = first / RATE as u64;
        summary::add_gap(&mut self.seconds, self.offset_s.saturating_sub(self.second));
        self.progress.readings_s = 0;
        self.progress.closed_at_s = None;
        self.phase = Phase::Baseline;
        self.analysis_stopped = false;
    }

    /// The lines of one call of the analyzer, or its refusal: kept as the reason for which
    /// the part is ended, and the analyzer takes no more of the part.
    fn take_lines(
        &mut self,
        result: Result<Vec<Metrics>, open_eno::analysis::pipeline::AnalysisError>,
    ) {
        match result {
            Ok(lines) => {
                for line in lines {
                    self.on_line(line);
                }
            }
            Err(e) => {
                self.note(format!(
                    "The analysis stopped at a stretch of the signal it could not take ({e}); \
                     it starts again only if the link comes back."
                ));
                self.analysis_stopped = true;
                self.refused = Some(format!(
                    "The analysis could not go on with this stretch of the signal: {e}."
                ));
            }
        }
    }

    /// One line of the analyzer: placed on the session timeline, saved, counted and sent.
    fn on_line(&mut self, mut line: Metrics) {
        // The session is ending at its most lines: the seconds still in the stream get none.
        if self.line_count >= self.limits.lines {
            return;
        }
        self.line_count += 1;
        let own_second = line.second;
        if self.offset_s > 0 {
            line.second += self.offset_s;
            if let Some(links) = line.links.as_mut() {
                links.window_end_s += self.offset_s;
            }
        }
        self.look_for_the_folder();
        if let Some(log) = self.metrics.as_mut() {
            if let Err(e) = log.append(&line) {
                // What was written of the line is taken off again, and no line follows a
                // line that is missing.
                self.metrics = None;
                self.note_save_error(
                    &format!(
                        "{METRICS_FILE} could not be written from second {} on",
                        line.second
                    ),
                    &e,
                );
            } else if let Err(e) = log.sync_if_due() {
                // The line itself was written whole; the lines after it are not written.
                self.metrics = None;
                self.note_save_error(
                    &format!(
                        "{METRICS_FILE} could not be put on the disk after second {}",
                        line.second
                    ),
                    &e,
                );
            }
        }
        let value = serde_json::to_value(&line).unwrap_or(Value::Null);
        summary::add_line(&mut self.seconds, &value);
        self.lines.push(summary::slim(&value));
        self.second = line.second;
        if line.in_baseline && line.focus.is_some() {
            self.progress.readings_s += 1;
        }
        if line.baseline.is_some() {
            self.progress.closed_at_s = Some(line.second);
            // Placed when the engine learns of it; the exact second is in `session.json`.
            let _ = self.mark("baseline end");
            let first_part = self.session.parts.len() == 1;
            let mut first_baseline = false;
            if let Some(part) = self.session.parts.last_mut() {
                match part.jumps.last_mut() {
                    Some(jump) => jump.baseline_end_s = Some(line.second),
                    None => {
                        part.baseline_end_s = Some(line.second);
                        first_baseline = first_part;
                    }
                }
            }
            if first_baseline {
                self.session.baseline_end_s = Some(line.second);
            }
            self.write_session();
        }
        self.phase = if !line.in_baseline {
            Phase::Running
        } else if own_second > u64::from(self.baseline_s) {
            Phase::BaselineWaiting
        } else {
            Phase::Baseline
        };
        let contact = ContactEvent {
            second: line.second,
            contact: line.contact,
        };
        let planned = self.planned_s.is_some_and(|p| line.second >= u64::from(p));
        self.send(Event::Metrics(Box::new(line)));
        self.send(Event::Contact(contact));
        self.send_session();
        if planned && self.ending.is_none() {
            self.ending = Some(EndedBy::PlannedLength);
        }
        let second = self.second;
        if let Some(at) = self.switches.iter().position(|(s, _)| *s == second) {
            let (_, label) = self.switches.remove(at);
            let _ = self.switch_task(label);
        }
        if self.ending.is_none() {
            if self.line_count >= self.limits.lines {
                self.end_at_limit(format!(
                    "it had the most seconds of signal a session can hold ({})",
                    self.limits.lines
                ));
            } else if self.second as f64 >= self.limits.session_s {
                self.end_at_limit("it had reached the longest a session can last".to_string());
            }
        }
    }

    /// End the session because it reached one of its limits. The analysis takes no more.
    fn end_at_limit(&mut self, why: String) {
        self.note(format!("The session was ended: {why}."));
        self.ending = Some(EndedBy::Limit);
        self.analysis_stopped = true;
    }

    /// Before each line: is the file the lines go to still `metrics.jsonl` of the session's
    /// folder? Lines added to a file that was removed do not fail, so this is looked at.
    ///
    /// Only a definite answer counts, and only twice in a row: the name is not there, or is
    /// another file, at two lines one after the other. A folder that cannot be looked at
    /// just now (a drive that answers with an error) says nothing either way, and saving
    /// goes on. A folder that is there again under another identity, as after a drive was
    /// mounted again, is the session's own if its `session.json` holds this session's id:
    /// the lines then go on after the last byte of the file that is there.
    fn look_for_the_folder(&mut self) {
        if self.metrics.is_none() || !self.folder_is_ours() {
            return;
        }
        let (Some(log), Some(folder)) = (self.metrics.as_mut(), self.folder.as_ref()) else {
            return;
        };
        match log.place(folder) {
            Place::Here => self.gone_checks = 0,
            Place::Unknown => {}
            Place::Gone => {
                // Read as untrusted input: what has the folder's name now may be anything.
                let own = crate::log::session_id_at(folder).is_some_and(|id| id == self.session.id);
                if own && log.reopen(folder).is_ok() {
                    self.gone_checks = 0;
                    return;
                }
                self.gone_checks += 1;
                if self.gone_checks >= 2 {
                    self.metrics = None;
                    self.folder_gone = true;
                    self.note_not_saved(
                        "The session's folder is no longer where it was made. The session \
                         is no longer being saved whole."
                            .to_string(),
                    );
                }
            }
        }
    }

    /// The time since the chunk before, on the source's clock, when it can be trusted: only
    /// when the stream was found empty in between.
    fn clock_gap(&self, now: f64) -> Option<f64> {
        let live = self.live.as_ref()?;
        match (live.idle_seen, live.last_arrival_s) {
            (true, Some(last)) => Some(now - last),
            _ => None,
        }
    }

    /// One chunk of the stream: to the analyzer on the session timeline, and to the traces.
    /// `arrival_s` is the source's clock when the chunk was taken from the stream, when it
    /// was taken as it came.
    /// `trust_clock` is false when the chunks that came with this one account for the time
    /// since the chunk before.
    fn on_chunk(&mut self, chunk: Chunk, arrival_s: Option<f64>, trust_clock: bool) {
        let mut restart_at = None;
        let mut advance = false;
        let measured = arrival_s
            .filter(|_| trust_clock)
            .and_then(|now| self.clock_gap(now));
        if let Some(live) = self.live.as_mut() {
            // A gap the counter cannot express shows only on the clock.
            if let Some(now) = arrival_s {
                live.last_arrival_s = Some(now);
                live.idle_seen = false;
                if let Some(clock_gap_s) = measured {
                    let rows = chunk.data.len() as u64;
                    if let GapKind::Long { samples } = inside_link(chunk.lost, clock_gap_s, rows) {
                        let first = align_up(self.shift + live.read_end + samples);
                        if first >= chunk.first_sample {
                            restart_at = Some(first);
                        }
                    }
                }
            }
            let before = chunk.first_sample.saturating_sub(live.read_end);
            let inside = chunk.lost.saturating_sub(before);
            live.read_end = chunk.first_sample + chunk.data.len() as u64 + inside;
            live.lost += chunk.lost;
            advance = std::mem::take(&mut live.advance_pending);
        }
        if restart_at.is_some_and(|first| first as f64 / RATE >= self.limits.session_s) {
            // The silence took the session past the longest it can last: it ends here, and
            // no jump is written.
            restart_at = None;
            if self.ending.is_none() {
                self.end_at_limit("it had reached the longest a session can last".to_string());
            }
        }
        if let Some(first) = restart_at {
            // The recording carries on with its own sample numbers; the session timeline
            // moves on by what the clock measured.
            self.shift = first - chunk.first_sample;
            if let Some(part) = self.session.parts.last_mut() {
                part.jumps.push(Jump {
                    sample: chunk.first_sample,
                    session_sample: first,
                    baseline_end_s: None,
                });
            }
            self.new_analysis(first);
            self.trace.restart(first);
            self.write_session();
        } else if advance && !self.analysis_stopped {
            // The positions between the parts were never given: they are lost to the
            // analyzer, and their seconds come out as lines without a reading.
            let skipped = self.analyzer.push(self.shift, &[]);
            self.take_lines(skipped);
        }
        let placed = Chunk {
            first_sample: self.shift + chunk.first_sample,
            ..chunk
        };
        for event in self
            .trace
            .feed(placed.first_sample, placed.lost, &placed.data)
        {
            self.send(Event::Trace(event));
        }
        if !self.analysis_stopped {
            let lines = self.analyzer.push_chunk(&placed);
            self.take_lines(lines);
        }
    }

    /// Close the current part: read what is left of its stream, take the recording's
    /// metadata, and keep the part's length. With `mark_end` the marker `session end` is
    /// placed first and the headset is closed by the engine.
    fn close_part(&mut self, mark_end: bool) {
        if self.live.is_none() {
            return;
        }
        if mark_end {
            let _ = self.mark(SESSION_END);
        }
        // Closing a recording writes its last files by the path of the part's folder: only
        // into the folder the recording was begun in. Otherwise it is left unclosed.
        let recording = self.live.as_ref().is_some_and(|l| l.recording.is_some());
        let part_ours = recording && self.part_is_ours();
        if recording && !part_ours {
            if let Some(handle) = self.live.as_mut().and_then(|l| l.recording.take()) {
                // Nothing if the link's end has closed it already.
                handle.abandon();
            }
            let dir = part_dir(self.part());
            self.note_not_saved(format!(
                "The recording in {dir} was left unclosed: its folder is not the one it was \
                 begun in. The session is no longer being saved whole."
            ));
        }
        if let Some(headset) = self.live.as_mut().and_then(|live| live.headset.take()) {
            // Stops the reader: the rows not yet cut come as a last chunk, the recording
            // is closed, then the stream ends.
            let _ = headset.close();
        }
        // Every complete recorded second gets its line.
        while let Some(item) = self.live.as_mut().and_then(|live| live.stream.next()) {
            if let Ok(chunk) = item {
                self.on_chunk(chunk, None, false);
            }
        }
        let Some(live) = self.live.take() else {
            return;
        };
        let (mut samples, mut lost) = (live.read_end, live.lost);
        if let Some(recording) = live.recording {
            let closed = recording.close();
            // The library writes the recording's files without asking for them to be put
            // on the disk: asked here, once the part is closed.
            if let (Some(folder), true) = (&self.folder, part_ours) {
                let _ = sync_files(&folder.join(part_dir(self.part())));
            }
            match closed {
                Ok(meta) => (samples, lost) = (meta.samples, meta.lost),
                Err(e) => {
                    let dir = part_dir(self.part());
                    self.note_save_error(
                        &format!("The recording in {dir} could not be closed properly"),
                        &e,
                    );
                }
            }
        }
        let unused = self.analyzer.held_rows() as u64;
        if let Some(part) = self.session.parts.last_mut() {
            part.samples = Some(samples);
            part.lost = Some(lost);
            part.unused_rows_at_end = unused;
        }
    }

    /// The end of the session on its timeline, in samples: the end of the last part.
    fn end_position(&self) -> u64 {
        self.session
            .parts
            .last()
            .map_or(0, |part| self.shift + part.samples.unwrap_or(0))
    }

    fn summary(&self, ended_by: EndedBy, actual_s: f64) -> SessionSummary {
        SessionSummary {
            id: self.session.id.clone(),
            saved: self.folder.is_some(),
            folder_name: self.folder.as_ref().map(|_| self.session.id.clone()),
            save_error: self.save_error.clone(),
            actual_s,
            ended_by,
            measure: self.measure,
            baseline: self.progress,
            baseline_end_s: self.session.baseline_end_s,
            seconds: self.seconds,
            scores: summary::scores(&self.lines),
            longest_s: summary::longest(&self.lines),
            parts: self.part(),
            tasks: summary::by_task(&self.session.tasks, &self.lines, actual_s),
            note: self.note.clone(),
        }
    }

    /// End the session: close the part, close the last stretch, write the session file whole,
    /// send the last events and publish the summary.
    fn finish(&mut self, ended_by: EndedBy) -> SessionSummary {
        self.close_part(ended_by != EndedBy::SourceEnded);
        let end = self.end_position();
        let actual_s = end as f64 / RATE;
        let last = self.session.parts.last().map(|part| SampleRef {
            part: self.session.parts.len() as u32,
            sample: part.samples.unwrap_or(0),
        });
        if let Some(task) = self.session.tasks.last_mut() {
            task.end = last;
            task.end_s = Some(actual_s);
        }
        // Whole seconds at the end that got no line (rows the analysis did not use) are
        // counted with the seconds of long gaps.
        self.seconds = summary::count_with_gaps(&self.lines, actual_s);
        self.session.finished = true;
        self.session.ended_by = Some(ended_by);
        self.session.actual_s = Some(actual_s);
        self.session.seconds = Some(self.seconds);
        self.session.scores = Some(summary::scores(&self.lines));
        if let Some(mut log) = self.metrics.take() {
            if let Err(e) = log.sync() {
                self.note_save_error(&format!("{METRICS_FILE} could not be written"), &e);
            }
        }
        self.write_session();
        self.phase = Phase::Ended;
        self.send_session();
        self.send_link(LinkState::Ended, None);
        let summary = self.summary(ended_by, actual_s);
        *lock(&self.shared.summary) = Some(summary.clone());
        self.shared.ended.notify_all();
        summary
    }

    /// The link was lost: the part is closed and the session waits for the source's next
    /// link.
    fn on_lost(&mut self, error: &Error) {
        let reason = match error {
            Error::Disconnected(why)
                if why == RECORDING_ENDED && self.session.source == "replay" =>
            {
                REPLAY_ENDED.to_string()
            }
            other if self.session.source == "replay" => say_replay(other),
            other => say(other),
        };
        self.lose_link(reason);
    }

    fn lose_link(&mut self, reason: String) {
        self.phase_before = self.phase;
        self.close_part(false);
        self.refused = None;
        self.send_link(LinkState::Lost, Some(reason));
        self.write_session();
        self.waiting = false;
        self.said_at = None;
        self.lost_at_s = Some(self.source.now_s());
    }

    /// A new link: a new part. After a kept gap the same analyzer goes on; after a long
    /// one, or one of unknown length, a new analyzer starts at the next whole second.
    fn on_link(&mut self, link: Link) {
        let previous_end = self.end_position();
        let mut kind = between_links(link.gap_s);
        if self.analysis_stopped {
            if let GapKind::Kept { lost } = kind {
                kind = GapKind::Long { samples: lost };
            }
        }
        let (first, new_baseline) = match kind {
            GapKind::Kept { lost } => (previous_end + lost, false),
            GapKind::Long { samples } => (align_up(previous_end + samples), true),
        };
        let dir = part_dir(self.part() + 1);
        let mut recording = None;
        let mut recorded = true;
        let mut part_id = None;
        if let Some(folder) = self.folder.clone() {
            // The part's folder is made here, new (anything that has the name, a link
            // included, makes this fail), in a session folder that is still the session's
            // own; the library then records into that folder.
            let made = if self.folder_is_ours() {
                std::fs::create_dir(folder.join(&dir))
                    .map_err(|e| Error::OpenError(e.to_string()))
                    .and_then(|()| {
                        identity(&folder.join(&dir))
                            .ok_or_else(|| Error::OpenError(format!("{dir} is not a folder")))
                    })
            } else {
                Err(Error::OpenError(
                    "the session's folder is not where it was made".to_string(),
                ))
            };
            part_id = made.as_ref().ok().copied();
            let started = made
                .and_then(|_| link.headset.record(&folder.join(&dir), None))
                .and_then(|handle| {
                    // Counted like every marker; left out when only the place of
                    // `session end` is left.
                    if self.markers + 1 < self.limits.markers {
                        let label =
                            task_marker(self.current_task().and_then(|t| t.label.as_deref()));
                        handle.mark_at_start(&label)?;
                        self.markers += 1;
                    }
                    Ok(handle)
                });
            match started {
                Ok(handle) => recording = Some(handle),
                Err(e) => {
                    recorded = false;
                    self.note_save_error(
                        &format!("The recording in {dir} could not be started"),
                        &e,
                    );
                }
            }
        }
        self.session.parts.push(Part {
            dir,
            began_unix: link.began_unix,
            first_session_sample: first,
            gap_before_s: link.gap_s.unwrap_or(0.0),
            new_baseline,
            baseline_end_s: None,
            samples: None,
            lost: None,
            unused_rows_at_end: 0,
            recorded,
            jumps: Vec::new(),
        });
        self.lost_at_s = None;
        self.shift = first;
        if new_baseline {
            self.new_analysis(first);
        } else {
            self.phase = self.phase_before;
        }
        self.trace.restart(first);
        let stream = link.headset.stream(STREAM_CHUNKS);
        self.live = Some(Live {
            part_id,
            headset: Some(link.headset),
            stream,
            recording,
            read_end: 0,
            lost: 0,
            advance_pending: !new_baseline,
            last_arrival_s: None,
            idle_seen: false,
        });
        self.write_session();
        self.send_link(LinkState::Connected, None);
        self.send_session();
    }

    /// One step of waiting for the link: ask the source, and listen for commands for a
    /// quarter of a second. Returns the reply channel of an `End`.
    fn reconnect(&mut self) -> Option<(EndedBy, Sender<SessionSummary>)> {
        // The session's time goes on while there is no link.
        if let Some(lost_at_s) = self.lost_at_s {
            let now_s = self.end_position() as f64 / RATE + (self.source.now_s() - lost_at_s);
            if self.planned_s.is_some_and(|p| now_s >= f64::from(p)) {
                self.ending = Some(EndedBy::PlannedLength);
                return None;
            }
            if now_s >= self.limits.session_s {
                self.end_at_limit("it had reached the longest a session can last".to_string());
                return None;
            }
        }
        match self.source.next() {
            Next::Finished => {
                self.ending = Some(EndedBy::SourceEnded);
                None
            }
            Next::Link(link) => {
                if self.session.parts.len() >= self.limits.parts {
                    drop(link);
                    self.end_at_limit(format!(
                        "it had the most parts a session can hold ({})",
                        self.limits.parts
                    ));
                } else {
                    self.on_link(link);
                }
                None
            }
            Next::Wait(reason) => {
                if !self.waiting {
                    self.waiting = true;
                    self.phase = Phase::Reconnecting;
                    self.send_session();
                }
                if self.said_at.is_none_or(|at| at.elapsed() >= SAY_WAIT) {
                    self.said_at = Some(Instant::now());
                    self.send_link(LinkState::Reconnecting, Some(reason));
                }
                match self.commands.recv_timeout(LINK_WAIT) {
                    Ok(command) => self.answer(command),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                    // No one can send a command any more: only wait.
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        std::thread::sleep(LINK_WAIT);
                        None
                    }
                }
            }
        }
    }

    /// A chunk came after a silence that looks longer than the packet counter can express.
    /// Take the chunks that come at once with it: when the link's reader had only been held
    /// up, they hold the samples of the silence. Returns those chunks, whether the silence
    /// stays unaccounted for, and what ended the taking if it was not a pause.
    fn take_backlog(&mut self, first: &Chunk, gap_s: f64) -> (Vec<Chunk>, bool, Option<Wait>) {
        let mut held = Vec::new();
        let mut positions = first.data.len() as u64 + first.lost;
        let began = Instant::now();
        let mut ended = None;
        while unexplained_is_long(gap_s, positions) && began.elapsed() < BACKLOG_WAIT {
            let Some(live) = self.live.as_mut() else {
                break;
            };
            match live.stream.next_timeout(Duration::from_millis(5)) {
                Wait::Item(Ok(chunk)) => {
                    positions += chunk.data.len() as u64 + chunk.lost;
                    held.push(chunk);
                }
                Wait::TimedOut => break,
                other => {
                    ended = Some(other);
                    break;
                }
            }
        }
        // The chunks taken while looking also took time.
        let waited_s = began.elapsed().as_secs_f64() * self.source.speed();
        let long = unexplained_is_long(gap_s + waited_s, positions);
        (held, long, ended)
    }

    /// One chunk taken from the stream as it came. Returns what ended the stream, if
    /// looking at the chunks behind this one found its end.
    fn take_chunk(&mut self, chunk: Chunk) -> Option<Wait> {
        let now = self.source.now_s();
        let gap_s = self.clock_gap(now).filter(|gap_s| {
            let rows = chunk.data.len() as u64;
            matches!(inside_link(chunk.lost, *gap_s, rows), GapKind::Long { .. })
        });
        let Some(gap_s) = gap_s else {
            self.on_chunk(chunk, Some(now), true);
            return None;
        };
        let (held, long, ended) = self.take_backlog(&chunk, gap_s);
        self.on_chunk(chunk, Some(now), long);
        for chunk in held {
            self.on_chunk(chunk, None, false);
        }
        ended
    }

    fn run(mut self) {
        self.send_link(LinkState::Connected, None);
        self.send_session();
        let mut asked_to_end = None;
        while self.ending.is_none() {
            if let Some((by, reply)) = self.answer_commands() {
                asked_to_end = Some(reply);
                self.ending = Some(by);
                break;
            }
            let Some(live) = self.live.as_mut() else {
                if let Some((by, reply)) = self.reconnect() {
                    asked_to_end = Some(reply);
                    self.ending = Some(by);
                }
                continue;
            };
            let next = match live.stream.next_timeout(CHUNK_WAIT) {
                Wait::Item(Ok(chunk)) => self.take_chunk(chunk),
                other => Some(other),
            };
            match next {
                None | Some(Wait::Item(Ok(_))) => {}
                Some(Wait::Item(Err(e))) => self.on_lost(&e),
                Some(Wait::End) => {
                    self.on_lost(&Error::Disconnected("the stream ended".to_string()));
                }
                Some(Wait::TimedOut) => {
                    if let Some(live) = self.live.as_mut() {
                        live.idle_seen = true;
                    }
                }
            }
            // The analyzer refused the signal: the part ends as when the link is lost.
            if let Some(reason) = self.refused.take() {
                self.lose_link(reason);
            }
        }
        let summary = self.finish(self.ending.unwrap_or(EndedBy::SourceEnded));
        if let Some(reply) = asked_to_end {
            let _ = reply.send(summary.clone());
        }
        // Commands that came in while the session was ending.
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::SwitchTask(_, reply) => {
                    let _ = reply.send(Err(NO_SESSION.to_string()));
                }
                Command::AddMarker(_, reply) => {
                    let _ = reply.send(Err(NO_SESSION.to_string()));
                }
                Command::SwitchTaskAt(..) => {}
                Command::End(_, reply) => {
                    let _ = reply.send(summary.clone());
                }
            }
        }
    }
}
