//! What the engine's tests share: sources at speed 50, a session with its events collected
//! in a channel (the engine's real output), and reading what a session left behind.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use open_eno::analysis::state::SessionKind;
use open_eno::record::Marker;
use open_eno_app::engine::{
    Engine, Event, LinkEvent, SessionEvent, SessionStarted, StartArgs, TraceEvent,
};
use open_eno_app::session_files::{read_session_file, SessionFile};
use open_eno_app::settings::Settings;
use open_eno_app::source::{ReplaySpec, Source};
use serde_json::Value;

use super::{packets, recording, signals};

/// `stepped()` as a recording folder `stepped` inside `dir`.
pub fn stepped_dir(dir: &Path) -> PathBuf {
    let folder = dir.join("stepped");
    recording(&folder, &packets(&signals::stepped(), 0));
    folder
}

/// A replay source in the role of the link, at `speed`.
pub fn link_at(parts: Vec<PathBuf>, gap_s: f64, speed: f64) -> Source {
    Source::replay(ReplaySpec {
        parts,
        speed,
        gap_s,
        as_link: true,
    })
    .unwrap()
}

/// A replay source in the role of the link, at speed 50.
pub fn link(parts: Vec<PathBuf>, gap_s: f64) -> Source {
    link_at(parts, gap_s, 50.0)
}

/// Start arguments for a saved session of `kind` with nothing else set.
pub fn args(kind: SessionKind) -> StartArgs {
    StartArgs {
        kind,
        planned_s: None,
        task: None,
        save: true,
        sound: None,
    }
}

/// The same with a first task.
pub fn args_with_task(kind: SessionKind, task: &str) -> StartArgs {
    StartArgs {
        task: Some(task.to_string()),
        ..args(kind)
    }
}

/// The events of one session, as the sink received them.
pub struct Events {
    rx: Receiver<Event>,
    pub seen: Vec<Event>,
}

impl Events {
    /// Take events until one satisfies `found`; panics after 60 s without one.
    pub fn wait_for(&mut self, what: &str, found: impl Fn(&Event) -> bool) {
        loop {
            let event = self
                .rx
                .recv_timeout(Duration::from_secs(60))
                .unwrap_or_else(|_| panic!("no {what} within 60 s"));
            let done = found(&event);
            self.seen.push(event);
            if done {
                return;
            }
        }
    }

    /// Take events until the `metrics` event of `second` has arrived.
    pub fn wait_for_second(&mut self, second: u64) {
        self.wait_for(
            &format!("metrics event of second {second}"),
            |e| matches!(e, Event::Metrics(line) if line.second >= second),
        );
    }

    /// Take every event that has been sent so far.
    pub fn rest(&mut self) {
        self.seen.extend(self.rx.try_iter());
    }

    /// The `metrics` events as JSON values, in order.
    pub fn metrics(&self) -> Vec<Value> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                Event::Metrics(line) => Some(serde_json::to_value(line).unwrap()),
                _ => None,
            })
            .collect()
    }

    pub fn sessions(&self) -> Vec<&SessionEvent> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                Event::Session(s) => Some(s.as_ref()),
                _ => None,
            })
            .collect()
    }

    pub fn links(&self) -> Vec<&LinkEvent> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                Event::Link(l) => Some(l),
                _ => None,
            })
            .collect()
    }

    pub fn traces(&self) -> Vec<&TraceEvent> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                Event::Trace(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    pub fn count(&self, name: &str) -> usize {
        self.seen.iter().filter(|e| e.name() == name).count()
    }

    /// The `link` events as `(state, part)` in JSON spelling, in order, with repeats of
    /// the same pair removed.
    pub fn link_states(&self) -> Vec<(String, u32)> {
        let mut states: Vec<(String, u32)> = Vec::new();
        for link in self.links() {
            let state = serde_json::to_value(link.state).unwrap();
            let pair = (state.as_str().unwrap().to_string(), link.part);
            if states.last() != Some(&pair) {
                states.push(pair);
            }
        }
        states
    }
}

/// One session started by a test.
pub struct Session {
    pub engine: Engine,
    pub started: SessionStarted,
    pub events: Events,
    /// The sessions folder.
    pub sessions: PathBuf,
}

impl Session {
    /// The session's own folder.
    pub fn folder(&self) -> PathBuf {
        self.sessions
            .join(self.started.folder_name.as_ref().expect("a saved session"))
    }

    pub fn session_file(&self) -> SessionFile {
        read_session_file(&self.folder()).unwrap()
    }

