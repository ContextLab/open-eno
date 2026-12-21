//! The sound engine, rendered and measured in the system web view of the app's test build.
//!
//! The self-test page `selftest-sound.html` is run twice, once with the window in front and once
//! hidden, and every test here reads what one of those runs measured. The app opens a window, so
//! these tests need a desktop session; run them one at a time (`--test-threads=1`).

mod common;

use std::sync::OnceLock;

use common::{fresh_target_dir, run_app_in, Run};

const PAGE: (&str, &str) = ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-sound.html");
// For the whole run, as a last resort: each check has its own limit. The checks take about
// 90 s on a fast machine; a CI runner three to four times slower ran into 300 s.
const LIMIT: (&str, &str) = ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "900");

/// The checks of the run with the window hidden: the three the tests below read from it.
/// With every check of the page that run took 205 s of its 300 on a quiet Mac (the front
/// run 90 s) and did not end in time on a busy one; see docs/app/sound.md.
const HIDDEN_CHECKS: (&str, &str) = (
    "OPEN_ENO_APP_SELFTEST_CHECKS",
    "when-hidden+determinism_repeated+live_sound+muted_session",
);

/// Requires that the engine's audio clock kept time over 8 s: more than 7.5 s of sound; or,
/// on a machine whose audio clock itself lost more than that in the same 8 s (measured by a
/// context the engine has no part in, running beside it: CI runners lose a tenth of every
/// second, or hold a hidden page's clock for most of a second), no less than that context
/// made; and never so little that the comparison says nothing.
fn assert_kept_time(info: &serde_json::Value, key: &str) {
    let made = info[key].as_f64().unwrap();
    let bare = info["bare_audio_seconds_in_8s"].as_f64().unwrap();
    assert_eq!(info["bare_context_state"], "running", "{info:#}");
    assert!(made > 7.5 || made >= bare - 0.1, "{info:#}");
    assert!(made > 4.0, "{info:#}");
}

/// The run with the window in front, started once and shared.
fn front() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| run_app_in(fresh_target_dir("sound-front"), &[PAGE, LIMIT]))
}

/// The run with the window hidden a second after the start.
fn hidden() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| {
        let window = ("OPEN_ENO_APP_SELFTEST_WINDOW", "hidden");
        run_app_in(
            fresh_target_dir("sound-hidden"),
            &[PAGE, LIMIT, window, HIDDEN_CHECKS],
        )
    })
}

#[test]
fn the_measuring_functions_give_known_answers() {
    let m = &front().result("measure_known_signals")["info"];
    assert!((m["sine_hz"].as_f64().unwrap() - 220.0).abs() < 0.02);
    assert!((m["sine_rms"].as_f64().unwrap() - 0.17678).abs() < 1e-4);
    assert!((m["two_tone_centroid_hz"].as_f64().unwrap() - 400.0).abs() < 5.0);
    assert!(m["tremolo_10hz_db"].as_f64().unwrap() > 15.0);
    assert!(m["tremolo_at_7hz_db"].as_f64().unwrap() < 6.0);
    assert!((m["pulses_lag_s"].as_f64().unwrap() - 0.714).abs() < 0.004);
    assert!(m["planted_step_click_ratio"].as_f64().unwrap() > 50.0);
    assert!(m["faded_step_click_ratio"].as_f64().unwrap() <= 2.0);
}

#[test]
fn a_worklet_can_import_a_module() {
    let w = front().result("worklet_import");
    assert_eq!(w["pass"], true, "{w}");
    assert_eq!(w["info"]["value_from_imported_module"], 42);
}

#[test]
fn the_rules_give_the_known_notes_and_targets() {
    let r = &front().result("sound_rules")["info"];
    assert_eq!(r["focus_pedal_midi"], 50);
    assert_eq!(r["meditation_pedal_midi"], 45);
    assert_eq!(
        r["focus_first_chord"],
        serde_json::json!([62, 66, 69, 73, 76])
    );
    assert_eq!(
        r["meditation_first_chord"],
        serde_json::json!([57, 60, 64, 67, 71])
    );
    let near = |name: &str, want: f64| {
        let got = r[name].as_f64().unwrap();
        assert!((got - want).abs() < 1e-9, "{name}: {got}");
    };
    near("focus_beat_at_c08", 16.84);
    near("focus_beat_at_c02", 15.16);
    near("focus_bright_at_c08", 0.789);
    near("meditation_bright_at_c08", 0.188);
    near("focus_beat_follow_0_at_c08", 16.0);
    near("focus_beat_target_off_at_c08", 16.0);
    near("focus_density_at_c08", 0.6012);
    assert_eq!(r["same_seed_same_numbers"], true);
    assert_eq!(r["damaged_settings_normalised"], true);
    assert_eq!(r["normalise_keeps_valid_settings"], true);
}

