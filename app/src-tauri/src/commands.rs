//! The commands the page calls and the events it receives.
//!
//! One place holds the source that was opened, its preview and the engine of the running or
//! last session. The page asks; a failure is a sentence. Events go out under the names
//! `link`, `contact`, `trace`, `metrics` and `session`.
//!
//! The page never names a place on the disk. What each command takes, and how it is
//! confined:
//!
//! |Command|Takes from the page|Confined by|
//! |-|-|-|
//! |`load_settings`|nothing|reads the app's own settings file|
//! |`save_settings`|the settings|the sessions folder in them must be the stored one; the numbers are checked|
//! |`choose_sessions_folder`|nothing|the folder comes from the system's folder chooser|
//! |`use_default_sessions_folder`|nothing|sets the folder back to the default|
//! |`open_replay`|a speed|the folder comes from the folder chooser and is checked by [`recording_to_play`] before anything in it is played|
//! |`set_replay_speed`|a speed|plays the recording that is already open and checked; no folder is named|
//! |`current_state`|nothing|answers the newest events and the open recording's description; no path|
//! |`start_session`|kind, planned length, task label, whether to save, sound settings|the label is at most 60 characters without control characters; the sound settings are stored as data|
//! |`switch_task`, `add_marker`|a label, a text|as the task label|
//! |`end_session`|nothing||
//! |`list_sessions`|nothing|reads the sessions folder as untrusted input ([`crate::log`])|
//! |`read_session`|an id|one plain name of a folder in the sessions folder ([`crate::log::check_id`]); the folder is read as untrusted input|
//! |`export_csv`|nothing|the file's place comes from the system's save panel; nothing is written through a link|
//! |`reveal`|an id, or nothing for the sessions folder|as `read_session`'s id; only a real folder inside the sessions folder is shown|
//!
//! In a self-test run only, four more: `selftest_scenario` (the file the test named in the
//! environment), `selftest_source` and `selftest_open_replay` (the recordings that file
//! names; the page passes none), and `selftest_export_csv` (a plain file name ending in
//! `.csv`, written inside the run's own folder).

use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use open_eno::analysis::filter::Mains;
use open_eno::analysis::pipeline::{Analyzer, Config};
use open_eno::analysis::state::SessionKind;
use open_eno::headset::Wait;
use open_eno::record::Marker;
use serde::Serialize;
use serde_json::Value;
use tauri::ipc::Invoke;
use tauri::{AppHandle, Emitter, Manager};

use crate::chooser;
use crate::engine::{
    ContactEvent, Engine, Event, LinkEvent, LinkState, MarkerPlaced, SessionStarted,
    SessionSummary, Sink, StartArgs, Trace, NO_SESSION, REPLAY_ENDED, STREAM_CHUNKS,
};
use crate::log::{self, CsvWritten, SessionDetail, SessionList, CSV_FILE};
use crate::session_files::{folder_name, part_dir, Limits, TaskStretch, SESSION_FILE};
use crate::settings::{self, Places, Settings};
use crate::source::{load_recording, Link, Loaded, Next, ReplaySpec, Source};

/// The environment variable that names a self-test run's folder.
const SELFTEST: &str = "OPEN_ENO_APP_SELFTEST";
/// The environment variable that names a self-test run's scenario file.
const SCENARIO: &str = "OPEN_ENO_APP_SELFTEST_SCENARIO";

/// Self-test pages of the session engine, beside those `selftest.rs` lists.
pub const SELFTEST_PAGES: [&str; 1] = ["selftest-session.html"];

/// What a command says when a source is opened while a session runs.
pub const SESSION_RUNNING: &str = "A session is running. End it first.";
/// What `start_session` says while a session runs.
pub const ALREADY_RUNNING: &str = "A session is already running.";
/// What `save_settings` says when the page asks for another sessions folder.
pub const SESSIONS_FOLDER_BY_CHOOSER: &str =
    "The sessions folder is chosen with the folder chooser.";
/// What `selftest_export_csv` says to a name that is not a plain `.csv` name.
pub const NOT_A_CSV_NAME: &str = "The file's name must be a plain name that ends with .csv.";
/// What `start_session` says with no source.
pub const NOTHING_CONNECTED: &str = "Nothing is connected. Open a recording first.";

