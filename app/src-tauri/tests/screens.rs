//! The screens, driven in the real app: the page `selftest-screens.html` mounts the same app
//! as `index.html`, uses its controls against the real backend on replayed recordings, and
//! takes the web view's own pictures. One run with the window in front is shared by most
//! tests; the app opens a window, so run them one at a time (`--test-threads=1`). Nothing
//! here touches a headset or a serial port.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::json;
use support::app::{run_app_in, Run};
use support::demo::{self, decode_all};

const BIN: &str = env!("CARGO_BIN_EXE_open-eno-app");
const PAGE: (&str, &str) = ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-screens.html");

/// An empty folder of that name under the test build's own temporary folder.
fn fresh_target_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The demo recordings, written once, and the scenario file that names them.
fn scenario() -> &'static PathBuf {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        let dir = fresh_target_dir("screens-recordings");
        let made = demo::write_all(&dir);
        let text = |p: &Path| p.to_str().unwrap().to_string();
        // Each source begins at its recording's own start time, so that the sessions fall
        // on known days.
        let source = |parts: &[&Path], speed: f64, gap_s: f64, began: f64| {
            json!({
                "parts": parts.iter().map(|p| text(p)).collect::<Vec<_>>(),
                "speed": speed,
                "gap_s": gap_s,
                "began_unix": began,
            })
        };
        let (demo, late) = (demo::DEMO_START, demo::DEMO_LATE_START);
        let scenario = json!({
            "recordings": {
                "demo": text(&made.demo),
                "demo_late": text(&made.demo_late),
                "desk": text(&made.desk),
            },
            "sources": {
                "demo1": source(&[&made.demo], 1.0, 0.0, demo),
                "demo10": source(&[&made.demo], 10.0, 0.0, demo + 3600.0),
                "demo16": source(&[&made.demo], 16.0, 0.0, demo + 1800.0),
                "demo20": source(&[&made.demo], 20.0, 0.0, demo + 3600.0),
                "demo50": source(&[&made.demo], 50.0, 0.0, demo),
                "demo_late20": source(&[&made.demo_late], 20.0, 0.0, late),
                "desk20": source(&[&made.desk], 20.0, 0.0, demo + 7200.0),
                "demo_parts20": source(&[&made.demo_first, &made.demo_second], 20.0, 30.0, demo + 14_400.0),
                "demo4": source(&[&made.demo], 4.0, 0.0, demo + 18_000.0),
                // 300 s between the parts: longer than a baseline is kept for.
                "demo_gap20": source(&[&made.demo_first, &made.demo_second], 20.0, 300.0, demo + 21_600.0),
            },
        });
        let file = dir.join("scenario.json");
        std::fs::write(&file, serde_json::to_string_pretty(&scenario).unwrap()).unwrap();
        file
    })
}

/// A run of the screens' page in the folder `tag`, with `more` in its environment.
fn run_app_with(tag: &str, more: &[(&str, &str)]) -> Run {
    let dir = fresh_target_dir(tag);
    run_app_at(&dir, more)
}

fn run_app_at(dir: &Path, more: &[(&str, &str)]) -> Run {
    let mut env = vec![
        PAGE,
        ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "900"),
        (
            "OPEN_ENO_APP_SELFTEST_SCENARIO",
            scenario().to_str().unwrap(),
        ),
        ("TZ", "UTC"),
        // The web view's own processes are started by the system and do not get `TZ`; they
        // do get what is named with this prefix. Without it the page's days and weeks are
        // those of whatever zone the machine is in.
        ("__XPC_TZ", "UTC"),
    ];
    env.extend_from_slice(more);
    run_app_in(BIN, dir, &env)
}

/// The run with the window in front, started once and shared.
///
/// While working on one screen, `OPEN_ENO_SCREENS_GROUP=<name>` runs only that screen's
/// checks (the names are in `ui/js/selftest/main-screens.js`); the tests of the other
/// screens then fail for want of their results. Without it every check runs.
fn front() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| match std::env::var("OPEN_ENO_SCREENS_GROUP") {
        Ok(group) => run_app_with(
            "screens-front",
            &[("OPEN_ENO_APP_SELFTEST_CHECKS", group.as_str())],
        ),
        Err(_) => run_app_with("screens-front", &[]),
    })
}

/// Set on a machine known to give the web view no WebGL (a CI runner without a GPU). The 3D
/// parts of the tests then require the checks to say exactly that.
fn no_webgl_expected() -> bool {
    std::env::var("OPEN_ENO_TEST_EXPECT_NO_WEBGL").is_ok_and(|v| v == "1")
}

/// Requires a picture `high` pixels high to be of a page `asked` points high. It may be lower
/// only where the display could not hold the window (a CI runner's): the run then reported
/// that the window reaches the bottom of the screen's room for windows (`room`).
fn assert_height(high: u32, asked: f64, ratio: f64, room: &serde_json::Value, what: &str) {
    let high = f64::from(high);
    if room["cramped"] == true {
        assert!(
            high <= (asked * ratio).round() && high >= 600.0 * ratio,
            "{what}: {high} high, {room}"
        );
    } else {
        assert_eq!(room["cramped"], false, "{what}: {room}");
        assert_eq!(high, (asked * ratio).round(), "{what}: {room}");
    }
}

/// A window asked to be higher than the screen has room for is known as cramped, and the
/// picture of it is lower than was asked: the case `assert_height` allows for, made here on
/// any display.
#[test]
fn a_window_higher_than_the_screen_is_known_as_cramped() {
    let run = run_app_with("screens-room", &[("OPEN_ENO_APP_SELFTEST_CHECKS", "room")]);
    let c = run.result("room");
    assert_eq!(c["pass"], true, "{c:#}");
    let r = &c["info"];
    let asked = r["asked"].as_f64().unwrap();
    let work = r["usual"]["work"][3].as_f64().unwrap();
    assert!(asked > work, "a display too high to be outgrown: {r:#}");
    assert_eq!(r["too_high"]["cramped"], true, "{r:#}");
    let ratio = r["device_pixel_ratio"].as_f64().unwrap();
    let (w, h, _) = picture_in(&run.dir, "room_too_high");
    assert_eq!(f64::from(w), (1280.0 * ratio).round());
    assert!(f64::from(h) < (asked * ratio).round(), "{r:#}");
    assert!(f64::from(h) <= (work * ratio).round(), "{r:#}");
    assert_height(h, asked, ratio, &r["too_high"], "room_too_high");
    // Back at a size the display holds, where it holds it, the window is not cramped.
    if work >= 800.0 + 60.0 {
        assert_eq!(r["usual"]["cramped"], false, "{r:#}");
        assert_eq!(r["usual_again"]["cramped"], false, "{r:#}");
    }
}

/// A picture the front run saved, decoded: width, height and RGBA bytes.
fn picture(name: &str) -> (u32, u32, Vec<u8>) {
    picture_in(&front().dir, name)
}

/// A picture a run saved in `dir`, decoded: width, height and RGBA bytes.
fn picture_in(dir: &Path, name: &str) -> (u32, u32, Vec<u8>) {
    let path = dir.join(format!("{name}.png"));
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    buffer.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => buffer
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        other => panic!("unexpected colour type {other:?}"),
    };
    (info.width, info.height, rgba)
}

fn close(a: [u8; 3], b: [u8; 3], within: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= within)
}

#[allow(dead_code)]
fn distinct_colours(rgba: &[u8]) -> usize {
    rgba.chunks(4)
        .map(|p| [p[0], p[1], p[2]])
        .collect::<std::collections::HashSet<_>>()
        .len()
}

#[test]
fn encoded_packets_decode_to_the_rows_given() {
    let rows = demo::rows();
    let bytes = demo::encode(&rows, 62500..70000);
    let mut d = open_eno::packet::Decoder::new();
    let samples = decode_all(&mut d, &bytes);
    assert_eq!(samples.len(), 75000 - 7500);
    assert_eq!(d.lost(), 7500);
    assert_eq!(samples[62500].index, 70000);
    for s in samples.iter().step_by(997) {
        for ch in 0..4 {
            assert!((s.microvolts[ch] - rows[s.index as usize][ch]).abs() < 0.06);
        }
    }
}

