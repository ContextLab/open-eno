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

#[test]
fn audio_worklet_renders_what_was_asked() {
    let (_code, all, _dir) = run_selftest("audio");
    let w = result(&all, "worklet_offline_render");
    assert_eq!(w["pass"], true, "{w}");
    let i = &w["info"];
    assert_eq!(i["sample_rate"], 48000);
    assert_eq!(i["seconds"], 4);
    for ch in ["left", "right"] {
        let rms = i[ch]["rms"].as_f64().unwrap();
        assert!((rms - 0.1768).abs() < 0.005, "{ch} rms {rms}");
        assert!(i[ch]["peak"].as_f64().unwrap() <= 0.2501);
    }
    assert!((i["left"]["hz"].as_f64().unwrap() - 220.0).abs() < 0.3);
    assert!((i["right"]["hz"].as_f64().unwrap() - 230.0).abs() < 0.3);
    assert_eq!(result(&all, "worklet_from_blob")["pass"], true);
    let live = &result(&all, "live_context_without_gesture")["info"];
    assert!(live["state_after_resume"].is_string());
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

#[test]
fn three_renders_a_lit_scene() {
    let (_code, all, dir) = run_selftest("3d");
    let r = result(&all, "three_renders");
    assert_eq!(r["pass"], true, "{r}");
    let i = &r["info"];
    assert!(i["webgl_version"].as_str().unwrap().contains("WebGL"));
    assert!(i["lit_fraction"].as_f64().unwrap() > 0.05);
    assert!(i["background_fraction"].as_f64().unwrap() > 0.30);
    assert!(i["distinct_colours"].as_u64().unwrap() > 200);
    assert!(i["frames_in_2s"].as_u64().unwrap() >= 60);
    let png = std::fs::read(dir.join("scene.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(png.len() > 10_000);
}