/// What `open_replay` tells about the recording it opened.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReplayInfo {
    /// The folder's name, never its path.
    pub name: String,
    pub seconds: f64,
    /// Sample positions, lost ones counted, as the bytes decode.
    pub samples: u64,
    pub lost: u64,
    /// False when the recording was cut short (the program that made it did not close it).
    pub finished: bool,
    pub markers: Vec<Marker>,
    pub speed: f64,
}

/// A source being watched before a session: its first link's contact and traces.
struct Preview {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Preview {
    /// Stream `link` to `sink` until it ends or the preview is ended. Nothing is written.
    fn start(link: Link, source: &'static str, mains: Mains, sink: Sink) -> Preview {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let event = |state, reason| {
                Event::Link(LinkEvent {
                    source: source.to_string(),
                    state,
                    reason,
                    part: 0,
                })
            };
            sink(event(LinkState::Connected, None));
            let mut stream = link.headset.stream(STREAM_CHUNKS);
            // Used only for the contact classes of each second.
            let mut analyzer =
                Analyzer::new(Config::new(SessionKind::RecordOnly).with_mains(mains));
            let mut trace = Trace::new(mains, 0);
            while !stopped.load(Ordering::SeqCst) {
                match stream.next_timeout(Duration::from_millis(100)) {
                    Wait::Item(Ok(chunk)) => {
                        for points in trace.feed(chunk.first_sample, chunk.lost, &chunk.data) {
                            sink(Event::Trace(points));
                        }
                        for line in analyzer.push_chunk(&chunk).unwrap_or_default() {
                            sink(Event::Contact(ContactEvent {
                                second: line.second,
                                contact: line.contact,
                            }));
                        }
                    }
                    Wait::Item(Err(_)) | Wait::End => {
                        let reason = (source == "replay").then(|| REPLAY_ENDED.to_string());
                        sink(event(LinkState::Ended, reason));
                        break;
                    }
                    Wait::TimedOut => {}
                }
            }
            drop(stream);
            let _ = link.headset.close();
        });
        Preview {
            stop,
            thread: Some(thread),
        }
    }

    /// End the preview and wait until its link is closed.
    fn end(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    /// End the preview and wait at most `within` for its link to close; after that it is
    /// left to end by itself.
    fn end_within(mut self, within: Duration) {
        self.stop.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + within;
        if let Some(thread) = self.thread.take() {
            while !thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

/// The source that was opened, its preview, and the engine of the running or last session.
///
/// The lock on it is held only to look and to change what it holds: nothing that waits (the
/// end of a preview, the start or the end of a session, a file) is done while it is held.
struct Hub {
    source: Option<Source>,
    preview: Option<Preview>,
    engine: Option<Arc<Engine>>,
    /// A session is being started: until it runs or its start has failed, nothing else is
    /// opened or started.
    starting: bool,
}

static HUB: Mutex<Hub> = Mutex::new(Hub {
    source: None,
    preview: None,
    engine: None,
    starting: false,
});

/// Set when the app is quitting: no event goes to the page any more.
static QUITTING: AtomicBool = AtomicBool::new(false);

/// How long the app waits at a quit for the running session to end: closing a long
/// recording writes its BDF file, which takes seconds.
pub const QUIT_WAIT: Duration = Duration::from_secs(10);

/// What `start_session` says once the app is quitting.
pub const QUITTING_NOW: &str = "The app is quitting.";
/// In a self-test run: milliseconds to wait at a quit instead of [`QUIT_WAIT`].
const QUIT_WAIT_MS: &str = "OPEN_ENO_APP_SELFTEST_QUIT_WAIT_MS";

fn quit_wait() -> Duration {
    selftest_dir()
        .and_then(|_| std::env::var(QUIT_WAIT_MS).ok())
        .and_then(|ms| ms.parse().ok())
        .map_or(QUIT_WAIT, Duration::from_millis)
}

/// End the running session because the app is quitting or its window was closed, waiting
/// at most [`QUIT_WAIT`] for its files. A session that has not ended by then is left as it
/// is on the disk, which the Log reads as an unfinished session.
///
/// A quit and a start exclude each other: from the first line here no session is started
/// any more, and a start that was already under way is waited for (within the same time)
/// and its session ended. Called again (the app asks to exit, then exits), it tries once
/// more to end a session that had not ended the first time.
pub fn end_for_quit() {
    QUITTING.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + quit_wait();
    let (engine, preview) = loop {
        {
            let mut hub = hub();
            if !hub.starting || Instant::now() >= deadline {
                hub.source = None;
                break (hub.engine.clone(), hub.preview.take());
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    if let Some(engine) = engine {
        let _ = engine.quit(deadline.saturating_duration_since(Instant::now()));
    }
    if let Some(preview) = preview {
        preview.end_within(Duration::from_secs(1));
    }
}

/// The plugin that ends the session when the app quits or its last window is closed.
pub fn quit_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("open-eno-session")
        .on_event(|_app, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                end_for_quit();
            }
        })
        .build()
}

fn hub() -> MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Hub {
    /// Whether a session runs or is being started.
    fn running(&self) -> bool {
        self.starting || self.engine.as_ref().is_some_and(|e| e.is_running())
    }
}

/// The engine of the running or last session, to ask outside the lock.
fn engine() -> Result<Arc<Engine>, String> {
    hub().engine.clone().ok_or_else(|| NO_SESSION.to_string())
}

/// The folder of a self-test run, when this is one.
fn selftest_dir() -> Option<PathBuf> {
    std::env::var_os(SELFTEST)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
}

/// Where the settings file is and where sessions go by default: in a self-test run inside
/// the run's folder, so that no test touches the person's own files.
fn places(app: &AppHandle) -> Result<Places, String> {
    if let Some(dir) = selftest_dir() {
        return Ok(Places {
            settings_file: dir.join("settings.json"),
            default_sessions_dir: dir.join("sessions"),
        });
    }
    let config = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("The folder for the app's settings could not be found: {e}."))?;
    let documents = app
        .path()
        .document_dir()
        .map_err(|e| format!("The Documents folder could not be found: {e}."))?;
    Ok(Places {
        settings_file: config.join("settings.json"),
        default_sessions_dir: documents.join("open-eno"),
    })
}

/// The settings in use and the folder sessions are saved in.
fn in_use(app: &AppHandle) -> Result<(Settings, PathBuf), String> {
    let places = places(app)?;
    let settings = settings::load(&places);
    let sessions = settings::sessions_dir(&places, &settings);
    Ok((settings, sessions))
}

/// The newest of what the page is sent, kept so that a page that missed events (a hidden
/// page can be held back whole for minutes) can ask where things stand. Its lock is held
/// only to put one value in or to copy them out. It may be taken while the hub's is held
/// (`set_replay_speed` and `current_state` do); the hub's is never taken while this one is
/// held, so the two cannot wait on each other.
#[derive(Default)]
struct Latest {
    source: Option<ReplayInfo>,
    link: Option<Value>,
    contact: Option<Value>,
    metrics: Option<Value>,
    session: Option<Value>,
    /// What `start_session` answered for the session of `session`, with what it was asked.
    started: Option<Value>,
}

static LATEST: Mutex<Latest> = Mutex::new(Latest {
    source: None,
    link: None,
    contact: None,
    metrics: None,
    session: None,
    started: None,
});

fn latest() -> MutexGuard<'static, Latest> {
    LATEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where things stand: what [`current_state`] answers.
#[derive(Debug, Clone, Serialize)]
pub struct CurrentState {
    /// The recording that is open, as `open_replay` described it.
    pub source: Option<ReplayInfo>,
    /// Whether a session on the open source may be saved (one on a recording opened for
    /// viewing is not).
    pub may_save: bool,
    /// The payload of the last `link` event.
    pub link: Option<Value>,
    /// The payload of the last `contact` event.
    pub contact: Option<Value>,
    /// The last `metrics` line of the running or last session.
    pub metrics: Option<Value>,
    /// The payload of the last `session` event.
    pub session: Option<Value>,
    /// Whether a session is running now.
    pub running: bool,
    /// For the running or last session: what `start_session` answered, with the `kind`,
    /// `planned_s` and whether sound settings were given (`with_sound`). A page that loads
    /// while a session runs shows the session from this.
    pub started: Option<Value>,
}

/// A sink that sends every event to the page under the event's name, and keeps the newest
/// of each kind but the traces for [`current_state`].
fn sink(app: &AppHandle) -> Sink {
    let app = app.clone();
    Box::new(move |event| {
        if QUITTING.load(Ordering::SeqCst) {
            return;
        }
        let payload = event.payload();
        {
            let mut latest = latest();
            match &event {
                Event::Link(_) => latest.link = Some(payload.clone()),
                Event::Contact(_) => latest.contact = Some(payload.clone()),
                Event::Metrics(_) => latest.metrics = Some(payload.clone()),
                Event::Session(_) => latest.session = Some(payload.clone()),
                Event::Trace(_) => {}
            }
        }
        let _ = app.emit(event.name(), payload);
    })
}

/// Where things stand now: the open recording, and the newest `link`, `contact`, `metrics`
/// and `session` payloads. The page asks when it loads and when it becomes visible again,
/// since it may have missed events. No path is in the answer.
#[tauri::command]
pub fn current_state() -> CurrentState {
    let (may_save, running) = {
        let hub = hub();
        (
            hub.source.as_ref().is_some_and(Source::may_save),
            hub.engine
                .as_ref()
                .is_some_and(|engine| engine.is_running()),
        )
    };
    let latest = latest();
    CurrentState {
        running,
        started: latest.started.clone(),
        source: latest.source.clone(),
        may_save,
        link: latest.link.clone(),
        contact: latest.contact.clone(),
        metrics: latest.metrics.clone(),
        session: latest.session.clone(),
    }
}

fn mains(settings: &Settings) -> Mains {
    if settings.mains_hz == 50 {
        Mains::Hz50
    } else {
        Mains::Hz60
    }
}

/// The recording folder to play for what the person chose: the folder itself when it is a
/// recording, `part-01` of a session folder, and a sentence for anything else.
///
/// What was chosen is input that cannot be trusted. Nothing in it is opened before
/// [`check_recording`] has passed: real folders and plain files only, no links, within the
/// sizes a recording of 24 hours can have. Of a session folder the first part is played
/// under the name the app gives it, never a name taken from the session's files.
pub fn recording_to_play(chosen: &Path) -> Result<PathBuf, String> {
    to_play(chosen).map(|(folder, _)| folder)
}

/// [`recording_to_play`], with the recording as it was checked and read.
fn to_play(chosen: &Path) -> Result<(PathBuf, Loaded), String> {
    let name = folder_name(chosen);
    let exists = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    let plain_file =
        |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file());
    match std::fs::symlink_metadata(chosen) {
        Err(_) => return Err(format!("There is no folder named {name}.")),
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "{name} is a link to another place and is not opened."
            ))
        }
        Ok(meta) if meta.file_type().is_file() => {
            return Err(format!("{name} is a file, not a recording folder."))
        }
        Ok(meta) if !meta.file_type().is_dir() => return Err(format!("{name} is not a folder.")),
        Ok(_) => {}
    }
    if exists(&chosen.join("raw.bin")) || exists(&chosen.join("meta.json")) {
        let loaded = load_recording(chosen)?;
        return Ok((chosen.to_path_buf(), loaded));
    }
    let first = chosen.join(part_dir(1));
    if plain_file(&chosen.join(SESSION_FILE)) && exists(&first) {
        let loaded = load_recording(&first)?;
        return Ok((first, loaded));
    }
    Err(format!(
        "The folder {name} is not a recording: it has no raw.bin and meta.json."
    ))
}

