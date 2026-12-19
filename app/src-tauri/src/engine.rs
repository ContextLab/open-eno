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
use std::time::Duration;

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

use crate::session_files::{
    folder_name, new_folder, part_dir, session_id, write_session, EndedBy, Measure, MetricsLog,
    Part, SampleRef, Scores, Seconds, SessionFile, TaskStretch, FORMAT, METRICS_FILE, SESSION_FILE,
    VERSION,
};
use crate::settings::Settings;
use crate::source::{Next, Source};
use crate::summary::{self, LongestBoth, TaskTotals};

/// Samples a second.
const RATE: f64 = 250.0;
/// Chunks the engine's stream holds before the library drops any: ten minutes of signal.
const STREAM_CHUNKS: usize = 6000;
/// How long the thread waits for a chunk before it looks for commands again.
const CHUNK_WAIT: Duration = Duration::from_millis(100);
/// Samples in one `trace` event, and in one of its points.
const TRACE_SAMPLES: usize = 125;
const TRACE_SAMPLES_PER_POINT: u32 = 5;
/// The longest task label or marker text, in characters.
const LABEL_MOST_CHARS: usize = 60;

/// What a command says when no session is running.
pub const NO_SESSION: &str = "No session is running.";
/// What a command that needs the link says while it is lost.
pub const NOT_CONNECTED: &str = "The headset is not connected. Try again when the signal is back.";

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
    pub seconds: Seconds,
    pub saved: bool,
    pub save_error: Option<String>,
    pub ended_by: Option<EndedBy>,
}

