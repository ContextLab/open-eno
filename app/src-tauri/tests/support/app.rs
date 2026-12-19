//! The app's own program started in a self-test run, for the tests that need its web view.
//! (The runs open a window: one at a time, `--test-threads=1`.)

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use serde_json::Value;

/// One finished run of the app in self-test mode.
pub struct Run {
    pub code: i32,
    /// `results.json`; `Null` when the page never reported.
    pub all: Value,
    /// `progress.json`: what the page had got to, for a run that never reported.
    pub progress: Value,
    pub dir: PathBuf,
}

pub fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

fn command(bin: &str, dir: &Path, env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(bin);
    command.env("OPEN_ENO_APP_SELFTEST", dir);
    for (name, value) in env {
        command.env(name, value);
    }
    command
}

/// Start the app with `dir` as its self-test folder and leave it running.
pub fn spawn_app_in(bin: &str, dir: &Path, env: &[(&str, &str)]) -> Child {
    command(bin, dir, env).spawn().unwrap()
}

/// Run the app with `dir` as its self-test folder until it exits.
pub fn run_app_in(bin: &str, dir: &Path, env: &[(&str, &str)]) -> Run {
    let status = command(bin, dir, env).status().unwrap();
    Run {
        code: status.code().unwrap_or(-1),
        all: read_json(&dir.join("results.json")),
        progress: read_json(&dir.join("progress.json")),
        dir: dir.to_path_buf(),
    }
}

impl Run {
    /// The result of one check; panics with everything the page reported when it is missing.
    pub fn result(&self, name: &str) -> &Value {
        let found = self.all["results"]
            .as_array()
            .and_then(|list| list.iter().find(|r| r["name"] == name));
        found.unwrap_or_else(|| {
            panic!(
                "no result named {name} (exit code {}).\nresults: {:#}\nprogress: {:#}",
                self.code, self.all, self.progress
            )
        })
    }

    /// What the check `name` reported, which must have passed with nothing on the console.
    pub fn info(&self, name: &str) -> &Value {
        let result = self.result(name);
        assert_eq!(result["pass"], true, "{name}: {result:#}");
        assert_eq!(self.code, 0, "{:#}", self.all);
        assert_eq!(
            self.all["console"].as_array().map(Vec::len),
            Some(0),
            "{}",
            self.all["console"]
        );
        &result["info"]
    }
}