/// Make `source` the source, describe its first part and start its preview. The
/// recordings were checked and read, once, before this; the first link is started here, and
/// the shared state is taken only to put the new source in place of the old.
fn open(app: &AppHandle, name: String, mut source: Source) -> Result<ReplayInfo, String> {
    if hub().running() {
        return Err(SESSION_RUNNING.to_string());
    }
    let first = source.first();
    let info = ReplayInfo {
        name,
        seconds: first.counts.positions as f64 / 250.0,
        samples: first.counts.positions,
        lost: first.counts.lost,
        finished: first.finished,
        markers: first.markers.clone(),
        speed: source.speed(),
    };
    let (settings, _) = in_use(app)?;
    let link = match source.next() {
        Next::Link(link) => link,
        Next::Wait(why) => return Err(why),
        Next::Finished => return Err("The recording has nothing to play.".to_string()),
    };
    let preview = Preview::start(link, source.kind(), mains(&settings), sink(app));
    let old = {
        let mut hub = hub();
        if hub.running() {
            // A session was started in the meantime: it keeps the source it began on.
            drop(hub);
            preview.end();
            return Err(SESSION_RUNNING.to_string());
        }
        hub.source = Some(source);
        hub.preview.replace(preview)
    };
    latest().source = Some(info.clone());
    if let Some(old) = old {
        old.end();
    }
    Ok(info)
}