    /// `session.json` as a JSON value.
    pub fn session_json(&self) -> Value {
        let text = std::fs::read_to_string(self.folder().join("session.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// The lines of `metrics.jsonl`.
    pub fn lines(&self) -> Vec<Value> {
        open_eno_app::session_files::read_metrics(&self.folder()).unwrap()
    }

    /// The markers of part `part` (from 1).
    pub fn markers(&self, part: u32) -> Vec<Marker> {
        let dir = self
            .folder()
            .join(open_eno_app::session_files::part_dir(part));
        open_eno::replay::read_recording(&dir).unwrap().markers
    }

    pub fn marker_labels(&self, part: u32) -> Vec<String> {
        self.markers(part).into_iter().map(|m| m.label).collect()
    }
}

/// Start the engine on `source` with `settings`, saving under `sessions`, with a sink
/// that sends every event into a channel.
pub fn try_run_with(
    source: Source,
    args: StartArgs,
    settings: &Settings,
    sessions: &Path,
) -> Result<Session, String> {
    let (tx, rx) = channel();
    let sink = Box::new(move |event: Event| {
        let _ = tx.send(event);
    });
    let (engine, started) = Engine::start(source, args, settings, sessions, sink)?;
    Ok(Session {
        engine,
        started,
        events: Events {
            rx,
            seen: Vec::new(),
        },
        sessions: sessions.to_path_buf(),
    })
}

/// As `run`, with the session kept within `limits`.
pub fn run_within(
    source: Source,
    args: StartArgs,
    sessions: &Path,
    limits: open_eno_app::session_files::Limits,
) -> Session {
    let (tx, rx) = channel();
    let sink = Box::new(move |event: Event| {
        let _ = tx.send(event);
    });
    let (engine, started) =
        Engine::start_within(source, args, &Settings::default(), sessions, sink, limits).unwrap();
    Session {
        engine,
        started,
        events: Events {
            rx,
            seen: Vec::new(),
        },
        sessions: sessions.to_path_buf(),
    }
}

/// As `try_run_with`, with the default settings; panics when the start is refused.
pub fn run(source: Source, args: StartArgs, sessions: &Path) -> Session {
    try_run_with(source, args, &Settings::default(), sessions).unwrap()
}

/// The names in a folder, sorted.
pub fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The own-measure state of each line as `(second, state)`; `null` is `"-"`.
pub fn own_states(lines: &[Value]) -> Vec<(u64, String)> {
    lines
        .iter()
        .map(|l| {
            (
                l["second"].as_u64().unwrap(),
                l["state"].as_str().unwrap_or("-").to_string(),
            )
        })
        .collect()
}

/// Assert that the lines of seconds `from..=to` all have own state `state` (`"-"` for
/// none).
pub fn assert_own_state(lines: &[Value], from: u64, to: u64, state: &str) {
    for (second, found) in own_states(lines) {
        if (from..=to).contains(&second) {
            assert_eq!(found, state, "second {second}");
        }
    }
}

/// `stepped()` cut in two recordings inside `dir`: samples 0 to 29999, and samples 37500 to
/// 39999 (its counter starting at 4000).
pub fn two_part_dirs(dir: &Path) -> Vec<PathBuf> {
    let rows = signals::stepped();
    let first = dir.join("first");
    let second = dir.join("second");
    recording(&first, &packets(&rows[..30000], 0));
    recording(&second, &packets(&rows[37500..], 4000));
    vec![first, second]
}

/// The two recordings of `two_part_dirs` as a link at speed 50 with `gap_s` between them.
pub fn two_parts(dir: &Path, gap_s: f64) -> Source {
    link(two_part_dirs(dir), gap_s)
}

/// The lines the library's analyzer gives for the rows of `two_part_dirs` with the 7500
/// positions between them lost: the independent path for a kept gap of 30 s.
pub fn two_part_direct(dir: &Path, kind: SessionKind) -> Vec<Value> {
    use open_eno::analysis::pipeline::{Analyzer, Config};
    let dirs = two_part_dirs(&dir.join("direct"));
    let rows = |d: &PathBuf| open_eno::replay::read_recording(d).unwrap().data;
    let mut analyzer = Analyzer::new(Config::new(kind));
    let mut lines = analyzer.push(0, &rows(&dirs[0])).unwrap();
    lines.extend(analyzer.push(37500, &rows(&dirs[1])).unwrap());
    lines
        .iter()
        .map(|line| serde_json::to_value(line).unwrap())
        .collect()
}