#[test]
fn the_pad_and_the_pedal_tone_have_the_asked_frequencies() {
    let r = &front().result("layers_pad_pedal")["info"];
    let f = |path: &str| {
        r.pointer(path)
            .unwrap_or_else(|| panic!("{path}"))
            .as_f64()
            .unwrap()
    };
    // Focus defaults: pedal D3; right ear higher by the beat.
    assert!((f("/focus_follow0/left_hz") - 146.83).abs() < 0.05);
    assert!((f("/focus_follow0/right_hz") - 162.83).abs() < 0.05);
    assert!((f("/focus_c08/right_hz") - f("/focus_c08/left_hz") - 16.84).abs() < 0.1);
    assert!((f("/focus_c02/right_hz") - f("/focus_c02/left_hz") - 15.16).abs() < 0.1);
    for hz in ["2.5", "40"] {
        let d = f(&format!("/beat_{hz}/right_hz")) - f(&format!("/beat_{hz}/left_hz"));
        assert!((d - hz.parse::<f64>().unwrap()).abs() < 0.1, "{hz}: {d}");
    }
    // Meditation defaults: pedal A2, 8 Hz.
    assert!((f("/meditation_follow0/left_hz") - 110.0).abs() < 0.05);
    assert!((f("/meditation_follow0/right_hz") - 118.0).abs() < 0.05);
    // Isochronic: one frequency in both ears, the level beating at 10 Hz.
    assert!((f("/isochronic10/right_hz") - f("/isochronic10/left_hz")).abs() < 0.05);
    assert!(f("/isochronic10/envelope_db_at_10hz") > 15.0);
    assert!(f("/binaural10/envelope_db_at_10hz") < 6.0);
    // Beat off: one frequency, no beating.
    assert!((f("/beat_off/right_hz") - f("/beat_off/left_hz")).abs() < 0.05);
    // With the beat off the pad itself must not beat anywhere in the range a beat can be set
    // to, in either ear; nor may the right ear in binaural mode.
    for hz in ["2.5", "5", "10", "20", "40"] {
        for ear in ["left", "right"] {
            let level = f(&format!("/beat_off/envelope_db/{hz}/{ear}"));
            assert!(level < 6.0, "beat off, {hz} Hz, {ear}: {level}");
        }
    }
    assert!(f("/binaural10/envelope_db/10/right") < 6.0);
    // The first chord's five notes stand out of what lies between them.
    for (i, hz) in [293.66, 369.99, 440.00, 554.37, 659.26].iter().enumerate() {
        assert!(f(&format!("/focus_follow0/chord_db/{i}")) > 10.0, "{hz}");
    }
    // The control value moves the brightness, and only when following is on.
    assert!(f("/focus_c08/centroid_hz") > 1.15 * f("/focus_c02/centroid_hz"));
    assert!((f("/focus_follow0/centroid_hz") - f("/focus_follow0_c02/centroid_hz")).abs() < 2.0);
    assert!(f("/meditation_c08/centroid_hz") < f("/meditation_c02/centroid_hz"));
    // The same notes at another sample rate.
    assert!((f("/focus_follow0_44100/left_hz") - 146.83).abs() < 0.05);
    assert!((f("/focus_follow0_44100/right_hz") - 162.83).abs() < 0.05);
}

#[test]
fn melody_pulse_and_bed_do_what_their_settings_say() {
    let r = &front().result("layers_melody_pulse_bed")["info"];
    let f = |path: &str| {
        r.pointer(path)
            .unwrap_or_else(|| panic!("{path}"))
            .as_f64()
            .unwrap()
    };
    // 120 s, Focus defaults, follow 0: about 0.55 notes a second (66 expected, ±3 SD).
    assert!((42.0..=90.0).contains(&f("/melody/notes_follow0")));
    assert_eq!(f("/melody/notes_melody_off"), 0.0);
    assert!(f("/melody/notes_c08") > 1.3 * f("/melody/notes_c02"));
    assert_eq!(r["melody"]["every_note_in_the_scale"], true);
    assert!(f("/melody/largest_step_semitones") <= 7.0);
    assert!(f("/melody/most_sounding_at_density_1") <= 24.0);
    // Pulse at 84 beats a minute: a thump every 0.714 s; none when off.
    assert!((f("/pulse/lag_s_at_84") - 0.714).abs() < 0.01);
    assert!((f("/pulse/lag_s_at_60") - 1.0).abs() < 0.01);
    assert!(f("/pulse/low_band_db_on") - f("/pulse/low_band_db_off") > 6.0);
    // Beds: each adds what it should above 4 kHz; level follows the setting.
    assert!(f("/bed/share_above_4k/none") < 0.002);
    assert!(f("/bed/share_above_4k/white") > f("/bed/share_above_4k/pink"));
    assert!(f("/bed/share_above_4k/pink") > f("/bed/share_above_4k/brown"));
    assert!((f("/bed/alone_db/pink_level_1") - f("/bed/alone_db/pink_level_0")) - 34.0 < 1.0);
    assert!((f("/bed/alone_db/pink_level_1") - f("/bed/alone_db/pink_level_0")) - 34.0 > -1.0);
    assert!(f("/bed/ocean_swell_period_s") >= 7.0 && f("/bed/ocean_swell_period_s") <= 12.0);
}

const CEILING: f64 = 0.7079;

#[test]
fn no_sample_passes_the_ceiling() {
    let r = &front().result("levels")["info"];
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 11); // 6 presets, 2 defaults, worst case, 2 damaged
    for c in cases {
        let name = c["name"].as_str().unwrap();
        assert!(c["peak"].as_f64().unwrap() <= CEILING + 1e-4, "{name}: {c}");
        assert_eq!(c["not_finite"], 0, "{name}");
        if name != "worst_case" {
            assert_eq!(c["clamped"], 0, "{name}");
            assert!(c["reduction_db"].as_f64().unwrap() <= 3.0, "{name}: {c}");
            let rms = c["rms_dbfs_5_to_9s"].as_f64().unwrap();
            assert!((-30.0..=-12.0).contains(&rms), "{name}: {rms}");
        }
    }
    // A square wave of amplitude 4 straight into the limiter comes out at the ceiling.
    assert!(r["limiter_alone"]["peak"].as_f64().unwrap() <= CEILING + 1e-6);
    assert!(r["limiter_alone"]["peak"].as_f64().unwrap() > CEILING - 0.01);
    assert_eq!(r["limiter_alone"]["nan_in_gives_zero_out"], true);
    // The volume only lowers: at 0.4 the peak is under 0.4^1.5 of the ceiling.
    assert!(r["volume_04"]["peak"].as_f64().unwrap() <= CEILING * 0.253 + 1e-4);
    assert!(r["volume_0"]["peak"].as_f64().unwrap() < 1e-6);
    // It starts from silence.
    assert!(
        r["fade_in"]["rms_first_200ms"].as_f64().unwrap()
            < 0.1 * r["fade_in"]["rms_4_to_5s"].as_f64().unwrap()
    );
}