/// The stored settings.
#[tauri::command]
pub fn load_settings(app: AppHandle) -> Result<Settings, String> {
    Ok(settings::load(&places(&app)?))
}

/// Store `settings`; answers them as stored. The page cannot change where sessions are
/// saved: the sessions folder in `settings` must be the one already stored.
#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let places = places(&app)?;
    if settings.sessions_dir != settings::load(&places).sessions_dir {
        return Err(SESSIONS_FOLDER_BY_CHOOSER.to_string());
    }
    settings::save(&places, &settings)
}

/// Let the person choose the folder sessions are saved in, with the system's folder chooser,
/// and store it. Answers the settings as stored, or `None` when the person cancelled.
#[tauri::command(async)]
pub fn choose_sessions_folder(app: AppHandle) -> Result<Option<Settings>, String> {
    let Some(folder) = chooser::choose_folder(&app)? else {
        return Ok(None);
    };
    let folder = folder
        .to_str()
        .ok_or("The folder's name cannot be stored.")?
        .to_string();
    let places = places(&app)?;
    let mut stored = settings::load(&places);
    stored.sessions_dir = Some(folder);
    settings::save(&places, &stored).map(Some)
}

/// Save sessions in the default folder again. Answers the settings as stored.
#[tauri::command]
pub fn use_default_sessions_folder(app: AppHandle) -> Result<Settings, String> {
    let places = places(&app)?;
    let mut stored = settings::load(&places);
    stored.sessions_dir = None;
    settings::save(&places, &stored)
}