#[test]
fn a_snapshot_of_the_window_holds_css_and_webgl() {
    let run = front();
    let c = run.result("capture_probe");
    assert_eq!(c["pass"], true, "{c}");
    let ratio = c["info"]["device_pixel_ratio"].as_f64().unwrap();
    let (w, h, rgba) = picture("capture_probe");
    assert_eq!(w as f64, (1280.0 * ratio).round());
    assert_height(h, 800.0, ratio, &c["info"]["room"], "capture_probe");
    // An amber square drawn by CSS at 100,100 to 200,200 (CSS pixels) and, when WebGL exists, stage 1's lit sphere.
    let at = |x: f64, y: f64| {
        let (x, y) = ((x * ratio) as u32, (y * ratio) as u32);
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    assert!(close(at(150.0, 150.0), [0xf2, 0xb3, 0x3d], 8));
    assert!(close(at(20.0, 20.0), [0x12, 0x18, 0x26], 8));
    if !no_webgl_expected() {
        assert!(c["info"]["canvas_region_colours"].as_u64().unwrap() > 500);
    }
}

#[test]
fn both_pages_mount_the_same_app() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    let body = |name: &str| {
        let t = std::fs::read_to_string(ui.join(name)).unwrap();
        t[t.find("<body>").unwrap()..].replace("js/selftest/main-screens.js", "js/main.js")
    };
    assert_eq!(body("index.html"), body("selftest-screens.html"));
    assert_eq!(front().result("app_mounts")["info"]["screen"], "start");
}

#[test]
fn the_tally_adds_up() {
    let t = &front().result("tally")["info"];
    for m in ["app", "own"] {
        assert_eq!(t[m]["parts_sum_to_lines"], true, "{m}");
        assert_eq!(t[m]["equals_backend_seconds"], true, "{m}");
        assert_eq!(t[m]["by_stretch_equals_backend_stretches"], true, "{m}");
        assert!(
            t[m]["longest_focused"].as_u64().unwrap() <= t[m]["focused"].as_u64().unwrap(),
            "{m}"
        );
    }
    // Derived from the library's tests of the same gap shape (Plan B, Task 3).
    assert_eq!(t["own"]["no_index_covers_255_to_285"], true);
    assert_eq!(
        t["app_null_seconds_in_251_to_290"],
        serde_json::json!((251..=289).collect::<Vec<u64>>())
    );
    assert!(area_shares_equal_the_crates(t));
}

/// Whether the shares the page computed for the lines of seconds 60, 120 and 200 are those
/// the crate's `AreaValues::share` gives for the same lines of the session's `metrics.jsonl`.
fn area_shares_equal_the_crates(t: &serde_json::Value) -> bool {
    use open_eno::analysis::areas::AreaBand;
    use open_eno::analysis::pipeline::Metrics;
    let folder = front()
        .dir
        .join("sessions")
        .join(t["session_id"].as_str().unwrap());
    let text = std::fs::read_to_string(folder.join("metrics.jsonl")).unwrap();
    let lines: Vec<Metrics> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut compared = 0;
    for second in [60u64, 120, 200] {
        let line = lines.iter().find(|l| l.second == second).unwrap();
        let areas = line.areas.as_ref().unwrap();
        for (band, name) in [
            (AreaBand::Theta, "theta"),
            (AreaBand::Alpha, "alpha"),
            (AreaBand::Beta, "beta"),
        ] {
            let ours = &t["area_shares"][second.to_string()][name];
            for (i, share) in areas.share(band).iter().enumerate() {
                if (ours[i].as_f64().unwrap() - share).abs() > 1e-12 {
                    return false;
                }
                compared += 1;
            }
        }
    }
    compared == 45
}

#[test]
fn every_screen_is_reached_and_used_by_keyboard() {
    let s = &front().result("shell")["info"];
    assert_eq!(
        s["screens_reached_by_keyboard"],
        // ... then a saved session: started, ended by itself, opened from the Log
        serde_json::json!([
            "start", "fit", "session", "summary", "network", "log", "session", "summary", "log",
            "summary"
        ]),
        "{s:#}"
    );
    assert_eq!(
        s["dialogs_reached_by_keyboard"],
        serde_json::json!(["settings", "about", "sound"])
    );
    assert_eq!(s["focus_on_heading_after_each_change"], true);
    assert_eq!(s["controls_without_a_name"], serde_json::json!([]));
    assert_eq!(s["controls_tab_cannot_reach"], serde_json::json!([]));
    assert_eq!(s["focus_ring_visible"], true);
    assert_eq!(s["still_stops_transitions"], true);
    assert_eq!(s["rejected_command_sentence_in_alert"], true);
    assert_eq!(s["text_not_from_wording_file"], serde_json::json!([]));
    assert_eq!(s["left_or_right_in_text"], serde_json::json!([]));
    assert_eq!(s["first_minute_in_text"], serde_json::json!([]));
    assert_eq!(s["caution_sentence_on_a_screen"], false);
    for screen in ["start", "fit", "session", "summary", "network", "log"] {
        assert_eq!(
            s["contrast"][screen]["below_limits"],
            serde_json::json!([]),
            "{screen}"
        );
    } // Every tab of every screen and dialog is reached with the arrow keys, and what it shows
      // is held to the same limits.
    assert_eq!(
        s["tabs_the_arrow_keys_did_not_reach"],
        serde_json::json!([]),
        "{s:#}"
    );
    let reached: Vec<&str> = s["tabs_reached_by_keyboard"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for tab in [
        "settings: settings-view-tab-signal",
        "settings: settings-view-tab-saving",
        "session: session-view-tab-trace",
        "sound: sound-group-tab-melody",
        "sound: sound-group-tab-following",
        "summary: summary-view-tab-trace",
        "summary: summary-view-tab-tasks",
        "summary: summary-view-tab-brain",
        "saved summary: summary-view-tab-recording",
        "network: network-view-tab-links",
        "network: network-view-tab-tasks",
        "network: network-view-tab-average",
        "log: log-view-tab-tasks",
        "log: log-view-tab-sessions",
        "log: log-view-tab-labels",
    ] {
        assert!(reached.contains(&tab), "{tab} not in {reached:?}");
    }
    for (name, audit) in s["audits"].as_object().unwrap() {
        assert_eq!(
            audit["contrast"]["below_limits"],
            serde_json::json!([]),
            "{name}"
        );
    }
}

/// Every file in `app/ui/assets/` but `VERSION` itself has its SHA-256 in `VERSION`.
fn assert_asset_sums_match_version() {
    use sha2::{Digest, Sha256};
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/assets");
    let version = std::fs::read_to_string(assets.join("VERSION")).unwrap();
    let mut seen = 0;
    for entry in std::fs::read_dir(&assets).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if name == "VERSION" {
            continue;
        }
        let sum = Sha256::digest(std::fs::read(&path).unwrap());
        let hex: String = sum.iter().map(|b| format!("{b:02x}")).collect();
        assert!(
            version.contains(&format!("{hex}  {name}")),
            "VERSION does not hold the sum of {name}: {hex}"
        );
        seen += 1;
    }
    assert!(seen >= 2, "{seen}");
}

#[test]
fn the_glass_head_and_brain_are_drawn() {
    let r = front().result("stage_head_brain");
    if no_webgl_expected() {
        assert_eq!(r["info"]["no_3d_sentence_shown"], true, "{r}");
        return;
    }
    let i = &r["info"];
    assert!(i["lit_fraction"].as_f64().unwrap() > 0.10, "{i:#}");
    assert!(i["background_fraction"].as_f64().unwrap() > 0.30);
    assert!(i["distinct_colours"].as_u64().unwrap() > 500);
    assert_eq!(i["drawn_outside_an_animation_frame"], true);
    assert_eq!(i["arrow_key_turned_the_view"], true);
    assert_eq!(i["point_in_brain_is_inside"], true);
    assert_eq!(i["point_at_scalp_is_inside"], false);
    assert_eq!(i["frames_requested_while_still"], 0);
    let png = std::fs::read(front().dir.join("stage_head_brain.png")).unwrap();
    assert!(png.len() > 20_000);
    assert_asset_sums_match_version();
}

