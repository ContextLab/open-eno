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
        let source = |parts: &[&Path], speed: f64, gap_s: f64| {
            json!({ "parts": parts.iter().map(|p| text(p)).collect::<Vec<_>>(), "speed": speed, "gap_s": gap_s })
        };
        let scenario = json!({
            "recordings": {
                "demo": text(&made.demo),
                "demo_late": text(&made.demo_late),
                "desk": text(&made.desk),
            },
            "sources": {
                "demo1": source(&[&made.demo], 1.0, 0.0),
                "demo16": source(&[&made.demo], 16.0, 0.0),
                "demo20": source(&[&made.demo], 20.0, 0.0),
                "demo50": source(&[&made.demo], 50.0, 0.0),
                "demo_late20": source(&[&made.demo_late], 20.0, 0.0),
                "desk20": source(&[&made.desk], 20.0, 0.0),
                "demo_parts20": source(&[&made.demo_first, &made.demo_second], 20.0, 30.0),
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
fn front() -> &'static Run {
    static RUN: OnceLock<Run> = OnceLock::new();
    RUN.get_or_init(|| run_app_with("screens-front", &[]))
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