/// Play `chosen` for viewing at `speed`, after it has been checked.
fn open_for_viewing(
    app: &AppHandle,
    chosen: &Path,
    speed: Option<f64>,
) -> Result<ReplayInfo, String> {
    if hub().running() {
        return Err(SESSION_RUNNING.to_string());
    }
    let (recording, loaded) = to_play(chosen)?;
    let spec = ReplaySpec {
        parts: vec![recording],
        speed: speed.unwrap_or(1.0),
        gap_s: 0.0,
        as_link: false,
    };
    open(app, folder_name(chosen), Source::of(spec, vec![loaded])?)
}

/// Let the person choose a recording folder with the system's folder chooser, open it for
/// viewing and start its preview. `None` when the person cancelled. The page names no
/// folder.
#[tauri::command(async)]
pub fn open_replay(app: AppHandle, speed: Option<f64>) -> Result<Option<ReplayInfo>, String> {
    if hub().running() {
        return Err(SESSION_RUNNING.to_string());
    }
    let Some(chosen) = chooser::choose_folder(&app)? else {
        return Ok(None);
    };
    open_for_viewing(&app, &chosen, speed).map(Some)
}

/// Play the open recording from its beginning at another speed, and start its preview
/// again. The recording is the one already opened and checked: nothing is read again and
/// the page names no folder.
#[tauri::command(async)]
pub fn set_replay_speed(app: AppHandle, speed: f64) -> Result<ReplayInfo, String> {
    let (name, source) = {
        let hub = hub();
        if hub.running() {
            return Err(SESSION_RUNNING.to_string());
        }
        let source = hub
            .source
            .as_ref()
            .ok_or_else(|| NOTHING_CONNECTED.to_string())?
            .at_speed(speed)?;
        let name = latest()
            .source
            .as_ref()
            .map_or_else(|| source.name(), |info| info.name.clone());
        (name, source)
    };
    open(&app, name, source)
}