#[test]
fn the_fit_screen_shows_each_contact_as_the_backend_reports_it() {
    let r = &front().result("fit")["info"];
    // The desk recording: a real headset on a desk.
    assert_eq!(r["desk"]["cards_equal_last_contact_event"], true, "{r:#}");
    assert!(r["desk"]["off_contacts"].as_u64().unwrap() >= 1);
    assert_eq!(r["desk"]["advice_names_the_worst_sensor"], true);
    assert_eq!(r["desk"]["off_warning_shown"], true);
    assert_eq!(r["desk"]["says_the_sides_are_not_confirmed"], true, "{r:#}");
    assert_eq!(r["demo"]["says_the_sides_are_not_confirmed"], true, "{r:#}");
    assert_eq!(r["desk"]["start_button_enabled"], true);
    // The demo recording: the cards equal what the backend's contact events say.
    assert_eq!(r["demo"]["cards_equal_last_contact_event"], true);
    assert_eq!(r["waiting_shown_before_the_first_contact"], true);
    assert_eq!(r["shape_and_word_for_every_state"], true);
    assert_eq!(r["enter_on_a_card_turned_the_view"], true);
    assert_eq!(r["signal_strip_drew_four_traces"], true);
    if !no_webgl_expected() {
        // Each contact mark has its state's colour where the view says the contact is.
        assert_eq!(r["desk"]["marks_with_wrong_colour"], serde_json::json!([]));
        assert_eq!(r["demo"]["marks_with_wrong_colour"], serde_json::json!([]));
        assert!(r["demo"]["headset_pixels"].as_u64().unwrap() > 8000);
    }
}

#[test]
fn links_are_drawn_inside_the_brain_and_held_against_flicker() {
    let r = &front().result("brain_view")["info"];
    assert_eq!(r["link_ends_with_middle"], 0, "{r:#}");
    assert_eq!(
        r["display_ids"],
        serde_json::json!([
            "left_upper",
            "right_upper",
            "left_lower",
            "right_lower",
            "middle"
        ])
    );
    assert_eq!(
        r["names_shown"],
        serde_json::json!([
            "Upper · C3",
            "Upper · C4",
            "Lower · A1",
            "Lower · A2",
            "Middle"
        ])
    );
    assert_eq!(r["list_equals_metrics_line"], true);
    assert_eq!(r["links_named_by_sensors"], true);
    assert_eq!(r["at_second_30"]["list_says_links_wait"], true);
    assert_eq!(
        r["at_second_120"]["links_listed_as_shown"],
        r["at_second_120"]["links_held_by_independent_loop"]
    );
    // The hold rule on a built sequence: drawn at 40, not at 45, drawn at 50, then not at 55, 60, 65.
    assert_eq!(
        r["hold"]["shown_seconds"],
        serde_json::json!((40..=60).collect::<Vec<u64>>())
    );
    assert_eq!(r["hold"]["dropped_at"], 61);
    assert_eq!(r["no_reading_line_empties_the_areas"], true);
    assert_eq!(r["caption_lines_present"], true);
    assert_eq!(
        r["band_buttons"],
        serde_json::json!(["theta", "alpha", "beta"])
    );
    if no_webgl_expected() {
        return;
    }
    assert!(r["fibres"]["points"].as_u64().unwrap() > 1000);
    assert!(
        r["fibres"]["outside"].as_f64().unwrap() / r["fibres"]["points"].as_f64().unwrap() <= 0.03
    );
    for view in ["front", "side", "top"] {
        let v = &r["all_six_links"][view];
        assert!(v["lit_pixels"].as_u64().unwrap() > 200, "{view}");
        // Seen from three sides, a link pixel is never outside the brain's outline.
        assert!(
            v["outside_brain_outline"].as_f64().unwrap() / v["lit_pixels"].as_f64().unwrap()
                <= 0.005,
            "{view}"
        );
    }
    assert_eq!(r["at_second_30"]["links_only"]["front"]["lit_pixels"], 0);
    assert_eq!(r["links_switched_off"]["lit_pixels"], 0);
    assert_eq!(r["largest_share_node_is_warmest"], true);
    assert_eq!(r["nodes_with_wrong_colour"], serde_json::json!([]));
}

#[test]
fn start_offers_the_choices_and_a_recording_to_run() {
    let r = &front().result("start")["info"];
    assert_eq!(
        r["kinds"],
        serde_json::json!(["focus", "meditation", "record_only"]),
        "{r:#}"
    );
    assert_eq!(
        r["lengths_seconds"],
        serde_json::json!([900, 1500, 2700, null])
    );
    assert_eq!(r["before_any_source"]["check_the_fit_enabled"], false);
    assert_eq!(r["before_any_source"]["says_no_source"], true);
    assert_eq!(r["before_any_source"]["offers_open_a_recording"], true);
    assert_eq!(r["after_open_replay"]["check_the_fit_enabled"], true);
    assert_eq!(r["after_open_replay"]["shows_name_not_path"], true);
    assert_eq!(
        r["after_open_replay"]["save_switch_disabled_and_says_why"],
        true
    );
    assert_eq!(r["speed_choice_reopened_at"], 16.0);
    assert_eq!(r["record_only_locks_music_and_brain_view"], true);
    assert_eq!(r["choices_survive_a_reload_of_settings"], true);
    assert_eq!(r["with_no_sessions"]["says_nothing_saved"], true);
    assert_eq!(r["arrow_keys_change_the_kind"], true);
    assert_eq!(r["settings"]["measure_default"], "app");
    assert_eq!(r["settings"]["measure_saved_and_read_back"], "own");
    assert_eq!(r["settings"]["folder_shown_as_last_name_only"], true);
    assert_eq!(r["settings"]["baseline_out_of_range_refused"], true);
    assert_eq!(r["settings"]["measure_set_back"], "app");
    assert_eq!(r["about"]["credits_lines"], 4);
    assert_eq!(r["about"]["head_scan_line_present"], true);
    assert_eq!(
        r["whole_session_from_the_recording"]["screen_after_end"],
        "summary"
    );
    assert_eq!(r["whole_session_from_the_recording"]["saved"], false);
    for state in [
        "contrast_no_source",
        "contrast_with_source",
        "contrast_record_only",
    ] {
        assert_eq!(r[state]["below_limits"], serde_json::json!([]), "{state}");
    }
    assert_eq!(
        r["settings"]["contrast"]["below_limits"],
        serde_json::json!([])
    );
    assert_eq!(
        r["about"]["contrast"]["below_limits"],
        serde_json::json!([])
    );
}

fn no_audio_device_expected() -> bool {
    std::env::var("OPEN_ENO_TEST_EXPECT_NO_AUDIO_DEVICE").is_ok_and(|v| v == "1")
}

#[test]
fn a_focus_session_runs_from_start_to_summary_on_the_demo_recording() {
    let r = &front().result("session_focus")["info"];
    assert_eq!(r["label_equals_app_state_at_every_second"], true, "{r:#}");
    assert_eq!(r["label_alone_no_other_words"], true);
    assert_eq!(r["not_clean_seconds_dimmed_and_said"], true);
    assert_eq!(r["baseline_words_follow_the_session_event"], true);
    assert_eq!(r["baseline_closed_words_name_the_closing_second"], true);
    assert_eq!(r["clock_equals_lines_at_every_sample"], true);
    assert_eq!(r["task_switches_sent"], 2);
    assert_eq!(r["task_clock_restarted_on_switch"], true);
    assert_eq!(r["marker_sent"], 1);
    assert_eq!(r["time_in_state_equals_tally"], true);
    assert_eq!(r["no_reading_shown_during_the_gap"], true);
    assert_eq!(r["trace_empty_during_the_gap"], true);
    if no_audio_device_expected() {
        // A machine with no sound output: the sound says it is not playing.
        assert_ne!(r["sound_status_while_running"], "off");
    } else {
        assert_eq!(r["sound_status_while_running"], "running");
    }
    assert_eq!(r["sound_status_after_end"], "off");
    assert_eq!(r["sound_dialog_is_the_stage_5_panel"], true);
    assert_eq!(r["sound_dialog_caution_sentence"], false);
    assert_eq!(r["fit_dialog_opened_and_session_kept_counting"], true);
    assert_eq!(r["two_presses_of_end_sent_one_command"], true);
    assert_eq!(r["late_metrics_after_end_ignored"], true);
    assert_eq!(r["screen_after_end"], "summary");
    assert_eq!(r["label_with_markup_shown_as_text"], true);
    assert_eq!(r["label_field_maxlength"], 60);
    assert_eq!(r["saved"], true);
    assert_eq!(r["contrast"]["below_limits"], serde_json::json!([]));
    let own = &front().result("session_own")["info"];
    assert_eq!(own["label_equals_state_at_every_second"], true, "{own:#}");
    assert_eq!(own["baseline_label_until_the_closing_second"], true);
    assert_eq!(own["trace_level_line_at"], 3.5);
    assert_eq!(own["contrast"]["below_limits"], serde_json::json!([]));
}

