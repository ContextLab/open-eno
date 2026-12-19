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

/// A picture the front run saved, decoded: width, height and RGBA bytes.
fn picture(name: &str) -> (u32, u32, Vec<u8>) {
    let path = front().dir.join(format!("{name}.png"));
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
    assert_eq!(h as f64, (800.0 * ratio).round());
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
        serde_json::json!(["start", "fit", "session", "summary", "network", "log"]),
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