/// Start a session on the source that was opened, played from its beginning.
#[tauri::command(async)]
pub fn start_session(app: AppHandle, args: StartArgs) -> Result<SessionStarted, String> {
    // One look decides: from here until the session runs or its start has failed, the hub
    // counts as running, so nothing is opened or started in between.
    let (source, preview) = {
        let mut hub = hub();
        // Looked at under the lock a quit takes before it looks for a start under way.
        if QUITTING.load(Ordering::SeqCst) {
            return Err(QUITTING_NOW.to_string());
        }
        if hub.running() {
            return Err(ALREADY_RUNNING.to_string());
        }
        let source = hub
            .source
            .as_ref()
            .ok_or_else(|| NOTHING_CONNECTED.to_string())?
            .again();
        hub.starting = true;
        (source, hub.preview.take())
    };
    // What is kept of a session before this one is not this session's.
    {
        let mut latest = latest();
        latest.metrics = None;
        latest.session = None;
        latest.started = None;
    }
    let asked = serde_json::json!({
        "kind": args.kind,
        "planned_s": args.planned_s,
        "with_sound": args.sound.is_some(),
    });
    let started = (|| {
        if let Some(preview) = preview {
            preview.end();
        }
        let (settings, sessions) = in_use(&app)?;
        // A self-test run may have asked for a session that reaches its longest length
        // soon; a normal run registers no command that sets this.
        let mut limits = Limits::default();
        let asked = SELFTEST_SESSION_LIMIT_S.swap(0, Ordering::SeqCst);
        if asked > 0 && selftest_dir().is_some() {
            limits.session_s = asked as f64;
        }
        Engine::start_within(source, args, &settings, &sessions, sink(&app), limits)
    })();
    match started {
        Ok((engine, started)) => {
            // The answer is kept with what was asked, for a page that loads later: before
            // the session counts as running, so that a page never sees one without it.
            if let Ok(Value::Object(mut kept)) = serde_json::to_value(&started) {
                if let Value::Object(asked) = asked {
                    kept.extend(asked);
                }
                latest().started = Some(Value::Object(kept));
            }
            {
                let mut hub = hub();
                hub.engine = Some(Arc::new(engine));
                hub.starting = false;
            }
            Ok(started)
        }
        Err(why) => {
            // The source is still the one that was opened: it is shown again as before
            // the start was asked for.
            let again = hub().source.as_ref().map(Source::again);
            let preview = again.and_then(|mut source| {
                let settings = in_use(&app).ok()?.0;
                match source.next() {
                    Next::Link(link) => Some(Preview::start(
                        link,
                        source.kind(),
                        mains(&settings),
                        sink(&app),
                    )),
                    _ => None,
                }
            });
            let mut hub = hub();
            hub.starting = false;
            match preview {
                Some(preview) if hub.source.is_some() => hub.preview = Some(preview),
                // No preview could be started: nothing is left open.
                _ => hub.source = None,
            }
            Err(why)
        }
    }
}

/// Close the current task stretch and begin one with `label`.
#[tauri::command(async)]
pub fn switch_task(label: Option<String>) -> Result<TaskStretch, String> {
    engine()?.switch_task(label)
}

/// Place a marker with `text` at the newest sample.
#[tauri::command(async)]
pub fn add_marker(text: String) -> Result<MarkerPlaced, String> {
    engine()?.add_marker(text)
}

/// End the session; answers its summary (again, when it has already ended).
#[tauri::command(async)]
pub fn end_session() -> Result<SessionSummary, String> {
    engine()?.end()
}

/// The Log: every saved session, newest first.
#[tauri::command(async)]
pub fn list_sessions(app: AppHandle) -> Result<SessionList, String> {
    log::scan(&in_use(&app)?.1)
}

/// One saved session whole.
#[tauri::command(async)]
pub fn read_session(app: AppHandle, id: String) -> Result<SessionDetail, String> {
    log::read(&in_use(&app)?.1, &id)
}

/// Write the CSV of every saved session where the person says, with the system's save
/// panel. `None` when the person cancelled. The page names no place.
#[tauri::command(async)]
pub fn export_csv(app: AppHandle) -> Result<Option<CsvWritten>, String> {
    let sessions = in_use(&app)?.1;
    let Some(out) = chooser::choose_save_file(&app, CSV_FILE)? else {
        return Ok(None);
    };
    log::export_csv(&sessions, Some(&out)).map(Some)
}

/// Show a session's folder, or the sessions folder, in the Finder. Only a real folder
/// inside the sessions folder is shown: the id must be one plain name, and a link is not
/// followed.
#[tauri::command(async)]
pub fn reveal(app: AppHandle, id: Option<String>) -> Result<(), String> {
    let sessions = in_use(&app)?.1;
    let folder = match &id {
        Some(id) => {
            log::check_id(id)?;
            let folder = sessions.join(id);
            let real =
                std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.file_type().is_dir());
            if !real {
                return Err(format!("There is no saved session named {id}."));
            }
            folder
        }
        None => {
            if !sessions.is_dir() {
                return Err(
                    "The sessions folder has not been made yet: no session has been saved."
                        .to_string(),
                );
            }
            sessions
        }
    };
    // The folder is one argument of the program, never part of a command line.
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("The Finder could not be asked to show the folder: {e}."))
}