#[test]
fn record_only_and_poor_signal_say_so() {
    let r = &front().result("session_desk")["info"];
    assert_eq!(r["kind"], "record_only", "{r:#}");
    assert_eq!(r["brain_panel_present"], false);
    assert_eq!(r["sound_started"], false);
    assert_eq!(r["state_words_shown"], serde_json::json!([]));
    assert_eq!(r["usable_signal_line_equals_metrics"], true);
    // A percentage is written with the number and the sign together.
    let seen = r["usable_lines_seen"].as_array().unwrap();
    assert!(!seen.is_empty(), "{r:#}");
    for line in seen {
        let line = line.as_str().unwrap();
        let (before, after) = line.split_once('%').unwrap_or_else(|| panic!("{line}"));
        assert!(before.ends_with(|c: char| c.is_ascii_digit()), "{line}");
        assert_eq!(after, " of the last 18 seconds", "{line}");
    }
    assert_eq!(r["contact_summary_says_a_contact_is_off"], true);
    assert_eq!(r["saved"], true);
    assert_eq!(r["contrast"]["below_limits"], serde_json::json!([]));
    let m = &front().result("session_meditation")["info"];
    assert_eq!(m["time_in_state_word"], "calm", "{m:#}");
    assert_eq!(m["time_in_state_equals_tally"], true);
    assert_eq!(m["saved"], true);
    let w = &front().result("session_waiting")["info"];
    assert_eq!(w["waiting_words_shown_after_the_setting"], true, "{w:#}");
    assert_eq!(w["readings_count_equals_session_event"], true);
    assert_eq!(w["contrast"]["below_limits"], serde_json::json!([]));
}

#[test]
fn the_summary_shows_the_numbers_that_were_saved() {
    let r = &front().result("summary")["info"];
    for s in ["focus", "meditation", "desk"] {
        assert_eq!(r[s]["totals_equal_backend_seconds"], true, "{s} {r:#}");
        assert_eq!(r[s]["task_table_equals_backend_tasks"], true, "{s}");
        assert_eq!(r[s]["samples_and_lost_equal_entry"], true, "{s}");
        assert_eq!(r[s]["shows_a_path"], false, "{s}");
        assert_eq!(
            r[s]["contrast"]["below_limits"],
            serde_json::json!([]),
            "{s}"
        );
    }
    assert_eq!(
        r["focus"]["score_text"],
        format!("Focus score {}", r["focus"]["backend_scores"]["focus"])
    );
    assert_eq!(r["focus"]["what_is_this_opens_the_explanation"], true);
    assert_eq!(
        r["focus"]["not_clean_count_shown"],
        r["focus"]["backend_scores"]["not_clean_s"]
    );
    assert_eq!(r["focus"]["not_clean_words_equal_backend"], true);
    assert_eq!(r["focus"]["baseline_words_name_the_closing_second"], true);
    assert_eq!(r["focus"]["totals_sum_to_length"], true);
    assert_eq!(r["focus"]["other_measure_equals_backend"], true);
    assert_eq!(r["focus"]["longest_equals_backend"], true);
    assert_eq!(r["focus"]["trace_covers_the_session"], true);
    assert_eq!(r["focus"]["table_holds_no_markup"], true);
    assert_eq!(r["focus"]["task_rows"], 3);
    assert_eq!(r["focus"]["lost_samples_shown"], 7500);
    assert_eq!(r["focus_own_first"]["totals_equal_backend_own"], true);
    assert_eq!(r["focus_own_first"]["totals_come_before_scores"], true);
    assert_eq!(r["focus_own_first"]["scores_in_the_second_row"], true);
    assert_eq!(
        r["focus_own_first"]["task_state_cells_equal_backend_own"],
        true
    );
    assert_eq!(
        r["meditation"]["score_text"],
        format!("Calm score {}", r["meditation"]["backend_scores"]["calm"])
    );
    assert_eq!(r["meditation"]["first_score_is_calm"], true);
    assert_eq!(r["desk"]["state_totals_present"], false);
    assert_eq!(r["desk"]["scores_present"], false);
    assert_eq!(r["desk_as_focus"]["baseline_never_words_shown"], true);
    assert_eq!(r["desk_as_focus"]["totals_equal_summary"], true);
    assert_eq!(r["not_saved"]["says_not_saved"], true);
    assert_eq!(r["not_saved"]["in_list_sessions"], false);
    assert_eq!(r["not_saved"]["shows_a_path"], false);
    assert_eq!(r["first_minute_in_text"], serde_json::json!([]));
    // Eight hours of lines (the demo's real lines, repeated) are drawn quickly.
    assert_eq!(r["eight_hours"]["lines"], 28800);
    assert_eq!(r["eight_hours"]["at_most_two_points_a_column"], true);
    assert!(r["eight_hours"]["trace_draw_ms"].as_f64().unwrap() < 100.0);
    assert!(r["eight_hours"]["tally_ms"].as_f64().unwrap() < 100.0);
    assert_eq!(r["done_goes_to_start"], true);
}

