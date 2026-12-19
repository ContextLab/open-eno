//! Run one saved session on recordings played as the link, with no window.
//!
//!     cargo run --example replay_session -- <sessions folder> <focus|meditation|record_only> \
//!         <speed> <gap seconds> <recording folder>...
//!
//! Each recording folder is one link of the session, in order, with the gap between them. The
//! session runs to the end of the last recording with the default settings and is saved in
//! the sessions folder. The session folder's path is printed. Nothing is read from a headset.

use std::path::PathBuf;
use std::process::ExitCode;

use open_eno::analysis::state::SessionKind;
use open_eno_app::engine::{Engine, StartArgs};
use open_eno_app::settings::Settings;
use open_eno_app::source::{ReplaySpec, Source};

const USAGE: &str = "usage: replay_session <sessions folder> <focus|meditation|record_only> \
                     <speed> <gap seconds> <recording folder>...";

fn run(args: &[String]) -> Result<PathBuf, String> {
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
    let (engine, started) = Engine::start(
        source,
        start,
        &Settings::default(),
        &sessions,
        Box::new(|_| {}),
    )?;
    let summary = engine.wait();
    if let Some(why) = summary.save_error {
        return Err(why);
    }
    let name = started
        .folder_name
        .ok_or("The session was not saved.".to_string())?;
    Ok(sessions.join(name))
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
