//! The self-test run: the page's checks report here, the results are written to a folder, and
//! the app exits with a code that says how the run went.
//!
//! `OPEN_ENO_APP_SELFTEST` names the folder. `OPEN_ENO_APP_SELFTEST_PAGE` picks the page (one of
//! `PAGES`); `OPEN_ENO_APP_SELFTEST_TIMEOUT_S` is how long to wait for the report.

use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

/// Every check passed.
pub const EXIT_PASS: i32 = 0;
/// The page reported and at least one check failed.
pub const EXIT_FAILED: i32 = 1;
/// No report arrived in time, or the run could not be set up.
pub const EXIT_NO_REPORT: i32 = 2;

/// Pages a self-test run may load.
const PAGES: [&str; 4] = [
    "selftest.html",
    "selftest-silent.html",
    "selftest-sound.html",
    "selftest-listen.html",
];
const DEFAULT_TIMEOUT_S: u64 = 60;
const PNG_PREFIX: &str = "data:image/png;base64,";
/// The largest WAV file the page may save: a little more than a minute of 16-bit stereo at
/// 48 kHz. The listening files are half a minute (5.8 MB).
const WAV_MOST_BYTES: usize = 12 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Values in one `selftest-tick` event: about what one update of four signal traces holds.
const TICK_VALUES: usize = 52;

/// One self-test run, as the environment describes it.
pub struct Run {
    dir: PathBuf,
    pub page: &'static str,
    timeout: Duration,
    /// What to do with the window once it is up (`OPEN_ENO_APP_SELFTEST_WINDOW`).
    pub window: WindowState,
}

/// How the window stands during the run.
#[derive(Clone, Copy, PartialEq)]
pub enum WindowState {
    /// In front, as a person would use it.
    Front,
    /// Hidden one second after the start, as when the user works in another app.
    Hidden,
}

/// Where the commands write.
pub struct OutDir(PathBuf);

/// What one check found.
#[derive(Serialize, Deserialize)]
pub struct CheckResult {
    name: String,
    pass: bool,
    info: serde_json::Value,
}

#[derive(Serialize)]
struct Report<'a> {
    results: &'a [CheckResult],
    console: &'a [String],
    user_agent: &'a str,
}

#[derive(Clone, Serialize)]
struct Tick {
    i: u32,
    values: Vec<f32>,
}

impl Run {
    /// `Ok(None)` when this is not a self-test run; `Err` when the variables make no sense.
    pub fn from_env() -> Result<Option<Run>, String> {
        let Some(dir) = std::env::var_os("OPEN_ENO_APP_SELFTEST") else {
            return Ok(None);
        };
        if dir.is_empty() {
            return Err("OPEN_ENO_APP_SELFTEST is empty; it must name a folder".into());
        }
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("the folder {} cannot be made: {e}", dir.display()))?;
        let page = match std::env::var("OPEN_ENO_APP_SELFTEST_PAGE") {
            Err(_) => PAGES[0],
            Ok(asked) => PAGES
                .iter()
                .find(|p| **p == asked)
                .copied()
                .ok_or_else(|| format!("{asked:?} is not a self-test page"))?,
        };
        let timeout = match std::env::var("OPEN_ENO_APP_SELFTEST_TIMEOUT_S") {
            Err(_) => DEFAULT_TIMEOUT_S,
            Ok(text) => text
                .parse()
                .map_err(|_| format!("{text:?} is not a number of seconds"))?,
        };
        let window = match std::env::var("OPEN_ENO_APP_SELFTEST_WINDOW").as_deref() {
            Err(_) | Ok("front") => WindowState::Front,
            Ok("hidden") => WindowState::Hidden,
            Ok(other) => return Err(format!("{other:?} is not a window state")),
        };
        Ok(Some(Run {
            dir,
            page,
            timeout: Duration::from_secs(timeout),
            window,
        }))
    }

    /// Remember the folder and start the clock: with no report in time the app exits.
    pub fn start(self, app: &tauri::App) {
        app.manage(OutDir(self.dir));
        std::thread::spawn(move || {
            std::thread::sleep(self.timeout);
            eprintln!(
                "open-eno self-test: no report after {} s",
                self.timeout.as_secs()
            );
            std::process::exit(EXIT_NO_REPORT);
        });
    }
}

/// The page's report: written as `results.json`, then the app exits.
#[tauri::command]
pub fn selftest_report(
    out: State<'_, OutDir>,
    results: Vec<CheckResult>,
    console: Vec<String>,
    user_agent: String,
) -> Result<(), String> {
    let report = Report {
        results: &results,
        console: &console,
        user_agent: &user_agent,
    };
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(out.0.join("results.json"), text).map_err(|e| e.to_string())?;
    let passed = !results.is_empty() && results.iter().all(|r| r.pass);
    std::process::exit(if passed { EXIT_PASS } else { EXIT_FAILED });
}

/// What the page has so far, written as `progress.json` after every check, so that a run that
/// never reports still shows which checks ended, which was running and what the page logged.
#[tauri::command]
pub fn selftest_progress(
    out: State<'_, OutDir>,
    results: Vec<CheckResult>,
    console: Vec<String>,
    running: Option<String>,
) -> Result<(), String> {
    let progress =
        serde_json::json!({ "results": results, "console": console, "running": running });
    let text = serde_json::to_string_pretty(&progress).map_err(|e| e.to_string())?;
    std::fs::write(out.0.join("progress.json"), text).map_err(|e| e.to_string())
}