#[test]
fn the_same_seed_gives_the_same_sound() {
    let r = &front().result("determinism")["info"];
    assert_eq!(r["layers_largest_difference"], 0.0);
    assert!(r["engine_largest_difference"].as_f64().unwrap() <= 1e-6);
    assert!(r["other_seed_largest_difference"].as_f64().unwrap() > 0.01);
    // Added: the whole engine with another seed, as the plan describes the check.
    assert!(r["engine_other_seed_largest_difference"].as_f64().unwrap() > 0.01);
}

/// Thirty renders of the layers and thirty of the whole engine with one seed, six at a time:
/// all the same, sample for sample, and every processor made before the first frame. (A render
/// started before its processor was made began one block late, once in 180 on a busy Mac.)
#[test]
fn the_same_render_many_times_over_is_the_same_every_time() {
    // The hidden run's renders were made in a hidden page from the first to the last.
    let page = &hidden().result("determinism_repeated")["info"]["page"];
    assert_eq!(page["before"]["visibility"], "hidden", "{page}");
    assert_eq!(page["after"]["visibility"], "hidden", "{page}");
    for run in [front(), hidden()] {
        let r = &run.result("determinism_repeated")["info"];
        for kind in ["layers", "engine"] {
            let k = &r[kind];
            assert_eq!(k["runs"], 30, "{kind}: {k}");
            assert_eq!(k["differ_from_the_first"], 0, "{kind}: {k}");
            assert_eq!(k["largest_difference"], 0.0, "{kind}: {k}");
            assert_eq!(
                k["processor_started_at_frame"],
                serde_json::json!([0]),
                "{kind}: {k}"
            );
        }
        assert_eq!(
            r["layers"]["leading_zero_samples"],
            serde_json::json!([0]),
            "{r}"
        );
    }
}

#[test]
fn a_change_of_any_setting_makes_no_click() {
    let r = &front().result("changes")["info"];
    let cases = r["cases"].as_object().unwrap();
    for name in [
        "palette_warm_to_glass",
        "key_2_to_7",
        "scale_lydian_to_dorian",
        "pad_register_0_to_1",
        "tone_0_to_1",
        "width_0_to_1",
        "reverb_0_to_1",
        "chord_seconds_24_to_8",
        "melody_on_to_off",
        "melody_off_to_on",
        "pulse_off_to_soft",
        "pulse_soft_to_off",
        "beat_binaural_to_isochronic",
        "beat_binaural_to_off",
        "beat_hz_16_to_40",
        "beat_level_0_to_1",
        "bed_none_to_pink",
        "bed_pink_to_ocean",
        "bed_pink_to_none",
        "bed_level_0_to_1",
        "follow_0_to_1_at_c1",
        "control_0_to_1",
        "control_1_to_0",
        "kind_focus_to_meditation",
        "preset_deep_work_to_singing_bowls",
        "volume_1_to_0",
        "volume_0_to_1",
        "mute",
        "unmute",
        "fade_to_0_in_2s",
    ] {
        let ratio = cases[name]["click_ratio"].as_f64().unwrap();
        assert!(ratio <= 2.0, "{name}: {ratio}");
    }
    assert_eq!(cases.len(), 30);
    // The measure does see a change made at once: the same render cut to zero at 5.0 s.
    assert!(r["hard_cut_click_ratio"].as_f64().unwrap() > 10.0);
    // After a mute the output is silent; after the unmute it is back.
    assert!(r["mute_rms_300ms_after"].as_f64().unwrap() < 1e-4);
    assert!(r["unmute_rms_ratio"].as_f64().unwrap() > 0.8);
    // A slider dragged fast: tone sent 60 times a second from 0 to 1 over 3 s.
    assert!(r["drag"]["largest_click_ratio"].as_f64().unwrap() <= 2.0);
    assert!((r["drag"]["bright_at_end"].as_f64().unwrap() - 1.0).abs() < 0.02);
    // The control value with no reading: sent null at 5 s after 1.0, it settles at 0.5 and stays.
    assert!((r["no_reading"]["control_at_30s"].as_f64().unwrap() - 0.5).abs() < 0.01);
    assert!(r["no_reading"]["control_at_6s"].as_f64().unwrap() > 0.8);
    assert!(r["no_reading"]["largest_click_ratio"].as_f64().unwrap() <= 2.0);
}

fn no_audio_device_expected() -> bool {
    std::env::var("OPEN_ENO_TEST_EXPECT_NO_AUDIO_DEVICE").is_ok_and(|v| v == "1")
}

#[test]
fn the_control_value_comes_from_the_per_second_numbers() {
    let r = &front().result("control_from_metrics")["info"];
    let near = |name: &str, want: f64| {
        assert!((r[name].as_f64().unwrap() - want).abs() < 1e-9, "{name}");
    };
    near("focus_z_0", 0.5);
    near("focus_z_1_5", 0.75);
    near("focus_z_minus_9", 0.0);
    near("focus_z_25", 1.0);
    near("meditation_uses_calm_z_3", 1.0);
    for name in [
        "in_baseline",
        "z_null",
        "state_no_reading",
        "z_nan",
        "empty_object",
        "record_only",
    ] {
        assert!(r[name].is_null(), "{name}");
    }
}

