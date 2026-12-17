//! The self-test, run in the system web view of the app's test build.
//!
//! Each test starts the app with `OPEN_ENO_APP_SELFTEST` set and reads what it wrote. The app
//! opens a window, so these tests need a desktop session; run them one at a time
//! (`--test-threads=1`). A run's folder is removed when its test passes and kept when it fails.

use std::{path::PathBuf, process::Command};

use serde_json::Value;

/// One finished run of the app in self-test mode.
struct Run {
    code: i32,
    /// `results.json`; `Null` when the page never reported.
    all: Value,
    /// `progress.json`: what the page had got to, for a run that never reported.
    progress: Value,
    dir: PathBuf,
}

fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("open-eno-selftest-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn read_json(path: PathBuf) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

fn run_app(tag: &str, env: &[(&str, &str)]) -> Run {
    let dir = fresh_dir(tag);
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

impl Run {
    /// The result of one check; panics with everything the page reported when it is missing.
    fn result(&self, name: &str) -> &Value {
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

    fn assert_passed(&self, names: &[&str]) {
        for name in names {
            let r = self.result(name);
            assert_eq!(r["pass"], true, "{name}: {r:#}");
        }
    }

    fn assert_quiet_console(&self) {
        assert_eq!(
            self.all["console"].as_array().map(Vec::len),
            Some(0),
            "{}",
            self.all["console"]
        );
    }

    /// The test passed: its folder is no longer needed.
    fn done(self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn assert_audio(run: &Run) {
    run.assert_passed(&["worklet_offline_render", "worklet_from_blob"]);
    let i = &run.result("worklet_offline_render")["info"];
    assert_eq!(i["sample_rate"], 48000);
    assert_eq!(i["seconds"], 4);
    for ch in ["left", "right"] {
        let rms = i[ch]["rms"].as_f64().unwrap();
        assert!((rms - 0.1768).abs() < 0.005, "{ch} rms {rms}");
        assert!(i[ch]["peak"].as_f64().unwrap() <= 0.2501);
    }
    assert!((i["left"]["hz"].as_f64().unwrap() - 220.0).abs() < 0.3);
    assert!((i["right"]["hz"].as_f64().unwrap() - 230.0).abs() < 0.3);
}

fn assert_events(run: &Run) {
    run.assert_passed(&["events_arrive"]);
    let ev = &run.result("events_arrive")["info"];
    assert_eq!(ev["sent"], 100);
    assert!(ev["received"].as_u64().unwrap() >= 99);
    assert!(ev["in_order"].as_bool().unwrap());
}

#[test]
fn core_checks_pass_in_the_system_web_view() {
    let run = run_app("core", &[]);
    run.assert_passed(&[
        "invoke_round_trip",
        "outside_request_blocked",
        "fonts_loaded",
    ]);
    assert_events(&run);
    let blocked = &run.result("outside_request_blocked")["info"];
    assert_eq!(blocked["violation_seen"], true);
    assert_eq!(blocked["directive"], "connect-src");
    assert!(blocked["blocked_uri"]
        .as_str()
        .unwrap()
        .starts_with("https://example.invalid"));
    let probe = std::fs::read(run.dir.join("probe.png")).unwrap();
    assert_eq!(&probe[..8], b"\x89PNG\r\n\x1a\n");
    run.assert_quiet_console();
    if no_webgl_expected() {
        // The run as a whole fails there, for the 3D check alone.
        let failed: Vec<&Value> = run.all["results"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["pass"] != true)
            .collect();
        assert_eq!(failed.len(), 1, "{failed:#?}");
        assert_reports_no_webgl(failed[0]);
        assert_eq!(run.code, 1);
    } else {
        assert_eq!(run.code, 0);
    }
    run.done();
}

#[test]
fn a_page_that_never_reports_ends_the_run_with_code_2() {
    let run = run_app(
        "silent",
        &[
            ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-silent.html"),
            ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "5"),
        ],
    );
    assert_eq!(run.code, 2);
    assert!(run.all.is_null());
    run.done();
}

#[test]
fn a_page_that_is_not_a_self_test_page_is_refused() {
    let run = run_app("refused", &[("OPEN_ENO_APP_SELFTEST_PAGE", "index.html")]);
    assert_eq!(run.code, 2);
    run.done();
}

#[test]
fn an_empty_folder_name_is_refused() {
    let status = Command::new(env!("CARGO_BIN_EXE_open-eno-app"))
        .env("OPEN_ENO_APP_SELFTEST", "")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));
}

#[test]
fn audio_worklet_renders_what_was_asked() {
    let run = run_app("audio", &[]);
    assert_audio(&run);
    let live = &run.result("live_context_without_gesture")["info"];
    assert!(live["state_after_resume"].is_string());
    run.done();
}

#[test]
fn vendored_three_is_the_pinned_copy() {
    use sha2::{Digest, Sha256};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/vendor/three");
    let version = std::fs::read_to_string(root.join("VERSION")).unwrap();
    for (file, sum) in [
        (
            "build/three.module.js",
            "af527c374b56b8688737a42d7fcea7cb8aaeb57a4e3c6da98b4dffd55bcc3514",
        ),
        (
            "examples/jsm/controls/OrbitControls.js",
            "69ab5639202b919c9f92013222efdd6abe3c5bcc25fc3c8d68ae6133fafcbcdf",
        ),
        (
            "LICENSE",
            "7dddf7c5b8fd10ee654db8857d75d104b5557889aa5a91fc4ca545ea7c07062f",
        ),
    ] {
        assert!(version.contains(sum), "VERSION does not list {file}");
        let bytes = std::fs::read(root.join(file)).unwrap();
        let found: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(found, sum, "{file} is not the pinned copy");
    }
}

/// Set on a machine known to give the web view no WebGL (a CI runner without a GPU). The 3D
/// tests then require the check to say exactly that, in place of requiring a picture.
fn no_webgl_expected() -> bool {
    std::env::var("OPEN_ENO_TEST_EXPECT_NO_WEBGL").is_ok_and(|v| v == "1")
}

fn assert_reports_no_webgl(three: &Value) {
    assert_eq!(three["pass"], false, "{three:#}");
    assert_eq!(three["info"]["webgl_available"], false, "{three:#}");
}

#[test]
fn three_renders_a_lit_scene() {
    let run = run_app("3d", &[]);
    if no_webgl_expected() {
        assert_reports_no_webgl(run.result("three_renders"));
        run.done();
        return;
    }
    run.assert_passed(&["three_renders"]);
    let i = &run.result("three_renders")["info"];
    assert!(i["webgl_version"].as_str().unwrap().contains("WebGL"));
    assert!(i["lit_fraction"].as_f64().unwrap() > 0.05);
    assert!(i["background_fraction"].as_f64().unwrap() > 0.30);
    assert!(i["distinct_colours"].as_u64().unwrap() > 200);
    assert!(i["frames_in_2s"].as_u64().unwrap() >= 60, "{i:#}");
    let png = std::fs::read(run.dir.join("scene.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(png.len() > 10_000);
    run.done();
}

/// What keeps working when the user is in another app: the window is hidden a second after the
/// start. Events and sound must carry on; drawing may stop, and the run must still end.
#[test]
fn with_the_window_hidden_events_and_audio_carry_on() {
    let run = run_app("hidden", &[("OPEN_ENO_APP_SELFTEST_WINDOW", "hidden")]);
    assert_events(&run);
    assert_audio(&run);
    let live = &run.result("live_context_without_gesture")["info"];
    assert_eq!(live["state_after_resume"], "running", "{live:#}");
    let three = run.result("three_renders");
    assert_eq!(three["info"]["page"]["before"]["visibility"], "hidden");
    if no_webgl_expected() {
        assert_reports_no_webgl(three);
    } else {
        // The picture is still drawn when asked for directly, with or without animation frames.
        assert_eq!(three["pass"], true, "{three:#}");
    }
    run.done();
}