/// Save a PNG the page drew as `<name>.png`; returns the number of bytes written.
#[tauri::command]
pub fn selftest_save_png(
    out: State<'_, OutDir>,
    name: String,
    data_url: String,
) -> Result<u64, String> {
    if !plain_name(&name) {
        return Err(format!(
            "{name:?} is not a name a picture can be saved under"
        ));
    }
    let encoded = data_url
        .strip_prefix(PNG_PREFIX)
        .ok_or("not a PNG data URL")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|e| e.to_string())?;
    if !bytes.starts_with(PNG_SIGNATURE) {
        return Err("the data is not a PNG".into());
    }
    std::fs::write(out.0.join(format!("{name}.png")), &bytes).map_err(|e| e.to_string())?;
    Ok(bytes.len() as u64)
}

/// Whether `name` is a plain word a file of the run may be saved under.
fn plain_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Save sound the page rendered as `<name>.wav`; returns the number of bytes written.
/// `data` is the whole WAV file in base64.
#[tauri::command]
pub fn selftest_save_wav(
    out: State<'_, OutDir>,
    name: String,
    data: String,
) -> Result<u64, String> {
    if !plain_name(&name) {
        return Err(format!("{name:?} is not a name a sound can be saved under"));
    }
    // Four characters of base64 hold three bytes: refused before anything is decoded.
    if data.len() / 4 * 3 > WAV_MOST_BYTES {
        return Err(format!(
            "the sound is larger than the {WAV_MOST_BYTES} bytes a self-test may save"
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| e.to_string())?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("the data is not a WAV file".into());
    }
    std::fs::write(out.0.join(format!("{name}.wav")), &bytes).map_err(|e| e.to_string())?;
    Ok(bytes.len() as u64)
}

/// Real key presses for the self-test: events made by AppKit and handed to the app's own
/// window, which the web view treats as a person's typing (a key event made by a script in the
/// page is not trusted and moves no native control).
#[cfg(target_os = "macos")]
mod keys {
    use objc2::encode::{Encode, Encoding};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use std::ffi::{c_void, CString};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }

    // SAFETY: the layout and the name are those of CGPoint.
    unsafe impl Encode for Point {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }

    const KEY_DOWN: usize = 10;
    const KEY_UP: usize = 11;
    const SHIFT: usize = 1 << 17;
    /// The flags an arrow key carries: numeric pad and function.
    const ARROW: usize = (1 << 21) | (1 << 23);

    /// The key code, the characters and the modifier flags of a key the self-test may press.
    pub fn known(key: &str) -> Option<(u16, &'static str, usize)> {
        Some(match key {
            "tab" => (48, "\t", 0),
            "shift_tab" => (48, "\u{19}", SHIFT),
            "left" => (123, "\u{f702}", ARROW),
            "right" => (124, "\u{f703}", ARROW),
            "down" => (125, "\u{f701}", ARROW),
            "up" => (126, "\u{f700}", ARROW),
            "space" => (49, " ", 0),
            _ => return None,
        })
    }

    /// Press and release a key in `window`, with `view` (the web view) as the one that gets it.
    ///
    /// # Safety
    /// On the main thread, with `window` an NSWindow and `view` a view inside it.
    pub unsafe fn press(window: *mut c_void, view: *mut c_void, key: (u16, &str, usize)) {
        let window = window.cast::<AnyObject>();
        let view = view.cast::<AnyObject>();
        let (code, characters, flags) = key;
        let text = CString::new(characters).expect("no NUL in a key's characters");
        let _: bool = msg_send![window, makeFirstResponder: view];
        let characters: *mut AnyObject =
            msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()];
        let number: isize = msg_send![window, windowNumber];
        for kind in [KEY_DOWN, KEY_UP] {
            let event: *mut AnyObject = msg_send![
                class!(NSEvent),
                keyEventWithType: kind,
                location: Point { x: 0.0, y: 0.0 },
                modifierFlags: flags,
                timestamp: 0.0f64,
                windowNumber: number,
                context: std::ptr::null_mut::<AnyObject>(),
                characters: characters,
                charactersIgnoringModifiers: characters,
                isARepeat: false,
                keyCode: code,
            ];
            let _: () = msg_send![window, sendEvent: event];
        }
    }
}

/// Press a key `count` times in the app's own window, as a person would (see `keys`). The
/// presses happen on the main thread soon after this returns.
#[tauri::command]
pub fn selftest_key(window: tauri::WebviewWindow, key: String, count: u32) -> Result<(), String> {
    if count == 0 || count > 200 {
        return Err("a key is pressed 1 to 200 times".into());
    }
    #[cfg(target_os = "macos")]
    {
        let known =
            keys::known(&key).ok_or(format!("{key:?} is not a key the self-test presses"))?;
        window
            .with_webview(move |webview| {
                for _ in 0..count {
                    // SAFETY: Tauri runs this on the main thread and hands over its own window
                    // and web view.
                    unsafe { keys::press(webview.ns_window(), webview.inner(), known) };
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, key);
        Err("real key presses are made on macOS only".into())
    }
}

/// Send `count` `selftest-tick` events from a thread of the backend, `per_second` a second.
#[tauri::command]
pub fn selftest_burst(app: AppHandle, count: u32, per_second: u32) -> Result<(), String> {
    if per_second == 0 || per_second > 1000 || count > 10_000 {
        return Err("burst out of range".into());
    }
    std::thread::spawn(move || {
        let gap = Duration::from_secs_f64(1.0 / f64::from(per_second));
        for i in 0..count {
            let values = (0..TICK_VALUES)
                .map(|k| (i as f32) + (k as f32) / 100.0)
                .collect();
            let _ = app.emit("selftest-tick", Tick { i, values });
            std::thread::sleep(gap);
        }
    });
    Ok(())
}
