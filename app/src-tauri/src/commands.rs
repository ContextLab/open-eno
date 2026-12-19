//! The commands the page calls and the events it receives.
//!
//! One place holds the source that was opened, its preview and the engine of the running or
//! last session. The page asks; a failure is a sentence. Events go out under the names
//! `link`, `contact`, `trace`, `metrics` and `session`.
//!
//! What the page may pass, and how each argument is confined:
//! - `read_session` and `reveal` take an id, which must be the name of one direct subfolder
//!   of the sessions folder ([`crate::log::check_id`]) before anything is opened or shown.
//! - `export_csv` takes the path of the file to write, as a save panel would give it; with
//!   none, the file goes into the sessions folder. Only that one file is written.
//! - `open_replay` takes the path of a folder to play, as the folder chooser would give it.
//!   The folder is only read, through the library's recording reader, which opens the
//!   recording's own file names inside it; of a session folder, `part-01` is played, by that
//!   name and never by a name taken from the session's files.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use open_eno::analysis::filter::Mains;
use open_eno::analysis::pipeline::{Analyzer, Config};
use open_eno::analysis::state::SessionKind;
use open_eno::headset::Wait;
use open_eno::record::Marker;
use open_eno::replay::read_recording;
use serde::Serialize;
use serde_json::Value;
use tauri::ipc::Invoke;
use tauri::{AppHandle, Emitter, Manager};

use crate::chooser;
use crate::engine::{
    ContactEvent, Engine, Event, LinkEvent, LinkState, MarkerPlaced, SessionStarted,
    SessionSummary, Sink, StartArgs, Trace, NO_SESSION, REPLAY_ENDED, STREAM_CHUNKS,
};
use crate::log::{self, CsvWritten, SessionDetail, SessionList};
use crate::session_files::{folder_name, part_dir, TaskStretch, SESSION_FILE};
use crate::settings::{self, Places, Settings};
use crate::source::{Link, Next, ReplaySpec, Source};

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
/// What `start_session` says with no source.
pub const NOTHING_CONNECTED: &str = "Nothing is connected. Open a recording first.";

/// What `open_replay` tells about the recording it opened.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReplayInfo {
    /// The folder's name, never its path.
    pub name: String,
    pub seconds: f64,
    /// Samples received.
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
}

/// The source that was opened, its preview, and the engine of the running or last session.
struct Hub {
    source: Option<Source>,
    preview: Option<Preview>,
    engine: Option<Engine>,
}

static HUB: Mutex<Hub> = Mutex::new(Hub {
    source: None,
    preview: None,
    engine: None,
});