#[test]
fn sound_carries_on_with_the_window_hidden() {
    for run in [front(), hidden()] {
        let live = &run.result("live_sound")["info"];
        if no_audio_device_expected() {
            assert_eq!(live["no_audio_device"], true, "{live}");
            continue;
        }
        assert_eq!(live["status_after_start"], "running");
        // 8 s by the clock: the audio clock kept up and the level never dropped out.
        assert_kept_time(live, "audio_seconds_in_8s");
        assert!(live["quietest_quarter_second_rms"].as_f64().unwrap() > 1e-4);
        // Events sent by the backend moved the control value while it played.
        assert_eq!(live["ticks_received"], 40);
        assert!(live["control_after_high_ticks"].as_f64().unwrap() > 0.8);
        assert!(live["peak"].as_f64().unwrap() <= 0.7080);
        // Pause and resume, then a context suspended behind its back.
        assert_eq!(live["status_after_pause"], "paused");
        assert_eq!(live["status_after_resume"], "running");
        assert_eq!(live["status_after_outside_suspend"], "blocked");
        assert_eq!(live["status_after_second_resume"], "running");
        assert_eq!(live["status_after_stop"], "off");
        assert_eq!(live["record_only_refused"], true);
    }
    assert_eq!(
        hidden().result("live_sound")["info"]["page"]["before"]["visibility"],
        "hidden"
    );
}

#[test]
fn twenty_minutes_of_sound_stay_bounded() {
    let r = &front().result("long_render")["info"];
    assert_eq!(r["seconds"], 1200);
    assert!(r["most_chords_sounding"].as_u64().unwrap() <= 2);
    assert!(r["most_notes_sounding"].as_u64().unwrap() <= 24);
    assert!(
        (r["rms_db_last_minute"].as_f64().unwrap() - r["rms_db_first_minute"].as_f64().unwrap())
            .abs()
            < 3.0
    );
    assert!(r["peak"].as_f64().unwrap() <= 0.7080);
    assert_eq!(r["not_finite"], 0);
}

/// Every `.js` file under `dir`.
fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else if path.extension().is_some_and(|e| e == "js") {
            files.push(path);
        }
    }
    files
}

#[test]
fn nothing_in_the_sound_code_waits_for_an_animation_frame() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/js/sound");
    let mut files = 0;
    for path in walk(&dir) {
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("requestAnimationFrame"),
            "{}",
            path.display()
        );
        assert!(
            !text.contains("http://") && !text.contains("https://"),
            "{}",
            path.display()
        );
        files += 1;
    }
    assert!(files >= 12);
}

#[test]
fn the_panel_and_presets_work_by_keyboard_and_survive_bad_files() {
    let p = &front().result("sound_panel")["info"];
    assert_eq!(p["controls_without_a_label"], 0);
    assert_eq!(p["controls_not_reachable_by_tab"], 0);
    assert_eq!(
        p["choices_of_design_section_7_missing"],
        serde_json::json!([])
    );
    assert_eq!(p["arrow_key_on_tone_changed_engine_bright"], true);
    assert_eq!(p["choosing_glass_study_set_palette"], "glass");
    assert_eq!(p["preset_did_not_change_volume"], true);
    assert_eq!(p["saved_then_parsed_equals_saved"], true);
    assert_eq!(p["shipped_name_refused"], true);
    assert_eq!(p["empty_name_refused"], true);
    assert_eq!(p["parse_of_garbage"], serde_json::json!([]));
    assert_eq!(p["parse_of_damaged_preset_is_playable"], true);
    assert_eq!(p["words_all_from_wording_file"], true);
    // Added to the plan's list: the layout as the page reports it, and the kind and mute controls.
    assert_eq!(p["controls_with_no_size"], 0);
    assert_eq!(p["controls_outside_the_panel"], 0);
    assert_eq!(p["controls_overlapping"], 0);
    assert_eq!(p["kind_after_changing_it"], "meditation");
    assert_eq!(p["mute_box_reported"], true);
    // The keys were real: pressed by the backend in the app's window, not made by a script.
    assert_eq!(p["real_arrow_key_moved_the_slider"], true);
    assert_eq!(p["synthetic_arrow_key_moved_the_slider"], false);
    assert_eq!(p["tab_order_is_the_order_on_the_page"], true);
    assert_eq!(p["shift_tab_went_back_one"], true);
    assert_eq!(p["controls_not_focusable"], 0);
    // The groups are tabs: each is reached with the Right arrow key from the one before.
    assert_eq!(p["every_tab_reached_by_the_arrow_key"], true, "{p:#}");
    assert_eq!(
        p["tabs_reached_by_the_arrow_key"].as_array().unwrap().len(),
        5
    );
}

/// The page for a person to listen with: half a minute of each shipped preset at the default
/// volume, written as WAV files next to the results.
#[test]
fn the_listening_page_writes_a_wav_of_each_shipped_preset() {
    let page = ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-listen.html");
    let run = run_app_in(fresh_target_dir("sound-listen"), &[page, LIMIT]);
    run.assert_passed(&["listen_renders"]);
    run.assert_quiet_console();
    let info = &run.result("listen_renders")["info"];
    let names = [
        "deep_work",
        "glass_study",
        "light_pulse",
        "organ_morning",
        "singing_bowls",
        "night_rain",
    ];
    assert_eq!(info["files"].as_array().unwrap().len(), names.len());
    for name in names {
        let bytes = std::fs::read(run.dir.join(format!("{name}.wav"))).unwrap();
        // 30 s, two channels of 16 bits at 48 kHz, after a 44-byte header.
        assert_eq!(bytes.len(), 44 + 30 * 48_000 * 4, "{name}");
        assert_eq!(&bytes[0..4], b"RIFF", "{name}");
        assert_eq!(&bytes[8..12], b"WAVE", "{name}");
        let most = bytes[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair).unsigned_abs())
            .max()
            .unwrap();
        // Not silent, and under the ceiling times the default volume's gain (0.4^1.5 x 0.7079).
        assert!(most > 300, "{name}: largest sample {most}");
        assert!(
            f64::from(most) / 32767.0 <= 0.1791,
            "{name}: largest sample {most}"
        );
    }
    // A name that is not a plain word is refused, as for pictures.
    assert_eq!(info["bad_name_refused"], true);
    assert_eq!(info["not_a_wav_refused"], true);
    // A file past the size limit is refused and nothing is written.
    assert!(info["too_large_bytes"].as_u64().unwrap() > 12 * 1024 * 1024);
    assert_eq!(info["too_large_refused"], true);
    assert!(!run.dir.join("too_large.wav").exists());
}