/// The scenario of a self-test run: the file the test named in the environment.
fn scenario() -> Result<Value, String> {
    let file = std::env::var_os(SCENARIO).ok_or("no scenario file was named")?;
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// In a self-test run: the scenario the test wrote.
#[tauri::command]
pub fn selftest_scenario() -> Result<Value, String> {
    scenario()
}

/// In a self-test run: the recordings the scenario names (`parts`, `speed`, `gap_s`, and
/// `began_unix` to place the session in time), played
/// as the link, so that a session on them may be saved. The page passes no path: with
/// `which` it names one entry of the scenario's `sources` object (each with the same three
/// fields), and a name that is not there is refused.
#[tauri::command(async)]
pub fn selftest_source(app: AppHandle, which: Option<String>) -> Result<ReplayInfo, String> {
    let scenario = scenario()?;
    let entry = match &which {
        None => &scenario,
        Some(key) => scenario["sources"]
            .get(key)
            .ok_or_else(|| format!("The scenario names no source {key}."))?,
    };
    let parts: Vec<PathBuf> = entry["parts"]
        .as_array()
        .ok_or("the scenario names no parts")?
        .iter()
        .filter_map(|part| part.as_str().map(PathBuf::from))
        .collect();
    let name = parts.first().map(|p| folder_name(p)).unwrap_or_default();
    let spec = ReplaySpec {
        parts,
        speed: entry["speed"].as_f64().unwrap_or(1.0),
        gap_s: entry["gap_s"].as_f64().unwrap_or(0.0),
        as_link: true,
    };
    let source = Source::replay(spec)?;
    // A scenario can place its sessions in time, for checks of days and weeks.
    let source = match entry["began_unix"].as_f64() {
        Some(unix) => source.beginning_at(unix),
        None => source,
    };
    open(&app, name, source)
}

/// In a self-test run: what `open_replay` does once the person has chosen a folder, with
/// the folder the scenario names (`path`, `replay_speed`). The page passes no path: with
/// `which` it names one entry of the scenario's `recordings` object, and a name that is not
/// there is refused; `speed` is the page's, as `open_replay`'s is.
#[tauri::command(async)]
pub fn selftest_open_replay(
    app: AppHandle,
    which: Option<String>,
    speed: Option<f64>,
) -> Result<ReplayInfo, String> {
    let scenario = scenario()?;
    let path = match &which {
        None => scenario["path"].as_str(),
        Some(key) => scenario["recordings"].get(key).and_then(Value::as_str),
    }
    .ok_or("the scenario names no such recording")?;
    let speed = speed.or_else(|| scenario["replay_speed"].as_f64());
    open_for_viewing(&app, Path::new(path), speed)
}

/// In a self-test run: begin the task `label` when the session reaches `second`, placed by
/// the session's own position and not by when the page's call arrives.
#[tauri::command]
pub fn selftest_switch_task_at(label: Option<String>, second: u64) -> Result<(), String> {
    engine()?.switch_task_at(label, second);
    Ok(())
}

/// In a self-test run: quit the app as a person does, by the app's own exit (`how` is
/// `"exit"`) or by closing its window (`"close"`).
#[tauri::command]
pub fn selftest_quit(app: AppHandle, how: String) -> Result<(), String> {
    match how.as_str() {
        "exit" => app.exit(0),
        "close" => {
            for window in app.webview_windows().values() {
                window
                    .close()
                    .map_err(|e| format!("The window could not be closed: {e}."))?;
            }
        }
        _ => return Err("how must be exit or close".to_string()),
    }
    Ok(())
}

/// Whether `name` is one plain file name that ends with `.csv`.
fn is_csv_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    let one_plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(part)), None) if part.to_str() == Some(name)
    );
    one_plain
        && !name.starts_with('.')
        && !name.contains(['/', '\\', '\0'])
        && name.len() <= 100
        && name.ends_with(".csv")
        && name.len() > ".csv".len()
}

/// In a self-test run: write the CSV into the run's own folder under `name`, a plain file
/// name that ends with `.csv`. (Outside a self-test run the place comes from the save
/// panel.)
#[tauri::command(async)]
pub fn selftest_export_csv(app: AppHandle, name: String) -> Result<CsvWritten, String> {
    let dir = selftest_dir().ok_or("this is not a self-test run")?;
    if !is_csv_name(&name) {
        return Err(NOT_A_CSV_NAME.to_string());
    }
    let out = dir.join(&name);
    // A name that is taken by anything but a plain file is refused like a bad name.
    if std::fs::symlink_metadata(&out).is_ok_and(|meta| !meta.file_type().is_file()) {
        return Err(NOT_A_CSV_NAME.to_string());
    }
    log::export_csv(&in_use(&app)?.1, Some(&out))
}

/// The folder [`selftest_broken_folder`] makes.
const BROKEN_FOLDER: &str = "broken-session";