/// How long the backend takes to read a session of eight hours: the Focus session the run
/// saved, copied with its lines repeated to 28800. Measured and printed; the Summary waits
/// this long before it shows such a session.
#[test]
fn an_eight_hour_session_is_read_back() {
    let run = front();
    let sessions = run.dir.join("sessions");
    let found = open_eno_app::log::scan(&sessions).unwrap();
    let focus = found
        .sessions
        .iter()
        .find(|s| s.tasks.iter().any(|t| t.label.as_deref() == Some("Email")))
        .expect("a saved Focus session with tasks");
    let long = support::TempDir::new("screens-eight-hours");
    let copy = long.path().join(&focus.id);
    fn copy_all(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                copy_all(&entry.path(), &to.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }
    copy_all(&sessions.join(&focus.id), &copy);
    let text = std::fs::read_to_string(copy.join("metrics.jsonl")).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let mut out = String::new();
    for second in 1..=28800u64 {
        let mut line = lines[(second as usize - 1) % lines.len()].clone();
        line["second"] = serde_json::json!(second);
        out.push_str(&serde_json::to_string(&line).unwrap());
        out.push('\n');
    }
    std::fs::write(copy.join("metrics.jsonl"), &out).unwrap();
    let began = std::time::Instant::now();
    let whole = open_eno_app::log::read(long.path(), &focus.id).unwrap();
    let took = began.elapsed();
    println!(
        "read_session on {} lines ({:.1} MB of metrics): {:.0} ms",
        whole.metrics.len(),
        out.len() as f64 / 1e6,
        took.as_secs_f64() * 1e3
    );
    assert_eq!(whole.metrics.len(), 28800);
}

#[test]
fn the_network_screen_replays_the_saved_links() {
    let r = &front().result("network")["info"];
    assert_eq!(
        r["bands"],
        serde_json::json!(["theta", "alpha", "beta"]),
        "{r:#}"
    );
    assert_eq!(r["panel_line_equals_metrics_at_scrubbed_second"], true);
    assert_eq!(r["panel_links_equal_held_links"], true);
    assert_eq!(r["arrow_key_moved_scrubber_by_one_second"], true);
    assert_eq!(r["strip_windows"], r["lines_with_links_in_metrics"]);
    assert_eq!(r["strip_empty_before_second_40"], true);
    assert_eq!(r["strip_empty_where_not_drawn"], true);
    assert_eq!(r["by_task_means_equal_independent_sum"], true);
    assert_eq!(r["windows_in_rows_add_up"], true);
    assert_eq!(r["strongest_equal_held"], true);
    assert_eq!(r["position_words_name_minute_and_task"], true);
    // Played, not stepped, also where the system asks for less motion.
    assert_eq!(r["play_words_while_playing"], "Pause", "{r:#}");
    assert_eq!(r["play_reached_the_end"], true);
    assert_eq!(r["reduced_motion_steps_one_second_a_press"], true);
    assert_eq!(r["back_goes_to_summary"], true);
    assert_eq!(r["desk_session_says_no_links"], true);
    assert_eq!(r["contrast"]["below_limits"], serde_json::json!([]));
    assert_eq!(r["desk_contrast"]["below_limits"], serde_json::json!([]));
}

/// The Log in three time zones, each in a run of its own that saves the same two sessions
/// (begun on Monday 14 December 2026 at 11:05 UTC and on Sunday 20 December at 23:58 UTC).
/// The page works the days and weeks out from the zone's calendar; the first stretch of each
/// session is also given here by hand.
#[test]
fn the_log_puts_each_stretch_on_the_day_it_began_in_the_computers_time_zone() {
    // zone, minutes ahead of UTC in December, then for each session's first stretch: the
    // Monday of its week, its day (0 is Monday) and the time of day shown; last, the week
    // and the day of the task begun 150 s into the late session, a little after midnight UTC.
    let zones = [
        (
            "UTC",
            0,
            ("2026-12-14", 0, "11:05"),
            ("2026-12-14", 6, "23:58"),
            ("2026-12-21", 0),
        ),
        (
            "America/Los_Angeles",
            -480,
            ("2026-12-14", 0, "03:05"),
            ("2026-12-14", 6, "15:58"),
            ("2026-12-14", 6),
        ),
        (
            "Pacific/Auckland",
            780,
            ("2026-12-14", 1, "00:05"),
            ("2026-12-21", 0, "12:58"),
            ("2026-12-21", 0),
        ),
    ];
    for (zone, minutes, monday_session, sunday_session, task) in zones {
        let tag = format!("screens-zones-{}", zone.replace('/', "-"));
        let run = run_app_with(
            &tag,
            &[
                ("OPEN_ENO_APP_SELFTEST_CHECKS", "zones"),
                ("TZ", zone),
                ("__XPC_TZ", zone),
            ],
        );
        let z = run.result("zones");
        assert_eq!(z["pass"], true, "{zone}: {z:#}");
        let r = &z["info"];
        // The page really was in that zone.
        assert_eq!(r["zone"], zone, "{r:#}");
        assert_eq!(r["offset_minutes_in_december"], minutes, "{zone}");
        assert_eq!(
            r["sessions"],
            serde_json::json!([
                "2026-12-14T11-05-00Z-focus",
                "2026-12-20T23-58-00Z-meditation"
            ]),
            "{zone}"
        );
        for (i, (monday, weekday, clock)) in [monday_session, sunday_session].iter().enumerate() {
            let first = &r["first_stretches"][i];
            assert_eq!(first["monday"], *monday, "{zone}: {first}");
            assert_eq!(first["weekday"], *weekday, "{zone}: {first}");
            assert_eq!(first["clock"], *clock, "{zone}: {first}");
        }
        let begun = &r["task_begun"];
        assert_eq!(begun.as_array().unwrap().len(), 1, "{zone}: {r:#}");
        assert!(
            begun[0]["began_utc"]
                .as_str()
                .unwrap()
                .starts_with("2026-12-21T00:0"),
            "{zone}: {begun}"
        );
        assert_eq!(begun[0]["monday"], task.0, "{zone}: {begun}");
        assert_eq!(begun[0]["weekday"], task.1, "{zone}: {begun}");
        // The Log opens at the week of the newest session, and every week it shows holds
        // the stretches that began in it, on their days, and says so when it holds none.
        assert_eq!(r["week_first_shown"], sunday_session.0, "{zone}: {r:#}");
        assert_eq!(r["week_first_shown"], r["newest_session_monday"], "{zone}");
        assert_eq!(r["weeks"].as_array().unwrap().len(), 4, "{zone}");
        assert_eq!(r["weeks_wrong"], serde_json::json!([]), "{zone}: {r:#}");
        let rows: u64 = r["weeks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["wanted_rows"].as_u64().unwrap())
            .sum();
        assert_eq!(rows, r["stretches"].as_u64().unwrap(), "{zone}");
        assert_eq!(rows, 4, "{zone}: {r:#}");
        assert_eq!(r["weeks"][0]["says_empty"], true, "{zone}");
        assert_eq!(run.all["console"], serde_json::json!([]), "{zone}");
    }
}

#[test]
fn the_log_adds_up_by_day_and_label_and_exports() {
    let r = &front().result("log")["info"];
    assert_eq!(r["week_shown"], "2026-12-14", "{r:#}");
    assert_eq!(r["entries_rows"], r["stretches_in_list_sessions_this_week"]);
    assert_eq!(r["day_totals_equal_sum_of_stretches"], true);
    assert_eq!(r["bars_equal_day_totals"], true);
    assert_eq!(r["label_totals_equal_sum_of_stretches"], true);
    // The session that began on Sunday 20 December at 23:58 is in this week, on Sunday.
    assert_eq!(r["late_session_day_index"], 6);
    // It ran past midnight (UTC): the stretch that began then is in the week after, on Monday.
    assert_eq!(r["stretches_begun_after_the_week"], 1, "{r:#}");
    assert_eq!(r["week_after_holds_what_began_in_it"], true, "{r:#}");
    assert_eq!(r["later_week_is_empty_and_says_so"], true);
    assert_eq!(r["back_to_the_week"], true);
    assert_eq!(r["filter_by_label_rows_all_have_label"], true);
    assert_eq!(r["all_rows_again"], true);
    assert_eq!(r["entry_opened_its_summary"], true);
    assert_eq!(r["csv"]["rows"], r["stretches_in_list_sessions"]);
    assert_eq!(r["csv"]["file_name_shown"], "open-eno-work-log.csv");
    assert_eq!(r["csv"]["words_equal_template"], true);
    assert_eq!(r["csv"]["shows_a_path"], false);
    assert_eq!(r["csv"]["two_presses_one_file"], true);
    assert_eq!(r["labels_saved_as_written"], true);
    assert_eq!(r["skipped_folder_named"], true);
    assert_eq!(r["skipped_gone_after"], true);
    assert_eq!(r["empty_says_so"], true);
    assert_eq!(r["two_hundred_sessions"]["render_ms_under_200"], true);
    assert_eq!(r["contrast"]["below_limits"], serde_json::json!([]));
}

/// The cells of a CSV text: fields in double quotes may hold commas, line ends and doubled
/// quotes.
fn csv_rows(path: &std::path::Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => row.push(std::mem::take(&mut cell)),
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                other => cell.push(other),
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

#[test]
fn a_label_with_commas_and_quotes_comes_back_from_the_csv() {
    let run = front();
    // The Log's check exported it into the run's own folder.
    run.result("log");
    let csv = run.dir.join("open-eno-work-log.csv");
    let label = "Read, \"notes\" <b>";
    let rows = csv_rows(&csv);
    assert!(rows.len() > 1, "{}", rows.len());
    assert!(rows.iter().all(|row| row.len() == rows[0].len()));
    assert_eq!(
        rows.iter()
            .filter(|row| row.iter().any(|cell| cell == label))
            .count(),
        1
    );
}

/// A run of its own in which the checks hide the window.
fn hidden() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        run_app_with(
            "screens-hidden",
            &[("OPEN_ENO_APP_SELFTEST_CHECKS", "hidden")],
        )
    })
}

#[test]
fn a_session_runs_correctly_with_the_window_hidden() {
    let run = hidden(); // demo, Focus, speed 20, window hidden a second after the start
    let whole = run.result("hidden_session");
    let r = &whole["info"];
    assert_eq!(r["page"]["after"]["visibility"], "hidden", "{whole:#}");
    assert_eq!(r["lines_received"], 300);
    assert_eq!(r["clock_text_at_end"], "5:00");
    assert_eq!(r["time_in_state_equals_tally"], true);
    assert_eq!(r["summary_totals_equal_saved"], true);
    assert_eq!(r["animation_frames_requested_by_screens"], 0);
}