/// Everything the engine sends.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Link(LinkEvent),
    Contact(ContactEvent),
    Trace(TraceEvent),
    Metrics(Box<Metrics>),
    Session(SessionEvent),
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
    End(Sender<SessionSummary>),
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
struct Trace {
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
    fn new(mains: Mains, first_sample: u64) -> Trace {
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
    fn feed(&mut self, first_sample: u64, lost: u64, rows: &[[f64; 4]]) -> Vec<TraceEvent> {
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

/// The link the session is on.
struct Live {
    /// `None` once the engine has closed it.
    headset: Option<Headset>,
    stream: Stream,
    /// The part's recording, when the session is saved.
    recording: Option<RecordingHandle>,
    /// The part's own sample position after the last chunk read.
    read_end: u64,
    /// Samples the chunks read so far said were lost.
    lost: u64,
}

/// The state of the engine's thread.
struct Worker {
    source: Source,
    sink: Sink,
    commands: Receiver<Command>,
    shared: Arc<Shared>,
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
    /// Every line so far, as `metrics.jsonl` holds it.
    lines: Vec<Value>,
    seconds: Seconds,
    progress: BaselineProgress,
    phase: Phase,
    /// The session second of the newest line.
    second: u64,
    /// Set when the session is to end.
    ending: Option<EndedBy>,
}

impl Engine {
    /// Start a session on the first link of `source`.
    ///
    /// The session is saved when `args.save` and the source may be saved: the session folder
    /// is made under `sessions_dir` with `part-01` in it, and the recording begins at the
    /// link's first byte. A failure is a sentence, and a folder this call made is removed.
    pub fn start(
        mut source: Source,
        args: StartArgs,
        settings: &Settings,
        sessions_dir: &Path,
        sink: Sink,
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
            }],
            tasks: Vec::new(),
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
                let mark = |label: &str| {
                    handle
                        .mark(label)
                        .map_err(|e| cannot("a marker could not be placed", e.to_string()))
                };
                mark("session start")?;
                let at = mark(&task_marker(task.as_deref()))?;
                session.library_version = open_eno::replay::read_recording(&path.join(part_dir(1)))
                    .map(|r| r.meta.library_version)
                    .unwrap_or_default();
                session.tasks = vec![first_stretch(task.clone(), at)];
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
            let at = link.headset.sample_index();
            session.tasks = vec![first_stretch(task.clone(), at)];
        }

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
            baseline_s: settings.baseline_s,
            planned_s: args.planned_s,
            measure: settings.measure,
            session,
            folder,
            metrics,
            save_error: None,
            live: Some(Live {
                headset: Some(link.headset),
                stream,
                recording,
                read_end: 0,
                lost: 0,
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
        match self.ask(Command::End) {
            Some(summary) => Ok(summary),
            // The session ended by itself in the meantime.
            None => Ok(self.wait()),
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

/// The first stretch of a session: it counts from the session's first sample, and its
/// `start` is where its marker lies in the recording.
fn first_stretch(label: Option<String>, sample: u64) -> TaskStretch {
    TaskStretch {
        label,
        start: SampleRef { part: 1, sample },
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
        self.send(Event::Session(SessionEvent {
            id: self.session.id.clone(),
            phase: self.phase,
            second: self.second,
            task: task.and_then(|t| t.label.clone()),
            task_s: task.map_or(0.0, |t| (self.second as f64 - t.start_s).max(0.0)),
            baseline: self.progress,
            seconds: self.seconds,
            saved: self.folder.is_some(),
            save_error: self.save_error.clone(),
            ended_by: self.session.ended_by,
        }));
    }

    /// Keep the first thing that went wrong while saving.
    fn note_save_error(&mut self, what: &str, why: &dyn std::fmt::Display) {
        if self.save_error.is_none() {
            let sentence = format!("{what}: {why}. The session is no longer being saved whole.");
            self.save_error = Some(match &self.folder {
                Some(folder) => scrub(&sentence, folder),
                None => sentence,
            });
        }
    }

    /// Rewrite `session.json`, when the session is saved.
    fn write_session(&mut self) {
        if let Some(folder) = &self.folder {
            if let Err(e) = write_session(folder, &self.session) {
                self.note_save_error(&format!("{SESSION_FILE} could not be written"), &e);
            }
        }
    }

    /// Place a marker at the newest sample of the part: in the recording when the session
    /// is saved, otherwise only counted. Returns the part's sample.
    fn mark(&mut self, label: &str) -> Result<u64, String> {
        let live = self.live.as_ref().ok_or(NOT_CONNECTED)?;
        match (&live.recording, &live.headset) {
            // The recording closes when the link drops: the marker has no sample to sit on.
            (Some(recording), _) => recording.mark(label).map_err(|_| NOT_CONNECTED.to_string()),
            (None, Some(headset)) => Ok(headset.sample_index()),
            (None, None) => Err(NOT_CONNECTED.to_string()),
        }
    }

    /// The session time of `sample` of the current part.
    fn session_s(&self, sample: u64) -> f64 {
        (self.shift + sample) as f64 / RATE
    }

    fn switch_task(&mut self, label: Option<String>) -> Result<TaskStretch, String> {
        if self.live.is_none() {
            return Err(NOT_CONNECTED.to_string());
        }
        let label = clean_label(label)?;
        if let Some(current) = self.current_task() {
            if current.label == label {
                return Ok(current.clone());
            }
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
            return Err(NOT_CONNECTED.to_string());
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

    /// Answer the commands that are waiting. Returns the reply channel of an `End`, which
    /// is answered once the session has ended.
    fn answer_commands(&mut self) -> Option<Sender<SessionSummary>> {
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::SwitchTask(label, reply) => {
                    let _ = reply.send(self.switch_task(label));
                }
                Command::AddMarker(text, reply) => {
                    let _ = reply.send(self.add_marker(&text));
                }
                Command::End(reply) => return Some(reply),
            }
        }
        None
    }

    /// One line of the analyzer: placed on the session timeline, saved, counted and sent.
    fn on_line(&mut self, mut line: Metrics) {
        let own_second = line.second;
        if self.offset_s > 0 {
            line.second += self.offset_s;
            if let Some(links) = line.links.as_mut() {
                links.window_end_s += self.offset_s;
            }
        }
        if let Some(log) = self.metrics.as_mut() {
            if let Err(e) = log.append(&line) {
                self.note_save_error(&format!("{METRICS_FILE} could not be written"), &e);
            }
        }
        let value = serde_json::to_value(&line).unwrap_or(Value::Null);
        summary::add_line(&mut self.seconds, &value);
        self.lines.push(value);
        self.second = line.second;
        if line.in_baseline && line.focus.is_some() {
            self.progress.readings_s += 1;
        }
        if line.baseline.is_some() {
            self.progress.closed_at_s = Some(line.second);
            // Placed when the engine learns of it; the exact second is in `session.json`.
            let _ = self.mark("baseline end");
            let first_part = self.session.parts.len() == 1;
            if let Some(part) = self.session.parts.last_mut() {
                part.baseline_end_s = Some(line.second);
            }
            if first_part {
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
    }

    /// One chunk of the stream: to the analyzer on the session timeline, and to the traces.
    fn on_chunk(&mut self, chunk: Chunk) {
        if let Some(live) = self.live.as_mut() {
            let before = chunk.first_sample.saturating_sub(live.read_end);
            let inside = chunk.lost.saturating_sub(before);
            live.read_end = chunk.first_sample + chunk.data.len() as u64 + inside;
            live.lost += chunk.lost;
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
        match self.analyzer.push_chunk(&placed) {
            Ok(lines) => {
                for line in lines {
                    self.on_line(line);
                }
            }
            Err(e) => self.note_save_error("The analysis refused a stretch of the signal", &e),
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
            let _ = self.mark("session end");
        }
        if let Some(headset) = self.live.as_mut().and_then(|live| live.headset.take()) {
            // Stops the reader: the rows not yet cut come as a last chunk, the recording
            // is closed, then the stream ends.
            let _ = headset.close();
        }
        // Every complete recorded second gets its line.
        while let Some(item) = self.live.as_mut().and_then(|live| live.stream.next()) {
            if let Ok(chunk) = item {
                self.on_chunk(chunk);
            }
        }
        let Some(live) = self.live.take() else {
            return;
        };
        let (mut samples, mut lost) = (live.read_end, live.lost);
        if let Some(recording) = live.recording {
            match recording.close() {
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
        self.session.finished = true;
        self.session.ended_by = Some(ended_by);
        self.session.actual_s = Some(actual_s);
        self.session.seconds = Some(self.seconds);
        self.session.scores = Some(summary::scores(&self.lines));
        self.write_session();
        self.metrics = None;
        self.phase = Phase::Ended;
        self.send_session();
        self.send_link(LinkState::Ended, None);
        let summary = self.summary(ended_by, actual_s);
        *lock(&self.shared.summary) = Some(summary.clone());
        self.shared.ended.notify_all();
        summary
    }

    /// The link was lost.
    fn on_lost(&mut self, _error: Error) {
        self.close_part(false);
        self.ending = Some(EndedBy::SourceEnded);
    }

    fn run(mut self) {
        self.send_link(LinkState::Connected, None);
        self.send_session();
        let mut asked_to_end = None;
        while self.ending.is_none() {
            if let Some(reply) = self.answer_commands() {
                asked_to_end = Some(reply);
                self.ending = Some(EndedBy::User);
                break;
            }
            let Some(live) = self.live.as_mut() else {
                self.ending = Some(EndedBy::SourceEnded);
                break;
            };
            match live.stream.next_timeout(CHUNK_WAIT) {
                Wait::Item(Ok(chunk)) => self.on_chunk(chunk),
                Wait::Item(Err(e)) => self.on_lost(e),
                Wait::End => self.on_lost(Error::Disconnected("the stream ended".to_string())),
                Wait::TimedOut => {}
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
                Command::End(reply) => {
                    let _ = reply.send(summary.clone());
                }
            }
        }
        // The source is kept until here so that its clock outlives the session.
        let _ = &self.source;
    }
}