/// In a self-test run: put a folder that holds a session file nothing can read into the
/// sessions folder (`present` true), or take it away again. The Log must name it among the
/// folders it left out.
#[tauri::command(async)]
pub fn selftest_broken_folder(app: AppHandle, present: bool) -> Result<(), String> {
    selftest_dir().ok_or("this is not a self-test run")?;
    let folder = in_use(&app)?.1.join(BROKEN_FOLDER);
    if present {
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        std::fs::write(folder.join("session.json"), "{ this is not a session file")
            .map_err(|e| e.to_string())
    } else if folder.is_dir() {
        std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

/// In a self-test run: take away the folder of the saved session `id` (while the session
/// runs, to see what the app says when it can no longer save).
#[tauri::command(async)]
pub fn selftest_remove_session_folder(app: AppHandle, id: String) -> Result<(), String> {
    selftest_dir().ok_or("this is not a self-test run")?;
    log::check_id(&id)?;
    let folder = in_use(&app)?.1.join(&id);
    std::fs::remove_dir_all(&folder).map_err(|e| e.to_string())
}

/// In a self-test run: put a plain file where the next part of the saved session `id` would
/// make its folder (`part-02`), so that the recording of that part cannot be started.
#[tauri::command(async)]
pub fn selftest_block_next_part(app: AppHandle, id: String) -> Result<(), String> {
    selftest_dir().ok_or("this is not a self-test run")?;
    log::check_id(&id)?;
    let folder = in_use(&app)?.1.join(&id);
    if !folder.is_dir() {
        return Err("there is no such session folder".to_string());
    }
    std::fs::write(folder.join("part-02"), "in the way").map_err(|e| e.to_string())
}

/// The longest the next session of a self-test run may last, in seconds; 0 for the app's own.
static SELFTEST_SESSION_LIMIT_S: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// In a self-test run: the next session ends itself after `seconds`, as a session of the
/// app ends itself at its longest length, so that what the app then writes can be tested.
#[tauri::command]
pub fn selftest_session_limit(seconds: u64) -> Result<(), String> {
    selftest_dir().ok_or("this is not a self-test run")?;
    if !(10..=3600).contains(&seconds) {
        return Err("the limit must be between 10 and 3600 seconds".to_string());
    }
    SELFTEST_SESSION_LIMIT_S.store(seconds, Ordering::SeqCst);
    Ok(())
}

/// The names of the commands of a self-test run only.
const SELFTEST_ONLY: [&str; 10] = [
    "selftest_session_limit",
    "selftest_block_next_part",
    "selftest_remove_session_folder",
    "selftest_broken_folder",
    "selftest_source",
    "selftest_scenario",
    "selftest_open_replay",
    "selftest_export_csv",
    "selftest_quit",
    "selftest_switch_task_at",
];
/// The names of the session commands.
const OWN: [&str; 15] = [
    "load_settings",
    "save_settings",
    "choose_sessions_folder",
    "use_default_sessions_folder",
    "open_replay",
    "start_session",
    "switch_task",
    "add_marker",
    "end_session",
    "list_sessions",
    "read_session",
    "export_csv",
    "reveal",
    "current_state",
    "set_replay_speed",
];

/// The handler of the session commands: what a normal run registers.
pub fn alone() -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        load_settings,
        save_settings,
        choose_sessions_folder,
        use_default_sessions_folder,
        open_replay,
        start_session,
        switch_task,
        add_marker,
        end_session,
        list_sessions,
        read_session,
        export_csv,
        reveal,
        current_state,
        set_replay_speed
    ]
}

/// The handler of a self-test run: the session commands, the two that exist only in such a
/// run, and beside them the commands of `other` (the self-test's own).
pub fn beside(
    other: impl Fn(Invoke) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    let own: Box<dyn Fn(Invoke) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
        load_settings,
        save_settings,
        choose_sessions_folder,
        use_default_sessions_folder,
        open_replay,
        start_session,
        switch_task,
        add_marker,
        end_session,
        list_sessions,
        read_session,
        export_csv,
        reveal,
        current_state,
        set_replay_speed,
        selftest_source,
        selftest_scenario,
        selftest_open_replay,
        selftest_export_csv,
        selftest_quit,
        selftest_switch_task_at,
        selftest_broken_folder,
        selftest_remove_session_folder,
        selftest_block_next_part,
        selftest_session_limit
    ]);
    move |invoke| {
        let name = invoke.message.command();
        if OWN.contains(&name) || SELFTEST_ONLY.contains(&name) {
            own(invoke)
        } else {
            other(invoke)
        }
    }
}