/// Nothing after the limiter can raise the level, whatever a script or a damaged file sends.
#[test]
fn no_gain_after_the_limiter_passes_one_and_a_bad_volume_is_repaired() {
    let g = &front().result("engine_guards")["info"];
    assert!(
        g["largest_peak_of_any_script"].as_f64().unwrap() <= 0.7080,
        "{g:#}"
    );
    // The guard is needed: three times the level with no script is past the ceiling, so a
    // fade gain of 3 that was not held would fail the line above.
    assert!(g["peak_with_no_script"].as_f64().unwrap() > 0.236, "{g:#}");
    assert_eq!(g["every_script_finite"], true);
    // A volume that is not a number plays at the documented default, not silent and not broken.
    assert_eq!(g["default_volume"], 0.4);
    for name in ["null", "undefined", "nan", "string", "object"] {
        assert_eq!(g["volume_gain"][name], g["volume_gain_default"], "{name}");
        let r = &g["volume_render"][name];
        assert_eq!(r["finite"], true, "{name}");
        assert_eq!(r["difference_from_default"], 0.0, "{name}: {r}");
        assert!(r["peak"].as_f64().unwrap() > 0.01, "{name}: {r}");
    }
    // A number out of range is held to the range.
    assert_eq!(g["volume_gain"]["negative"], 0.0);
    assert_eq!(g["volume_render"]["negative"]["peak"], 0.0);
    assert_eq!(g["volume_gain"]["above_one"], 1.0);
    assert_eq!(
        g["volume_render"]["above_one"]["difference_from_volume_1"],
        0.0
    );
}

#[test]
fn the_audio_callback_builds_no_wavetable() {
    let g = &front().result("engine_guards")["info"];
    // Five palettes, eight partial limits, sixteen brightnesses, all made before the first block.
    assert_eq!(g["tables_ready"], 5 * 8 * 16);
    assert_eq!(g["tables_built_in_process"], 0);
    assert!(g["pad_render_peak"].as_f64().unwrap() > 0.01);
}