#[test]
fn a_window_shown_again_is_right_within_a_second() {
    let r = &hidden().result("shown_again")["info"];
    println!(
        "hidden from second {}; the page had second {} when shown; agreed after {} ms",
        r["hidden_from_second"], r["page_had_second_while_hidden"], r["agreed_after_ms"]
    );
    assert_eq!(
        r["screen_equals_current_state_within_a_second"], true,
        "{r:#}"
    );
}

/// A run of its own: a page that missed events, a page loaded during a session, and a
/// session that began a new baseline.
fn resync() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        run_app_with(
            "screens-resync",
            &[("OPEN_ENO_APP_SELFTEST_CHECKS", "resync")],
        )
    })
}

#[test]
fn a_page_held_back_shows_the_backends_clock_and_time_in_state() {
    // demo at 4 x, not saved; the page gets no events from second 70 for 60 s of the session
    let r = &resync().result("held_back")["info"];
    println!(
        "held from second {}; the page had second {} and {} lines; the backend was at {}",
        r["held_from_second"],
        r["page_had_second_while_held"],
        r["lines_the_page_had_while_held"],
        r["backend_second_at_release"]
    );
    assert!(
        r["backend_second_at_release"].as_u64().unwrap()
            >= r["page_had_second_while_held"].as_u64().unwrap() + 50,
        "the page was not held back: {r:#}"
    );
    assert_eq!(r["screen_equals_backend_at_release"], true, "{r:#}");
    assert_eq!(r["page_misses_lines"], true, "{r:#}");
    assert_eq!(r["screen_equals_backend_twenty_seconds_on"], true, "{r:#}");
    assert_eq!(r["missed_sentence_names_the_gap"], true);
}

#[test]
fn a_page_held_back_over_the_end_of_a_long_gap_calls_only_the_seconds_after_it_missed() {
    // demo cut in two, 300 s apart, not saved; the page gets no event from the loss of the
    // link until four seconds into the new part
    let r = &resync().result("gap_then_held")["info"];
    assert_eq!(
        r["first_lines_of_the_new_part_never_arrived"], true,
        "{r:#}"
    );
    assert_eq!(r["missed_is_only_what_followed_the_gap"], true, "{r:#}");
    assert_eq!(r["words_name_those_seconds"], true, "{r:#}");
}

/// The two hooks the checks use (holding events back, the list of 3D views) work only in a
/// page whose `<html>` says it is a self-test page; the app's own page does not say so.
#[test]
fn the_self_test_hooks_do_nothing_in_the_apps_own_page() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    let read = |name: &str| std::fs::read_to_string(ui.join(name)).unwrap();
    assert!(!read("index.html").contains("data-selftest"));
    assert!(read("selftest-screens.html").contains("<html lang=\"en\" data-selftest>"));
    let backend = read("js/backend.js");
    assert!(backend.contains("held = SELFTEST && Boolean(on);"));
    assert!(backend
        .contains("const SELFTEST = document.documentElement.hasAttribute(\"data-selftest\");"));
    let stage = read("js/scene3d/stage.js");
    assert!(stage.contains("if (SELFTEST) liveStages.add(stage);"));
    assert_eq!(stage.matches("liveStages.add(").count(), 1);
    // Neither is put where a page's own script could reach it without importing the module.
    for file in ["js/backend.js", "js/scene3d/stage.js", "js/app.js"] {
        let text = read(file);
        assert!(
            !text.contains("window.setHeld") && !text.contains("globalThis."),
            "{file}"
        );
    }
}

#[test]
fn a_view_on_a_tab_that_is_not_shown_draws_nothing_and_draws_when_chosen() {
    // demo at 4 x, a running Focus session
    let r = &front().result("tabs_not_shown")["info"];
    let away = &r["trace_while_away"];
    assert!(away["seconds"].as_u64().unwrap() >= 8, "{r:#}");
    assert_eq!(away["draws"], 0, "{r:#}");
    assert!(r["trace_drawn_when_chosen"].as_u64().unwrap() >= 1, "{r:#}");
    assert_eq!(r["trace_away_again"], 0, "{r:#}");
    if no_webgl_expected() {
        assert_eq!(r["webgl"], false);
        return;
    }
    let brain = &r["brain_while_away"];
    assert!(brain["seconds"].as_u64().unwrap() >= 8, "{r:#}");
    assert_eq!(brain["requested"], 0, "{r:#}");
    assert_eq!(brain["frames"], 0, "{r:#}");
    assert!(
        r["brain_frames_when_chosen"].as_u64().unwrap() >= 1,
        "{r:#}"
    );
}

#[test]
fn a_long_gap_starts_a_new_baseline_and_the_screen_says_so() {
    // demo cut in two, 300 s apart
    let r = &resync().result("new_baseline")["info"];
    assert_eq!(r["new_part_begins_after_the_gap"], true, "{r:#}");
    assert_eq!(r["phase_is_baseline_again"], true, "{r:#}");
    assert_eq!(
        r["says_a_new_baseline_with_its_own_progress"], true,
        "{r:#}"
    );
    assert_eq!(r["progress_is_within_the_setting"], true);
    assert_eq!(r["no_held_back_sentence"], true, "{r:#}");
    assert_eq!(r["agrees_with_backend"]["equal"], true, "{r:#}");
    assert_eq!(r["closed_no_sooner_than_its_setting"], true, "{r:#}");
    assert_eq!(r["closed_words_right"], true, "{r:#}");
}

#[test]
fn a_page_loaded_during_a_session_shows_it_and_can_end_it() {
    let r = &resync().result("loaded_during_a_session")["info"];
    assert_eq!(r["session_known"], true, "{r:#}");
    assert_eq!(r["shows_the_session"], true, "{r:#}");
    assert_eq!(r["screen_equals_backend_after_loading"], true, "{r:#}");
    assert_eq!(r["lines_read_back_from_the_saved_session"], true);
    assert_eq!(r["ended_and_summary_shown"], true);
}

#[test]
fn the_log_marks_a_part_with_no_recording_and_shows_the_note() {
    // demo cut in two; the folder of the second part cannot be made
    let r = &resync().result("log_notes")["info"];
    assert_eq!(r["backend_says_one_part_has_no_recording"], true, "{r:#}");
    assert_eq!(r["backend_has_a_sentence"], true, "{r:#}");
    assert!(r["rows_of_the_session"].as_u64().unwrap() >= 1, "{r:#}");
    assert_eq!(r["every_row_marks_the_part"], true, "{r:#}");
    assert_eq!(r["note_button"], true, "{r:#}");
    // The whole of what the session's file says, not a line of it with an ellipsis.
    assert_eq!(r["note_words_are_the_backends_sentence"], true, "{r:#}");
    for width in ["1024", "1440"] {
        let fit = &r["note_fits"][width];
        assert_eq!(fit["wrong"], serde_json::json!([]), "{width}: {r:#}");
        assert_eq!(fit["cut"], false, "{width}: {r:#}");
    }
}

/// A run of its own in which the web view is reloaded while a session runs.
fn reload() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        run_app_with(
            "screens-reload",
            &[("OPEN_ENO_APP_SELFTEST_CHECKS", "reload")],
        )
    })
}

