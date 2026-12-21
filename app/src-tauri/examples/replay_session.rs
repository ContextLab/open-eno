//! Run one saved session on recordings played as the link, with no window.
//!
//!     cargo run --example replay_session -- [--no-recording-for-part <n>] <sessions folder> \
//!         <focus|meditation|record_only> <speed> <gap seconds> <recording folder>...
//!
//! Each recording folder is one link of the session, in order, with the gap between them. The
//! session runs to the end of the last recording with the default settings and is saved in
//! the sessions folder. The session folder's path is printed. Nothing is read from a headset.
//!
//! With `--no-recording-for-part <n>` (n from 2) a plain file takes the name of part n's
//! folder while the link before it is away, so that part n's recording cannot be started:
//! the session folder then has a part without a recording, as after a link that dropped
//! at once.

use std::path::PathBuf;
use std::process::ExitCode;

use open_eno::analysis::state::SessionKind;
use open_eno_app::engine::{Engine, Event, LinkState, StartArgs};
use open_eno_app::session_files::part_dir;
use open_eno_app::settings::Settings;
use open_eno_app::source::{ReplaySpec, Source};

const USAGE: &str = "usage: replay_session [--no-recording-for-part <n>] <sessions folder> \
                     <focus|meditation|record_only> <speed> <gap seconds> <recording folder>...";

fn run(args: &[String]) -> Result<PathBuf, String> {
    let (unrecorded, args) = match args {
        [flag, n, rest @ ..] if flag == "--no-recording-for-part" => {
            let n: u32 = n.parse().map_err(|_| USAGE.to_string())?;
            if n < 2 {
                return Err(USAGE.to_string());
            }
            (Some(n), rest)
        }
        _ => (None, args),
    };
    let [sessions, kind, speed, gap_s, parts @ ..] = args else {
        return Err(USAGE.to_string());
    };
    let kind = match kind.as_str() {
        "focus" => SessionKind::Focus,
        "meditation" => SessionKind::Meditation,
        "record_only" => SessionKind::RecordOnly,
        _ => return Err(USAGE.to_string()),
    };
    let speed: f64 = speed.parse().map_err(|_| USAGE.to_string())?;
    let gap_s: f64 = gap_s.parse().map_err(|_| USAGE.to_string())?;
    let source = Source::replay(ReplaySpec {
        parts: parts.iter().map(PathBuf::from).collect(),
        speed,
        gap_s,
        as_link: true,
    })?;
    let start = StartArgs {
        kind,
        planned_s: None,
        task: None,
        save: true,
        sound: None,
    };
    let sessions = PathBuf::from(sessions);
    let (tx, rx) = std::sync::mpsc::channel();
    let (engine, started) = Engine::start(
        source,
        start,
        &Settings::default(),
        &sessions,
        Box::new(move |event| {
            let _ = tx.send(event);
        }),
    )?;
    let name = started
        .folder_name
        .ok_or("The session was not saved.".to_string())?;
    let folder = sessions.join(name);
    if let Some(n) = unrecorded {
        // When the link of the part before is lost, something else takes the name.
        for event in rx.iter() {
            match event {
                Event::Link(link) if link.state == LinkState::Lost && link.part == n - 1 => {
                    std::fs::write(folder.join(part_dir(n)), "not a folder")
                        .map_err(|e| e.to_string())?;
                    break;
                }
                Event::Link(link) if link.state == LinkState::Ended => break,
                _ => {}
            }
        }
    }
    let summary = engine.wait();
    match summary.save_error {
        // The recording that could not be started is what was asked for.
        Some(why) if unrecorded.is_none() => Err(why),
        _ => Ok(folder),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(folder) => {
            println!("{}", folder.display());
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
