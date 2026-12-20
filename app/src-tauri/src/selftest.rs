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
const PAGES: [&str; 6] = [
    "selftest.html",
    "selftest-silent.html",
    "selftest-sound.html",
    "selftest-listen.html",
    "selftest-live.html",
    "selftest-screens.html",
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
                .chain(open_eno_app::commands::SELFTEST_PAGES.iter())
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

/// Which group of the screens' checks to run (`OPEN_ENO_APP_SELFTEST_CHECKS`); `"front"` when
/// the variable is not set.
#[tauri::command]
pub fn selftest_checks() -> String {
    std::env::var("OPEN_ENO_APP_SELFTEST_CHECKS").unwrap_or_else(|_| "front".to_string())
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
            "enter" => (36, "\r", 0),
            "escape" => (53, "\u{1b}", 0),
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

/// A picture of the web view, asked of the web view itself (WKWebView's `takeSnapshot`), so
/// that it shows what the page drew and nothing else on the screen.
#[cfg(target_os = "macos")]
mod picture {
    use block2::RcBlock;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::sync::mpsc::Sender;

    /// A PNG and what was counted in its pixels.
    pub struct Picture {
        pub png: Vec<u8>,
        pub width: usize,
        pub height: usize,
        /// Distinct colours among the pixels looked at (every third in each direction).
        pub colours: usize,
        /// The same count inside the region asked about, if one was.
        pub region_colours: Option<usize>,
    }

    /// Ask `view` (a WKWebView) for a picture; the answer is sent on `done` from the main thread.
    /// `region` is a part of the picture as fractions of its size: left, top, width, height.
    ///
    /// # Safety
    /// On the main thread, with `view` a WKWebView.
    pub unsafe fn take(
        view: *mut c_void,
        region: Option<[f64; 4]>,
        viewport: Option<[f64; 2]>,
        done: Sender<Result<Picture, String>>,
    ) {
        let view = view.cast::<AnyObject>();
        // The web view can be larger than what the page lays out in (it was 32 points higher
        // under one system's title bar); a picture of the viewport alone is asked for by size.
        let config: *mut AnyObject = match viewport {
            Some([width, height]) => {
                let config: *mut AnyObject = msg_send![class!(WKSnapshotConfiguration), new];
                let rect = Rect {
                    x: 0.0,
                    y: 0.0,
                    width,
                    height,
                };
                let _: () = msg_send![config, setRect: rect];
                config
            }
            None => std::ptr::null_mut(),
        };
        let handler = RcBlock::new(move |image: *mut AnyObject, _error: *mut AnyObject| {
            let result = if image.is_null() {
                Err("the web view gave no picture".to_string())
            } else {
                // SAFETY: `image` is the NSImage the web view made.
                unsafe { read(image, region) }
            };
            let _ = done.send(result);
        });
        let _: () = msg_send![
            view,
            takeSnapshotWithConfiguration: config,
            completionHandler: &*handler,
        ];
        if !config.is_null() {
            // The web view keeps its own copy.
            let _: () = msg_send![config, release];
        }
    }

    /// A rectangle as AppKit takes one (`CGRect`: an origin and a size, four doubles).
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }

    // SAFETY: four doubles in the order and layout of `CGRect`.
    unsafe impl objc2::encode::Encode for Rect {
        const ENCODING: objc2::encode::Encoding = objc2::encode::Encoding::Struct(
            "CGRect",
            &[
                objc2::encode::Encoding::Struct(
                    "CGPoint",
                    &[
                        objc2::encode::Encoding::Double,
                        objc2::encode::Encoding::Double,
                    ],
                ),
                objc2::encode::Encoding::Struct(
                    "CGSize",
                    &[
                        objc2::encode::Encoding::Double,
                        objc2::encode::Encoding::Double,
                    ],
                ),
            ],
        );
    }

    unsafe fn read(image: *mut AnyObject, region: Option<[f64; 4]>) -> Result<Picture, String> {
        let tiff: *mut AnyObject = msg_send![image, TIFFRepresentation];
        if tiff.is_null() {
            return Err("the picture has no pixels".into());
        }
        let bitmap: *mut AnyObject = msg_send![class!(NSBitmapImageRep), imageRepWithData: tiff];
        if bitmap.is_null() {
            return Err("the picture could not be read".into());
        }
        let width: isize = msg_send![bitmap, pixelsWide];
        let height: isize = msg_send![bitmap, pixelsHigh];
        let row: isize = msg_send![bitmap, bytesPerRow];
        let bits: isize = msg_send![bitmap, bitsPerPixel];
        let data: *mut u8 = msg_send![bitmap, bitmapData];
        let (width, height, row, step) = (
            width as usize,
            height as usize,
            row as usize,
            (bits / 8) as usize,
        );
        if data.is_null() || step < 3 || width == 0 || height == 0 {
            return Err(format!(
                "unexpected picture: {width} x {height}, {bits} bits a pixel"
            ));
        }
        let pixels = std::slice::from_raw_parts(data, row * height);
        let count = |x0: usize, y0: usize, x1: usize, y1: usize| {
            let mut seen = HashSet::new();
            for y in (y0..y1.min(height)).step_by(3) {
                for x in (x0..x1.min(width)).step_by(3) {
                    let at = y * row + x * step;
                    seen.insert([pixels[at], pixels[at + 1], pixels[at + 2]]);
                }
            }
            seen.len()
        };
        let colours = count(0, 0, width, height);
        let region_colours = region.map(|[left, top, w, h]| {
            let hold = |v: f64, most: usize| (v.clamp(0.0, 1.0) * most as f64) as usize;
            count(
                hold(left, width),
                hold(top, height),
                hold(left + w, width),
                hold(top + h, height),
            )
        });
        let properties: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
        const PNG: usize = 4;
        let png: *mut AnyObject =
            msg_send![bitmap, representationUsingType: PNG, properties: properties];
        if png.is_null() {
            return Err("the picture could not be written as PNG".into());
        }
        let length: usize = msg_send![png, length];
        let bytes: *const c_void = msg_send![png, bytes];
        let png = std::slice::from_raw_parts(bytes.cast::<u8>(), length).to_vec();
        Ok(Picture {
            png,
            width,
            height,
            colours,
            region_colours,
        })
    }
}

/// Save a picture of the web view as `<name>.png` and say what is in it: its size in pixels,
/// how many distinct colours it has, and how many inside `region` (left, top, width, height
/// as fractions of the picture) when one is given. With `viewport` (a width and a height in
/// points) the picture is of that much of the web view from its top-left corner.
#[tauri::command(async)]
pub fn selftest_snapshot(
    window: tauri::WebviewWindow,
    out: State<'_, OutDir>,
    name: String,
    region: Option<[f64; 4]>,
    viewport: Option<[f64; 2]>,
) -> Result<serde_json::Value, String> {
    if !plain_name(&name) {
        return Err(format!(
            "{name:?} is not a name a picture can be saved under"
        ));
    }
    #[cfg(target_os = "macos")]
    {
        let (done, answer) = std::sync::mpsc::channel();
        window
            .with_webview(move |webview| {
                // SAFETY: Tauri runs this on the main thread and hands over its own web view.
                unsafe { picture::take(webview.inner(), region, viewport, done) };
            })
            .map_err(|e| e.to_string())?;
        let picture = answer
            .recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|_| "the web view gave no picture in 10 s".to_string())??;
        if !picture.png.starts_with(PNG_SIGNATURE) {
            return Err("the picture is not a PNG".into());
        }
        std::fs::write(out.0.join(format!("{name}.png")), &picture.png)
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "bytes": picture.png.len(),
            "width": picture.width,
            "height": picture.height,
            "colours": picture.colours,
            "region_colours": picture.region_colours,
        }))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, out, region, viewport);
        Err("pictures of the web view are taken on macOS only".into())
    }
}

