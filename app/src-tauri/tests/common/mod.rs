//! What the web-view test files share: starting the app in self-test mode and reading what it
//! wrote. Each test file is its own crate and uses part of this.
#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    process::Command,
};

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

pub fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("open-eno-selftest-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

pub fn read_json(path: PathBuf) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

pub fn run_app(tag: &str, env: &[(&str, &str)]) -> Run {
    run_app_in(fresh_dir(tag), env)
}

/// As `run_app`, writing to a folder the caller chose.
pub fn run_app_in(dir: PathBuf, env: &[(&str, &str)]) -> Run {
    let mut command = Command::new(env!("CARGO_BIN_EXE_open-eno-app"));
    command.env("OPEN_ENO_APP_SELFTEST", &dir);
    for (name, value) in env {
        command.env(name, value);
    }
    let status = command.status().unwrap();
    Run {
        code: status.code().unwrap_or(-1),
        all: read_json(dir.join("results.json")),
        progress: read_json(dir.join("progress.json")),
        dir,
    }
}

/// An empty folder of that name under the test build's own temporary folder.
pub fn fresh_target_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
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

    pub fn assert_passed(&self, names: &[&str]) {
        for name in names {
            let r = self.result(name);
            assert_eq!(r["pass"], true, "{name}: {r:#}");
        }
    }

    pub fn assert_quiet_console(&self) {
        assert_eq!(
            self.all["console"].as_array().map(Vec::len),
            Some(0),
            "{}",
            self.all["console"]
        );
    }

    /// The test passed: its folder is no longer needed.
    pub fn done(self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