#[test]
fn a_web_view_reloaded_during_a_session_shows_it_and_plays_its_sound_again_by_itself() {
    // demo at 4 x, saved, with music; `location.reload()` at second 40
    let r = &reload().result("after_the_reload")["info"];
    assert_eq!(r["address_says_reloaded"], true, "{r:#}");
    assert_eq!(r["before"]["sound_before"], "running", "{r:#}");
    assert_eq!(r["screen"], "session", "{r:#}");
    assert_eq!(r["session_is_the_one_before"], true, "{r:#}");
    assert_eq!(r["end_is_offered"], true, "{r:#}");
    assert_eq!(r["clock_is_the_backends"], true, "{r:#}");
    assert_eq!(r["went_on_from_before"], true, "{r:#}");
    assert_eq!(r["task_shown"], "Before the reload", "{r:#}");
    assert!(r["lines_read_back"].as_u64().unwrap() >= 30, "{r:#}");
    // The new page was given no press: no sound yet, and the button that brings it back.
    // In this app's web view no kind of media needs a press (the web view library, wry,
    // sets that up unless told otherwise: its `autoplay` is on by default). So the reloaded
    // page plays the session's sound again by itself: the audio context runs and its clock
    // moves, and the screen says nothing about the sound and offers no button.
    assert_eq!(r["sound_status"], "running", "{r:#}");
    assert_eq!(r["audio_context_state"], "running", "{r:#}");
    assert!(r["audio_clock_moved_s"].as_f64().unwrap() > 0.3, "{r:#}");
    assert_eq!(r["sound_words"], "", "{r:#}");
    assert_eq!(r["bring_back_shown"], false, "{r:#}");
    assert_eq!(r["ended_and_summary_shown"], true, "{r:#}");
}

#[test]
fn a_session_ended_at_its_limit_has_a_note_and_the_log_shows_it_whole() {
    // demo, with the longest a session may last set to 20 s for this run
    let r = &resync().result("session_note")["info"];
    assert_eq!(r["note_is_the_engines"], true, "{r:#}");
    assert_eq!(r["note_button"], true, "{r:#}");
    assert_eq!(r["note_words_are_the_backends_sentence"], true, "{r:#}");
    for width in ["1024", "1440"] {
        let fit = &r["note_fits"][width];
        assert_eq!(fit["wrong"], serde_json::json!([]), "{width}: {r:#}");
        assert_eq!(fit["cut"], false, "{width}: {r:#}");
    }
}

#[test]
fn a_lost_link_pauses_the_screen_and_the_session_goes_on() {
    let r = &front().result("lost_link")["info"];
    // demo cut into two parts, 30 s apart: a short gap keeps the baseline, so after the gap
    // the session is in the phase it was in before.
    assert_eq!(
        r["phase_after_reconnecting_equals_phase_before"], true,
        "{r:#}"
    );
    assert_eq!(r["reconnecting_seen_once"], true);
    assert_eq!(r["last_phase"], "ended");
    assert_eq!(r["alert_said_the_reason_and_trying_again"], true);
    if !no_audio_device_expected() {
        assert_eq!(r["sound_paused_then_resumed"], true);
    }
    assert_eq!(r["clock_stopped_while_reconnecting"], true);
    assert_eq!(r["summary_says_in_parts"], true);
    assert_eq!(r["summary_parts"], 2);
}

#[test]
fn a_session_that_can_no_longer_be_saved_says_so_and_goes_on() {
    let r = &front().result("save_error")["info"];
    assert_eq!(r["screen_says_the_save_error"], true, "{r:#}");
    assert_eq!(r["save_error_holds_a_path"], false);
    assert_eq!(r["session_counted_on"], true);
    assert_eq!(r["summary_says_the_save_error"], true);
}

#[test]
fn a_session_cut_short_by_a_quit_is_offered_as_unfinished() {
    let dir = fresh_target_dir("screens-quit");
    let scenario = scenario();
    let env = [
        PAGE,
        ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "300"),
        ("OPEN_ENO_APP_SELFTEST_SCENARIO", scenario.to_str().unwrap()),
        ("TZ", "UTC"),
        ("__XPC_TZ", "UTC"),
        ("OPEN_ENO_APP_SELFTEST_CHECKS", "start_then_wait"),
    ];
    // Run 1: a saved Focus session on demo at speed 1; the app is killed once it has
    // reported second 20.
    let mut child = support::app::spawn_app_in(BIN, &dir, &env);
    let began = std::time::Instant::now();
    loop {
        let progress = support::app::read_json(&dir.join("progress.json"));
        let reached = progress["results"].as_array().is_some_and(|list| {
            list.iter()
                .any(|r| r["name"] == "session_second_20" && r["pass"] == true)
        });
        if reached {
            break;
        }
        if began.elapsed() > std::time::Duration::from_secs(120) {
            let _ = child.kill();
            panic!("the first run never reported second 20: {progress:#}");
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    // Run 2: Start and the Log show it, marked unfinished, and its Summary opens.
    let run = run_app_at(&dir, &[("OPEN_ENO_APP_SELFTEST_CHECKS", "unfinished")]);
    let r = &run.result("unfinished")["info"];
    assert_eq!(r["sessions_listed"], 1, "{r:#}");
    assert_eq!(r["marked_unfinished_on_start"], true);
    assert_eq!(r["marked_unfinished_in_log"], true);
    assert_eq!(r["summary_opened_and_says_unfinished"], true);
    assert!(r["seconds_shown"].as_u64().unwrap() >= 15);
}

#[test]
fn reduced_motion_stops_everything_that_moves_on_its_own() {
    let r = &front().result("still")["info"];
    assert_eq!(r["css_transitions_with_duration"], 0, "{r:#}");
    assert_eq!(r["css_animations_running"], 0);
    if no_webgl_expected() {
        assert_eq!(r["webgl"], false);
    } else {
        assert_eq!(r["two_brain_renders_a_second_apart_differ_in_pixels"], 0);
    }
    assert_eq!(r["play_steps_once_per_press"], true);
    assert_eq!(r["follows_the_system_setting"], true);
}

/// The run that makes the pictures of the README and the guide: a run of its own, so that
/// Start can be pictured before anything is opened and the Log holds only its two sessions.
fn shots() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        run_app_with(
            "screens-shots",
            &[("OPEN_ENO_APP_SELFTEST_CHECKS", "shots")],
        )
    })
}

const SHOTS: [&str; 12] = [
    "start",
    "start_recording_open",
    "fit",
    "session",
    "session_no_reading",
    "summary",
    "summary_what_is_this",
    "network",
    "log",
    "sound_settings",
    "settings",
    "about",
];

#[test]
fn every_screen_has_a_picture_and_fits_the_smallest_window() {
    let run = shots();
    let r = &run.result("shots")["info"];
    let ratio = r["device_pixel_ratio"].as_f64().unwrap();
    for name in SHOTS {
        let (w, h, rgba) = picture_in(&run.dir, &format!("shot_{name}"));
        assert_eq!(w as f64, (1440.0 * ratio).round(), "{name}");
        assert_height(h, 900.0, ratio, &r["room"], name);
        assert!(distinct_colours(&rgba) > 300, "{name}");
        assert_eq!(r[name]["screen_text_present"], true, "{name}");
        assert_eq!(
            r[name]["text_with_a_slash_path"],
            serde_json::json!([]),
            "{name}"
        );
    }
    // At 1024 by 700 nothing is cut off and nothing covers anything.
    for screen in ["start", "fit", "session", "summary", "network", "log"] {
        assert_eq!(
            r["smallest_window"][screen]["elements_cut_off"],
            serde_json::json!([]),
            "{screen}"
        );
        assert_eq!(
            r["smallest_window"][screen]["elements_overlapping"],
            serde_json::json!([]),
            "{screen}"
        );
    }
    assert_eq!(r["smallest_window"]["session"]["end_session_in_view"], true);
}

#[test]
fn the_readmes_and_guide_show_the_committed_pictures() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (doc, prefix) in [
        ("README.md", "docs/app/screens/"),
        ("app/README.md", "../docs/app/screens/"),
        ("docs/app/guide.md", "screens/"),
    ] {
        let text = std::fs::read_to_string(root.join(doc)).unwrap();
        for file in [
            "start.png",
            "fit.png",
            "session.png",
            "summary.png",
            "network.png",
            "log.png",
        ] {
            assert!(
                text.contains(&format!("]({prefix}{file})")),
                "{doc}: {file}"
            );
            let png = std::fs::read(root.join("docs/app/screens").join(file)).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        }
        assert!(!text.contains("```sh"), "{doc}");
    }
    let credits = std::fs::read_to_string(root.join("docs/app/credits.md")).unwrap();
    assert!(
        credits.contains("Infinite, 3D Head Scan")
            && credits.contains("Lee Perry-Smith")
            && credits.contains("CC BY 3.0")
    );
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains("These are numbers computed from four sensors. They are not a measurement of how calm or focused you were."));
}