/// Give the window an inner size in points, for pictures at more than one size. The smallest
/// size the app normally allows is lifted for the run.
#[tauri::command]
pub fn selftest_resize(
    window: tauri::WebviewWindow,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if !(400.0..=3000.0).contains(&width) || !(300.0..=2000.0).contains(&height) {
        return Err("size out of range".into());
    }
    window
        .set_min_size(None::<tauri::LogicalSize<f64>>)
        .map_err(|e| e.to_string())?;
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|e| e.to_string())
}

/// Where the window is and what room the screen has for windows, in points from the screen's
/// top left: `outer` and `work` as left, top, width, height. `cramped` says that the window
/// reaches the bottom of that room or fills its height: the system then did not give the
/// height that was asked for (a display too small for it, as a CI runner's can be).
#[tauri::command]
pub fn selftest_room(window: tauri::WebviewWindow) -> Result<serde_json::Value, String> {
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let at = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.outer_size().map_err(|e| e.to_string())?;
    let monitor = window
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("the window is on no screen")?;
    let work = monitor.work_area();
    let points = |v: f64| (v / scale).round();
    let outer = [
        points(f64::from(at.x)),
        points(f64::from(at.y)),
        points(f64::from(size.width)),
        points(f64::from(size.height)),
    ];
    let room = [
        points(f64::from(work.position.x)),
        points(f64::from(work.position.y)),
        points(f64::from(work.size.width)),
        points(f64::from(work.size.height)),
    ];
    let cramped = outer[1] + outer[3] >= room[1] + room[3] - 2.0 || outer[3] >= room[3] - 2.0;
    Ok(serde_json::json!({ "outer": outer, "work": room, "cramped": cramped }))
}

/// Every file of the UI held in the program, read back the way the web view is given it:
/// its name and its length, and the names of those that cannot be read back. A file whose
/// held copy is damaged is answered with the start page instead, which is how it is found.
#[tauri::command]
pub fn selftest_assets(app: AppHandle) -> serde_json::Value {
    let resolver = app.asset_resolver();
    let start_page = resolver.get("index.html".into()).map(|asset| asset.bytes);
    let mut files = Vec::new();
    let mut damaged = Vec::new();
    for (key, _) in resolver.iter() {
        let name = key.trim_start_matches('/').to_string();
        match resolver.get(name.clone()) {
            Some(asset) if name == "index.html" || Some(&asset.bytes) != start_page.as_ref() => {
                files.push((name, asset.bytes.len()));
            }
            _ => damaged.push(name),
        }
    }
    files.sort();
    damaged.sort();
    serde_json::json!({ "files": files, "damaged": damaged })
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

/// Show or hide the window `after_ms` from now, from a thread of the backend, so that it
/// happens even while the page itself is held back. Returns whether the window is visible at
/// the time of the call.
#[tauri::command]
pub fn selftest_window(
    window: tauri::WebviewWindow,
    shown: bool,
    after_ms: u64,
) -> Result<bool, String> {
    if after_ms > 60_000 {
        return Err("wait out of range".into());
    }
    let visible = window.is_visible().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(after_ms));
        let _ = if shown {
            // Shown and made the window that takes the keys: another program may have come
            // in front since the run began.
            window.show().and_then(|()| window.set_focus())
        } else {
            window.hide()
        };
    });
    Ok(visible)
}
