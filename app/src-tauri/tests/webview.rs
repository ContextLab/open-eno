//! The self-test, run in the system web view of the built app.
//!
//! Each test starts the app with `OPEN_ENO_APP_SELFTEST` set and reads what it wrote. The app
//! opens a window, so these tests need a desktop session; run them one at a time
//! (`--test-threads=1`).

use std::{path::PathBuf, process::Command};

fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("open-eno-selftest-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn run_selftest(tag: &str) -> (i32, serde_json::Value, PathBuf) {
    let dir = fresh_dir(tag);
    let status = Command::new(env!("CARGO_BIN_EXE_open-eno-app"))
        .env("OPEN_ENO_APP_SELFTEST", &dir)
        .status()
        .unwrap();
    let text = std::fs::read_to_string(dir.join("results.json")).unwrap_or_else(|_| "{}".into());
    (
        status.code().unwrap_or(-1),
        serde_json::from_str(&text).unwrap(),
        dir,
    )
}

fn result<'a>(all: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    all["results"]
        .as_array()
        .unwrap_or_else(|| panic!("no results: {all}"))
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no result named {name}: {all}"))
}

#[test]
fn core_checks_pass_in_the_system_web_view() {
    let (code, all, dir) = run_selftest("core");
    for name in [
        "invoke_round_trip",
        "events_arrive",
        "outside_request_blocked",
        "fonts_loaded",
    ] {
        assert_eq!(
            result(&all, name)["pass"],
            true,
            "{name}: {}",
            result(&all, name)
        );
    }
    let ev = &result(&all, "events_arrive")["info"];
    assert_eq!(ev["sent"], 100);
    assert!(ev["received"].as_u64().unwrap() >= 99);
    assert!(ev["in_order"].as_bool().unwrap());
    assert_eq!(
        result(&all, "outside_request_blocked")["info"]["violation_seen"],
        true
    );
    let probe = std::fs::read(dir.join("probe.png")).unwrap();
    assert_eq!(&probe[..8], b"\x89PNG\r\n\x1a\n");
    assert!(
        all["console"].as_array().unwrap().is_empty(),
        "{}",
        all["console"]
    );
    assert_eq!(code, 0);
}

#[test]
fn a_page_that_never_reports_ends_the_run_with_code_2() {
    let dir = fresh_dir("silent");
    let status = Command::new(env!("CARGO_BIN_EXE_open-eno-app"))
        .env("OPEN_ENO_APP_SELFTEST", &dir)
        .env("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-silent.html")
        .env("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "5")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));
    assert!(!dir.join("results.json").exists());
}

#[test]
fn a_page_that_is_not_a_self_test_page_is_refused() {
    let dir = fresh_dir("refused");
    let status = Command::new(env!("CARGO_BIN_EXE_open-eno-app"))
        .env("OPEN_ENO_APP_SELFTEST", &dir)
        .env("OPEN_ENO_APP_SELFTEST_PAGE", "index.html")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));
}