fn hub() -> MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Hub {
    fn running(&self) -> bool {
        self.engine.as_ref().is_some_and(Engine::is_running)
    }

    fn engine(&self) -> Result<&Engine, String> {
        self.engine.as_ref().ok_or_else(|| NO_SESSION.to_string())
    }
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

/// A sink that sends every event to the page under the event's name.
fn sink(app: &AppHandle) -> Sink {
    let app = app.clone();
    Box::new(move |event| {
        let _ = app.emit(event.name(), event.payload());
    })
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
fn recording_in(chosen: &Path) -> Result<PathBuf, String> {
    let name = folder_name(chosen);
    if chosen.is_file() {
        return Err(format!(
            "{name} is a file, not a recording folder. A raw capture file can be made into a \
             recording folder with examples/bin_to_recording.rs."
        ));
    }
    if !chosen.is_dir() {
        return Err(format!("There is no folder named {name}."));
    }
    if chosen.join("raw.bin").is_file() && chosen.join("meta.json").is_file() {
        return Ok(chosen.to_path_buf());
    }
    // Of a session folder its first part is played, under the name the app gives it.
    let first = chosen.join(part_dir(1));
    if chosen.join(SESSION_FILE).is_file() && first.join("raw.bin").is_file() {
        return Ok(first);
    }
    Err(format!(
        "The folder {name} is not a recording: it has no raw.bin and meta.json."
    ))
}

/// Make `spec` the source, describe its first part and start its preview.
fn open(app: &AppHandle, name: String, spec: ReplaySpec) -> Result<ReplayInfo, String> {
    let mut hub = hub();
    if hub.running() {
        return Err(SESSION_RUNNING.to_string());
    }
    let first = spec.parts.first().cloned().unwrap_or_default();
    let speed = spec.speed;
    let mut source = Source::replay(spec)?;
    let recording = read_recording(&first)
        .map_err(|e| format!("The recording {name} could not be read: {}.", describe(&e)))?;
    let info = ReplayInfo {
        name,
        seconds: (recording.meta.samples + recording.meta.lost) as f64 / 250.0,
        samples: recording.meta.samples,
        lost: recording.meta.lost,
        finished: recording.meta.finished,
        markers: recording.markers,
        speed,
    };
    if let Some(old) = hub.preview.take() {
        old.end();
    }
    let (settings, _) = in_use(app)?;
    let link = match source.next() {
        Next::Link(link) => link,
        Next::Wait(why) => return Err(why),
        Next::Finished => return Err("The recording has nothing to play.".to_string()),
    };
    hub.preview = Some(Preview::start(
        link,
        source.kind(),
        mains(&settings),
        sink(app),
    ));
    hub.source = Some(source);
    Ok(info)
}

/// A reading error without the path it names.
fn describe(error: &open_eno::replay::ReadError) -> String {
    use open_eno::replay::ReadError;
    match error {
        ReadError::Missing(file) => format!("it has no {}", folder_name(file)),
        ReadError::BadMeta(what) => what.clone(),
        ReadError::Io(e) => e.to_string(),
    }
}

/// The stored settings.
#[tauri::command]
pub fn load_settings(app: AppHandle) -> Result<Settings, String> {
    Ok(settings::load(&places(&app)?))
}

/// Store `settings`; answers them as stored.
#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    settings::save(&places(&app)?, &settings)
}

/// Open a recording folder for viewing and start its preview. With no path the folder
/// chooser is shown; `None` when the person cancelled it.
#[tauri::command(async)]
pub fn open_replay(
    app: AppHandle,
    path: Option<String>,
    speed: Option<f64>,
) -> Result<Option<ReplayInfo>, String> {
    if hub().running() {
        return Err(SESSION_RUNNING.to_string());
    }
    let chosen = match path {
        Some(path) => PathBuf::from(path),
        None => match chooser::choose_folder(&app)? {
            Some(folder) => folder,
            None => return Ok(None),
        },
    };
    let recording = recording_in(&chosen)?;
    let spec = ReplaySpec {
        parts: vec![recording],
        speed: speed.unwrap_or(1.0),
        gap_s: 0.0,
        as_link: false,
    };
    open(&app, folder_name(&chosen), spec).map(Some)
}

/// Start a session on the source that was opened, played from its beginning.
#[tauri::command(async)]
pub fn start_session(app: AppHandle, args: StartArgs) -> Result<SessionStarted, String> {
    let mut hub = hub();
    if hub.running() {
        return Err(ALREADY_RUNNING.to_string());
    }
    let source = hub
        .source
        .as_ref()
        .ok_or_else(|| NOTHING_CONNECTED.to_string())?
        .restart()?;
    let (settings, sessions) = in_use(&app)?;
    if let Some(preview) = hub.preview.take() {
        preview.end();
    }
    let (engine, started) = Engine::start(source, args, &settings, &sessions, sink(&app))?;
    hub.engine = Some(engine);
    Ok(started)
}

/// Close the current task stretch and begin one with `label`.
#[tauri::command(async)]
pub fn switch_task(label: Option<String>) -> Result<TaskStretch, String> {
    hub().engine()?.switch_task(label)
}

/// Place a marker with `text` at the newest sample.
#[tauri::command(async)]
pub fn add_marker(text: String) -> Result<MarkerPlaced, String> {
    hub().engine()?.add_marker(text)
}

/// End the session; answers its summary (again, when it has already ended).
#[tauri::command(async)]
pub fn end_session() -> Result<SessionSummary, String> {
    hub().engine()?.end()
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

/// Write the CSV of every saved session to `path`, or into the sessions folder.
#[tauri::command(async)]
pub fn export_csv(app: AppHandle, path: Option<String>) -> Result<CsvWritten, String> {
    let out = path.map(PathBuf::from);
    log::export_csv(&in_use(&app)?.1, out.as_deref())
}

/// Show a session's folder, or the sessions folder, in the Finder.
#[tauri::command(async)]
pub fn reveal(app: AppHandle, id: Option<String>) -> Result<(), String> {
    let sessions = in_use(&app)?.1;
    let folder = match &id {
        Some(id) => {
            log::check_id(id)?;
            sessions.join(id)
        }
        None => sessions,
    };
    if !folder.is_dir() {
        return Err(match &id {
            Some(id) => format!("There is no saved session named {id}."),
            None => {
                "The sessions folder has not been made yet: no session has been saved.".to_string()
            }
        });
    }
    // The folder is one argument of the program, never part of a command line.
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("The Finder could not be asked to show the folder: {e}."))
}

/// In a self-test run: recordings played as the link (a session on them may be saved).
#[tauri::command(async)]
pub fn selftest_source(
    app: AppHandle,
    parts: Vec<String>,
    speed: f64,
    gap_s: f64,
) -> Result<ReplayInfo, String> {
    let parts: Vec<PathBuf> = parts.into_iter().map(PathBuf::from).collect();
    let name = parts.first().map(|p| folder_name(p)).unwrap_or_default();
    let spec = ReplaySpec {
        parts,
        speed,
        gap_s,
        as_link: true,
    };
    open(&app, name, spec)
}

/// In a self-test run: the scenario the test wrote.
#[tauri::command]
pub fn selftest_scenario() -> Result<Value, String> {
    let file = std::env::var_os(SCENARIO).ok_or("no scenario file was named")?;
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// The names of the commands of a self-test run only.
const SELFTEST_ONLY: [&str; 2] = ["selftest_source", "selftest_scenario"];
/// The names of the session commands.
const OWN: [&str; 11] = [
    "load_settings",
    "save_settings",
    "open_replay",
    "start_session",
    "switch_task",
    "add_marker",
    "end_session",
    "list_sessions",
    "read_session",
    "export_csv",
    "reveal",
];

/// The handler of the session commands: what a normal run registers.
pub fn alone() -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        load_settings,
        save_settings,
        open_replay,
        start_session,
        switch_task,
        add_marker,
        end_session,
        list_sessions,
        read_session,
        export_csv,
        reveal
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
        open_replay,
        start_session,
        switch_task,
        add_marker,
        end_session,
        list_sessions,
        read_session,
        export_csv,
        reveal,
        selftest_source,
        selftest_scenario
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