/// The body of `name` in `text`, without its comments: a method of a class (two spaces in,
/// perhaps `static`) or a function of the module.
fn body_of(text: &str, name: &str) -> String {
    let found = [
        (format!("\n  {name}("), "\n  }\n"),
        (format!("\n  static {name}("), "\n  }\n"),
        (format!("\nfunction {name}("), "\n}\n"),
        (format!("\nexport function {name}("), "\n}\n"),
    ]
    .into_iter()
    .find_map(|(head, foot)| text.find(&head).map(|start| (start, foot)));
    let (start, foot) = found.unwrap_or_else(|| panic!("no method or function {name}"));
    let end = text[start..].find(foot).unwrap() + start;
    text[start..end]
        .lines()
        .skip(2) // the empty line before it and its own first line
        .map(|line| line.split(" // ").next().unwrap())
        .filter(|line| {
            let t = line.trim_start();
            !(t.starts_with("//") || t.starts_with("/*") || t.starts_with('*'))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A scan of source text, not a measurement (the measurement is the test above this one in
/// spirit: `two_minutes_of_sound_make_no_counted_allocation_after_start_up`). It reads the
/// bodies of `process` in both processors and of every method and function they reach in the
/// sound code, and finds none of the ways of writing that make an array, an object, a closure
/// or a string. Not scanned: constructors, message handlers, `resize` (only for a block that
/// is not 128 samples), and the test aid `keep`.
#[test]
fn the_bodies_the_audio_callback_reaches_have_no_allocating_syntax() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/js/sound");
    let reached: [(&str, &[&str]); 9] = [
        (
            "worklet/layers.js",
            &["process", "runScript", "apply", "startChord", "sounds"],
        ),
        ("worklet/pad.js", &["start", "render", "tablesFor"]),
        ("worklet/pedal.js", &["render"]),
        (
            "worklet/melody.js",
            &[
                "schedule", "nearest", "choose", "start", "render", "partials",
            ],
        ),
        ("worklet/pulse.js", &["schedule", "render"]),
        ("worklet/bed.js", &["render", "swellAt"]),
        ("worklet/limiter.js", &["process"]),
        ("settings.js", &["targetsInto"]),
        (
            "theory.js",
            &["chordNotesInto", "melodyPitchesInto", "above", "pedalMidi"],
        ),
    ];
    let forbidden = [
        // methods that make or may grow an array
        ".filter(",
        ".map(",
        ".push(",
        ".pop(",
        ".shift(",
        ".unshift(",
        ".splice(",
        ".slice(",
        ".concat(",
        ".subarray(",
        ".flat",
        ".forEach(",
        ".reduce(",
        ".some(",
        ".every(",
        ".find(",
        ".includes(",
        ".keys(",
        ".entries(",
        ".values(",
        ".split(",
        ".join(",
        // constructors, literals, spread, closures, strings built
        "new ",
        "Array",
        "Set(",
        "Map(",
        "Object.",
        "JSON",
        "= []",
        "= {",
        "({",
        "([",
        ": [",
        ": {",
        "...",
        "=>",
        "function",
        "`",
        " of ",
        // the versions of these that make a new object
        "targets(",
        "normalise(",
        "chordNotes(",
        "melodyPitches(",
    ];
    let mut bodies = 0;
    for (file, names) in reached {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        for name in names {
            let body = body_of(&text, name);
            assert!(!body.trim().is_empty(), "{file} {name} is empty");
            for made in forbidden {
                let found = body
                    .lines()
                    // `case "rain": {` opens a block, not an object.
                    .filter(|line| {
                        let t = line.trim_start();
                        line.contains(made)
                            && !(t.starts_with("case ") || t.starts_with("default:"))
                    })
                    .collect::<Vec<_>>();
                assert!(found.is_empty(), "{file} {name} has {made:?}: {found:?}");
            }
            bodies += 1;
        }
    }
    assert_eq!(bodies, 25);
}

#[test]
fn a_failed_start_leaves_no_context_and_a_stop_after_a_pause_ends_in_silence() {
    let g = &front().result("live_guards")["info"];
    assert_eq!(g["failed_start_rejected"], true, "{g:#}");
    assert_eq!(g["context_state_after_failed_start"], "closed");
    assert_eq!(g["status_after_failed_start"], "off");
    if no_audio_device_expected() {
        assert_eq!(g["no_audio_device"], true, "{g}");
        return;
    }
    assert_eq!(g["start_with_a_string_volume"], "running");
    // The sound was there before the pause, and partly faded when stop was called.
    assert!(
        g["rms_half_second_before_pause"].as_f64().unwrap() > 1e-3,
        "{g:#}"
    );
    assert!(g["rms_at_stop"].as_f64().unwrap() > 1e-4, "{g:#}");
    // It reached silence before the context was closed, without a step.
    assert!(g["peak_last_20ms"].as_f64().unwrap() < 1e-4, "{g:#}");
    assert!(
        g["click_ratio_at_the_end"].as_f64().unwrap() <= 2.0,
        "{g:#}"
    );
    assert_eq!(g["status_after_stop"], "off");
    assert_eq!(g["context_state_after_stop"], "closed");
}

/// The web view's own picture of the page with the sound panel: the right size, and not blank.
#[test]
fn the_picture_of_the_sound_panel_is_not_blank() {
    let p = &front().result("sound_panel")["info"];
    let shot = &p["snapshot"];
    assert!(shot.is_object(), "{}", p["snapshot_error"]);
    let scale = p["window"][2].as_f64().unwrap();
    // The picture is the whole web view: as wide as the page, and as high as the page plus
    // the strip under the window's title bar (32 points on the Mac this was written on).
    let width = shot["width"].as_f64().unwrap();
    let height = shot["height"].as_f64().unwrap();
    let page = |index: usize| p["window"][index].as_f64().unwrap() * scale;
    assert!(
        (width - page(0)).abs() <= 2.0,
        "width {width} against {}",
        page(0)
    );
    assert!(
        height >= page(1) - 2.0 && height <= page(1) + 60.0 * scale,
        "height {height} against {}",
        page(1)
    );
    // A blank picture has one colour; the page has its ground, text, edges and controls.
    assert!(shot["colours"].as_u64().unwrap() > 50, "{shot}");
    let png = std::fs::read(front().dir.join("sound_panel.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(png.len() as u64, shot["bytes"].as_u64().unwrap());
}

/// The redesigned panel: what does nothing is disabled, field edges can be seen, deleting asks
/// first, and nothing overlaps at a small and a large window.
#[test]
fn the_panel_dims_what_is_off_asks_before_deleting_and_fits_two_window_sizes() {
    let p = &front().result("sound_panel")["info"];
    // Twelve dependents: seven controls and the five follow boxes.
    assert_eq!(p["dependents_checked"], 12, "{p:#}");
    assert_eq!(p["dependents_live_with_parent_off"], 0);
    assert_eq!(p["dependents_disabled_with_parent_on"], 0);
    // The edge of a field against the ground it stands on and against its own filling.
    let edge = &p["field_edge_contrast"];
    assert!(edge["on_navy"].as_f64().unwrap() >= 3.0, "{edge}");
    assert!(edge["on_navy_2"].as_f64().unwrap() >= 3.0, "{edge}");
    assert!(p["fields_with_an_edge"].as_u64().unwrap() >= 10);
    assert_eq!(p["fields_not_using_the_edge"], 0);
    assert_eq!(p["delete_asked_first"], true);
    assert_eq!(p["delete_cancel_kept"], true);
    assert_eq!(p["delete_confirmed_deleted"], true);
    // Less is in view at first than there is in all.
    assert!(p["controls_behind_a_button"].as_u64().unwrap() >= 8);
    assert_eq!(p["more_button_after_click"][0], "true");
    let sizes = p["sizes"].as_object().unwrap();
    assert_eq!(sizes.len(), 4);
    for (name, at) in sizes {
        let width: f64 = name.split('x').next().unwrap().parse().unwrap();
        assert_eq!(at["window"][0].as_f64().unwrap(), width, "{name}: {at}");
        assert_eq!(at["overlapping"], 0, "{name}: {at}");
        assert_eq!(at["outside_the_panel"], 0, "{name}: {at}");
        assert_eq!(at["with_no_size"], 0, "{name}: {at}");
        assert_eq!(at["wider_than_the_window"], false, "{name}: {at}");
    }
    // The meter shows the number being followed, and says so when there is none.
    assert_eq!(p["meter_at_0_8"], serde_json::json!([true, "0.80", "80%"]));
    assert!(p["meter_with_no_reading"][0].is_null());
    assert!(p["snapshot_errors"].is_null(), "{}", p["snapshot_errors"]);
}

/// Two minutes of everything the engine does, counted from inside the audio worklet's scope:
/// after start-up, no counted call that makes or may grow an array, typed array, set or map.
#[test]
fn two_minutes_of_sound_make_no_counted_allocation_after_start_up() {
    let a = &front().result("allocations")["info"];
    assert_eq!(a["counted_after_start_up"], 0, "{a:#}");
    // The counter does count: the two calls its reader makes on purpose are in it.
    assert!(
        a["counted_before_the_first_block"].as_u64().unwrap() >= 2,
        "{a:#}"
    );
    // And the render was a busy one.
    assert!(a["notes_started"].as_u64().unwrap() > 100, "{a:#}");
    assert_eq!(a["changes_of_settings"], 86);
    // The whole engine at its busiest takes a small part of the time a block lasts.
    assert!(a["share_of_real_time"].as_f64().unwrap() < 0.5, "{a:#}");
    assert_eq!(a["most_chords"], 8);
    assert!(a["chord_starts_that_waited"].as_u64().unwrap() > 0, "{a:#}");
    assert_eq!(a["notes_skipped_for_a_full_pool"], 0);
    assert_eq!(a["finite"], true);
    assert!(a["peak"].as_f64().unwrap() > 0.05 && a["peak"].as_f64().unwrap() <= 0.7080);
}

/// The pad's pool of eight chords, filled by changing the harmony faster than chords can cross:
/// a new chord waits for room, and the sound has no step anywhere.
#[test]
fn a_full_pool_of_chords_makes_the_next_chord_wait_without_a_click() {
    let p = &front().result("engine_guards")["info"]["pool_full"];
    assert_eq!(p["most_chords"], 8, "{p:#}");
    assert!(p["chord_starts_that_waited"].as_u64().unwrap() > 0, "{p:#}");
    assert!(
        p["largest_click_ratio_4_to_28s"].as_f64().unwrap() <= 2.0,
        "{p:#}"
    );
    assert!(p["peak"].as_f64().unwrap() > 0.01);
}

/// The refinements of the panel: the buttons say which group they open, saving is a second
/// step, the caution sits with the volume, every slider shows a value or its two ends, and the
/// meter is a bar that is read.
#[test]
fn the_panel_names_its_buttons_keeps_saving_quiet_and_shows_a_meter_that_is_read() {
    let p = &front().result("sound_panel")["info"];
    let names = &p["more_button_names"];
    assert_eq!(
        names["closed"],
        serde_json::json!([
            "More tone settings",
            "More melody settings",
            "More pulse settings",
            "More beat settings",
            "More following settings"
        ]),
        "{names}"
    );
    assert_eq!(names["open"][0], "Fewer tone settings", "{names}");
    assert_eq!(p["more_buttons_named_for_their_group"], true);
    // The volume's caution and the mute row.
    assert_eq!(p["volume_note_tied_and_under_the_slider"], true);
    let rows = &p["switch_rows_label_left_switch_right"];
    assert_eq!(rows["muted"], rows["melody_on"], "{rows}");
    assert_eq!(rows["muted"], serde_json::json!([0, 0]), "{rows}");
    // Saving.
    assert_eq!(p["save_form_hidden_at_first"], true);
    assert_eq!(p["save_disabled_while_empty"], true);
    assert_eq!(p["save_looks_secondary_while_empty"], true);
    assert_eq!(p["save_hint_tied_to_the_name"], true);
    assert_eq!(p["save_enabled_with_a_name"], true);
    assert_eq!(p["save_form_hidden_after_cancel"], true);
    assert_eq!(p["save_disabled_for_a_name_of_spaces"], true);
    assert_eq!(p["desk_labels_in_one_style"], true, "{}", p["desk_labels"]);
    // One heading over the preset's place: it reads "Save these settings as" while the form
    // is open, with the kind before it and the volume after.
    assert_eq!(
        p["desk_labels"],
        serde_json::json!(["Session kind", "Save these settings as", "Volume"]),
    );
    assert_eq!(p["own_settings_shown_in_the_list"], true);
    // Sliders: a value or two named ends, never neither and never both; the ends are spoken.
    assert!(p["sliders"].as_u64().unwrap() >= 10, "{}", p["sliders"]);
    assert_eq!(p["sliders_with_neither_value_nor_ends"], 0);
    assert_eq!(p["sliders_with_both"], 0);
    assert!(p["sliders_with_ends"].as_u64().unwrap() >= 3);
    assert_eq!(p["sliders_whose_ends_are_not_spoken"], 0);
    // The unfilled track of a slider against both grounds.
    let track = &p["slider_track_contrast"];
    assert!(track["on_navy"].as_f64().unwrap() >= 3.0, "{track}");
    assert!(track["on_navy_2"].as_f64().unwrap() >= 3.0, "{track}");
    assert!(p["forced_colors_rules"].as_u64().unwrap() >= 8);
    // The meter: a flat bar, not a control, that says where the number stands or that it is off.
    let shape = &p["meter_shape"];
    assert_eq!(shape["is_an_input"], false, "{shape}");
    assert!(shape["corner"].as_f64().unwrap() <= 1.0, "{shape}");
    assert_eq!(shape["widest_part_inside"], true, "{shape}");
    assert_eq!(shape["said_at_0_8"], "Above baseline");
    assert_eq!(p["meter_said_at_0_2"], "Below baseline");
    // A percentage is written with the number and the sign together.
    assert_eq!(p["volume_shown"], "40%");
    let tone = p["tone_said"].as_str().unwrap();
    let digits = tone.chars().take_while(char::is_ascii_digit).count();
    assert!(digits > 0, "{tone}");
    assert_eq!(&tone[digits..], "% from Darker to Brighter");
    assert_eq!(
        p["meter_not_running"],
        serde_json::json!([true, null, true, true])
    );
    let pictures = p["pictures"].as_object().unwrap();
    for name in ["panel_parts_off", "panel_save_as", "panel_delete_confirm"] {
        assert!(pictures.contains_key(name), "{name}");
    }
}

/// The pools of the melody and the pulse filled by a processor of the self-test that asks for
/// more than any settings can: the oldest note fades without a click, what does not fit is left
/// out and counted, every sample is finite, and nothing counted is allocated.
#[test]
fn full_pools_of_notes_and_hits_make_no_click_and_no_counted_allocation() {
    let p = &front().result("pool_full_paths")["info"];
    let m = &p["melody"];
    assert_eq!(m["most_of_the_pool_in_use"], 32, "{m:#}");
    assert!(m["skipped_for_a_full_pool"].as_u64().unwrap() > 0, "{m:#}");
    assert_eq!(
        m["started"].as_u64().unwrap() + m["skipped_for_a_full_pool"].as_u64().unwrap(),
        m["asked"].as_u64().unwrap()
    );
    // More than 24 were asked to sound: the oldest faded each time.
    assert!(m["started"].as_u64().unwrap() > 40, "{m:#}");
    let fades = m["largest_click_ratio_where_the_oldest_fades"]
        .as_f64()
        .unwrap();
    assert!(fades <= 2.0, "{m:#}");
    assert!(
        m["click_ratio_at_the_burst"].as_f64().unwrap() <= 2.0,
        "{m:#}"
    );
    assert_eq!(m["finite"], true);
    assert_eq!(m["counted_after_start_up"], 0, "{m:#}");
    assert!(m["peak"].as_f64().unwrap() > 0.05);
    let h = &p["pulse"];
    assert_eq!(h["most_of_the_pool_in_use"], 16, "{h:#}");
    assert!(h["skipped_for_a_full_pool"].as_u64().unwrap() > 0, "{h:#}");
    assert!(h["started"].as_u64().unwrap() > 16, "{h:#}");
    assert_eq!(h["finite"], true);
    assert_eq!(h["counted_after_start_up"], 0, "{h:#}");
    assert!(h["peak"].as_f64().unwrap() > 0.05);
}

/// Beside a live engine: no counted allocation while it plays with no message, none for the
/// control message a session sends once a second, and a known few for a settings message.
#[test]
fn a_live_engine_allocates_nothing_counted_except_for_a_settings_message() {
    let a = &front().result("live_message_allocations")["info"];
    if no_audio_device_expected() {
        assert_eq!(a["no_audio_device"], true, "{a}");
        return;
    }
    assert_eq!(a["counted_with_no_message"]["calls"], 0, "{a:#}");
    assert_eq!(a["counted_for_the_control_messages"]["calls"], 0, "{a:#}");
    assert_eq!(a["control_messages"], 40);
    // What a settings message costs is written in docs/app/sound.md: the repair of the settings.
    assert_eq!(
        a["counted_per_settings_message"].as_f64().unwrap(),
        5.0,
        "{a:#}"
    );
}

/// What a muted session is promised. Muted, the output is the floor (one millionth of the
/// sound) and not digital zero, so that the web view keeps a hidden page's audio running; and
/// after a stall the engine goes on from where it was: running again soon, no missed time made
/// up, no heap of notes, no non-finite sample, no click where the sound was cut and joined.
fn assert_muted_session(m: &serde_json::Value) {
    // The floor: not zero, and at most one millionth of the ceiling.
    let floor = m["muted_output_peak"].as_f64().unwrap();
    assert!(floor > 1e-9 && floor <= 0.7080e-6, "{m:#}");
    assert!(
        m["muted_output_peak_db"].as_f64().unwrap() <= -120.0,
        "{m:#}"
    );
    assert!(m["unmuted_output_peak"].as_f64().unwrap() > 0.05, "{m:#}");
    assert_eq!(m["muted_output_peak_without_the_floor"], 0.0, "{m:#}");
    assert_eq!(
        m["muted_output_peak_with_a_floor_of_half_asked"], m["muted_output_peak"],
        "{m:#}"
    );
    if no_audio_device_expected() {
        assert_eq!(m["no_audio_device"], true, "{m}");
        return;
    }
    // Muted, the audio clock keeps up with the wall clock.
    // It makes more than 7.5 s of sound in 8 s; or, on a machine whose audio clock itself
    // loses more than that (a CI runner lost a tenth of every second, measured by a context
    // the engine has no part in, running beside it), no less than that context made.
    assert_kept_time(m, "muted_audio_seconds_in_8s");
    // After 3 s in which the engine's callback was not called (3000 ms by a clock of
    // floating-point milliseconds, which once said 2999.9999999999964).
    assert!(m["stalled_for_ms"].as_f64().unwrap() >= 2999.999, "{m:#}");
    assert_eq!(m["running_again"], true, "{m:#}");
    assert!(
        m["running_again_after_ms"].as_f64().unwrap() <= 3000.0,
        "{m:#}"
    );
    assert!(
        m["engine_seconds_made_up"].as_f64().unwrap().abs() <= 1e-6,
        "{m:#}"
    );
    assert!(
        m["music_seconds_between_the_two_messages"]
            .as_f64()
            .unwrap()
            > 0.5,
        "{m:#}"
    );
    assert!(
        m["notes_started_after_the_stall"].as_u64().unwrap()
            <= m["most_notes_the_grid_allows"].as_u64().unwrap(),
        "{m:#}"
    );
    assert_eq!(m["finite"], true, "{m:#}");
    assert!(m["peak_recorded"].as_f64().unwrap() > 0.01, "{m:#}");
    assert!(
        m["click_ratio_at_the_resumption"].as_f64().unwrap() <= 2.0,
        "{m:#}"
    );
    assert_eq!(m["status_at_the_end"], "running", "{m:#}");
}

#[test]
fn a_muted_session_keeps_time_and_goes_on_cleanly_after_a_stall() {
    for run in [front(), hidden()] {
        assert_muted_session(&run.result("muted_session")["info"]);
    }
}

/// The page with the live checks alone, with the window hidden.
#[test]
fn the_live_page_alone_passes_with_the_window_hidden() {
    let page = ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-live.html");
    let window = ("OPEN_ENO_APP_SELFTEST_WINDOW", "hidden");
    let run = run_app_in(fresh_target_dir("sound-live"), &[page, LIMIT, window]);
    run.assert_quiet_console();
    if no_audio_device_expected() {
        assert_eq!(run.result("live_sound")["info"]["no_audio_device"], true);
    } else {
        run.assert_passed(&["live_sound", "muted_session"]);
        let live = &run.result("live_sound")["info"];
        assert_kept_time(live, "audio_seconds_in_8s");
        assert!(live["clock"]["wall_ms"].as_f64().unwrap() >= 8000.0);
    }
    assert_muted_session(&run.result("muted_session")["info"]);
    run.done();
}