/// The run that draws the brain alone, as the brain view draws it and as a solid shape.
fn surface() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        run_app_with(
            "screens-surface",
            &[("OPEN_ENO_APP_SELFTEST_CHECKS", "surface")],
        )
    })
}

#[test]
fn the_brain_view_shows_only_the_nearest_part_of_the_surface() {
    // The brain is see-through. Where a part of the surface behind the nearest one is
    // blended in too, the cortex shows patches of another shade: at no more than 1 point
    // in 200 inside the outline may the picture differ from one layer over the ground.
    let r = &surface().result("brain_surface")["info"];
    if no_webgl_expected() {
        assert_eq!(r["webgl_available"], false);
        assert_eq!(r["no_3d_sentence_shown"], true);
        return;
    }
    assert_eq!(r["webgl_available"], true);
    for view in ["default", "front", "side", "top", "back"] {
        let v = &r["views"][view];
        println!(
            "{view}: {} of {} points with more than one layer (worst difference {})",
            v["points_with_more_than_one_layer"], v["points_inside_the_outline"], v["worst"]
        );
    }
    for view in ["default", "front", "side", "top", "back"] {
        let v = &r["views"][view];
        assert!(
            v["points_inside_the_outline"].as_u64().unwrap() > 50_000,
            "{view}: {v}"
        );
        assert!(v["share"].as_f64().unwrap() <= 0.005, "{view}: {v}");
    }
    assert_eq!(r["pictures"].as_array().unwrap().len(), 5);
}

/// The run that looks at every screen and dialog for anything that scrolls or is cut off.
fn noscroll() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        run_app_with(
            "screens-noscroll",
            &[("OPEN_ENO_APP_SELFTEST_CHECKS", "noscroll")],
        )
    })
}

#[test]
fn nothing_scrolls_and_every_control_is_inside_the_window() {
    let r = &noscroll().result("noscroll")["info"];
    println!(
        "{} states looked at; {} labels cut with an ellipsis and a title",
        r["states"], r["found"]["ellipsis"]
    );
    assert_eq!(r["stages_that_stopped"], serde_json::json!({}));
    assert!(r["states"].as_u64().unwrap() >= 200, "{}", r["states"]);
    // at the smallest size, the usual one and one between them
    for at in ["@1024", "@1200", "@1440"] {
        let n = r["found"]["states"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|k| k.as_str().unwrap().contains(at))
            .count();
        assert!(n >= 60, "{at}: {n}");
    }
    // A running session with twelve long labels: each tab and the pages of the desk's labels,
    // at every size.
    let states: Vec<&str> = r["found"]["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap())
        .collect();
    for at in ["@1024", "@1200", "@1440"] {
        for part in [
            "/session-view-tab-trace",
            "/session-view-tab-brain>task-labels-next1",
            "/session-view-tab-brain>task-labels-next5",
        ] {
            let key = format!("session_live_long{at}{part}");
            assert!(states.contains(&key.as_str()), "{key} not in {states:?}");
        }
    }
    assert_eq!(
        r["found"]["wrong"],
        serde_json::json!({}),
        "{:#}",
        r["found"]["wrong"]
    );
    assert_eq!(r["found"]["pictures_not_taken"], serde_json::json!([]));
    // The Log with 200 sessions in one week: paged, the count says 200.
    assert_eq!(r["log_200_sessions"], 200, "{}", r["log_200_count"]);
    let kept = &r["page_after_a_setting_was_saved"];
    assert!(kept["before"].as_str().unwrap().starts_with("8–"), "{kept}");
    assert_eq!(kept["after"], kept["before"], "{kept}");
    // What the run opened it really opened, and closed again.
    assert_eq!(r["found"]["not_opened"], serde_json::json!([]));
    assert_eq!(r["found"]["not_closed"], serde_json::json!([]));
    let opened = serde_json::to_string(&r["found"]["opened"]).unwrap();
    for more in [
        "More tone settings",
        "More melody settings",
        "More pulse settings",
        "More beat settings",
        "More following settings",
        "preset-save-open",
    ] {
        for at in ["@1024", "@1440"] {
            assert!(
                r["found"]["opened"].as_array().unwrap().iter().any(|k| k
                    .as_str()
                    .unwrap()
                    .contains(more)
                    && k.as_str().unwrap().contains(at)
                    && k.as_str().unwrap().contains("sound")),
                "{more} {at} not in {opened}"
            );
        }
    }
    // A message too long for the head is read whole in its dialog, at both sizes.
    let m = &r["messages"];
    assert!(m["longest_letters"].as_u64().unwrap() > 150, "{m}");
    assert!(m["refusal"].as_str().unwrap().len() > 10, "{m}");
    for at in ["alert log 1024", "alert log 1440", "status log 1024"] {
        assert!(
            m["read_whole"].as_array().unwrap().iter().any(|k| k == at),
            "{at}: {m}"
        );
    }
    // The rules can fail: the page drawn at twice its size is found wanting in each way.
    let small = &r["too_small"];
    assert_eq!(small["scale"], 2.0, "{small}");
    assert_eq!(small["settings_dialog"]["scale"], 2.0, "{small}");
    assert_eq!(
        small["fits_again_at_the_usual_size"],
        serde_json::json!([]),
        "{small}"
    );
    for part in ["log", "settings_dialog"] {
        assert_eq!(small[part]["text_outside"], true, "{small}");
        assert_eq!(small[part]["control_outside"], true, "{small}");
    }
    // The buttons of a paged list are reached and pressed with the keyboard.
    assert_eq!(r["pager_by_keyboard"]["next_reached_by_tab"], true, "{r:#}");
    assert_eq!(r["pager_by_keyboard"]["space_showed_the_next_page"], true);
    assert_eq!(
        r["pager_by_keyboard"]["previous_reached_and_went_back"],
        true
    );
}

#[test]
fn a_drag_turns_the_head_the_way_the_pointer_goes() {
    let r = &front().result("turn")["info"];
    if no_webgl_expected() {
        assert_eq!(r["webgl"], false);
        return;
    }
    for view in ["fit", "summary", "network", "session"] {
        let v = &r[view];
        // The point under the pointer goes where the pointer goes, on each axis.
        assert!(
            v["drag_right_moved_x"].as_f64().unwrap() > 5.0,
            "{view}: {v:#}"
        );
        assert!(
            v["drag_left_moved_x"].as_f64().unwrap() < -5.0,
            "{view}: {v:#}"
        );
        assert!(
            v["drag_up_moved_y"].as_f64().unwrap() < -5.0,
            "{view}: {v:#}"
        );
        assert!(
            v["drag_down_moved_y"].as_f64().unwrap() > 5.0,
            "{view}: {v:#}"
        );
        // Only the main button turns; a second finger makes no jump.
        assert!(
            v["right_button_drag_moved_x"].as_f64().unwrap().abs() < 0.5,
            "{view}: {v:#}"
        );
        let one = v["one_finger_moved_x"].as_f64().unwrap();
        assert!(one > 5.0, "{view}: {v:#}");
        assert!(
            (v["two_fingers_moved_x"].as_f64().unwrap() - one).abs() < 0.5,
            "{view}: {v:#}"
        );
        // The keys turn the way the same drag does.
        assert!(
            v["arrow_right_moved_x"].as_f64().unwrap() > 1.0,
            "{view}: {v:#}"
        );
        assert!(
            v["arrow_left_moved_x"].as_f64().unwrap() < -1.0,
            "{view}: {v:#}"
        );
        assert!(
            v["arrow_up_moved_y"].as_f64().unwrap() < -1.0,
            "{view}: {v:#}"
        );
        assert!(
            v["arrow_down_moved_y"].as_f64().unwrap() > 1.0,
            "{view}: {v:#}"
        );
        // However far the drag goes, the view never tips over the top or under the bottom.
        assert_eq!(v["elevation_stays_within_limits"], true, "{view}: {v:#}");
        assert!(v["highest_elevation"].as_f64().unwrap() <= 1.3501);
        assert!(v["lowest_elevation"].as_f64().unwrap() >= -1.3501);
    }
}
