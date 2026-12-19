//! The folder chooser: the system's own panel for picking one folder.

use std::path::PathBuf;

use tauri::AppHandle;

/// Ask the person for one folder. `Ok(None)` when they cancelled. The panel runs on the main
/// thread; this waits for it and must not itself be called on the main thread.
#[cfg(target_os = "macos")]
pub fn choose_folder(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let (done, chosen) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        // SAFETY: on the main thread, where AppKit's panels must be used.
        let _ = done.send(unsafe { panel::run() });
    })
    .map_err(|e| format!("The folder chooser could not be shown: {e}."))?;
    chosen
        .recv()
        .map_err(|_| "The folder chooser could not be shown.".to_string())
}

/// Ask the person where to save a file, with `suggested` as the name offered. `Ok(None)`
/// when they cancelled. As [`choose_folder`], not to be called on the main thread.
#[cfg(target_os = "macos")]
pub fn choose_save_file(app: &AppHandle, suggested: &str) -> Result<Option<PathBuf>, String> {
    let suggested = std::ffi::CString::new(suggested)
        .map_err(|_| "The file's name cannot be used.".to_string())?;
    let (done, chosen) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        // SAFETY: on the main thread, where AppKit's panels must be used.
        let _ = done.send(unsafe { panel::save(&suggested) });
    })
    .map_err(|e| format!("The save panel could not be shown: {e}."))?;
    chosen
        .recv()
        .map_err(|_| "The save panel could not be shown.".to_string())
}

/// The save panel is the Mac's own; there is none elsewhere.
#[cfg(not(target_os = "macos"))]
pub fn choose_save_file(_app: &AppHandle, _suggested: &str) -> Result<Option<PathBuf>, String> {
    Err("Choosing where to save is available on a Mac only.".to_string())
}

/// The folder chooser is the Mac's own panel; there is none elsewhere.
#[cfg(not(target_os = "macos"))]
pub fn choose_folder(_app: &AppHandle) -> Result<Option<PathBuf>, String> {
    Err("Choosing a folder is available on a Mac only.".to_string())
}

#[cfg(target_os = "macos")]
mod panel {
    use std::ffi::{c_char, CStr};
    use std::path::PathBuf;

    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    /// `NSModalResponseOK`.
    const OK: isize = 1;

    /// Show an `NSOpenPanel` for one folder and wait for the person.
    ///
    /// # Safety
    /// On the main thread.
    pub unsafe fn run() -> Option<PathBuf> {
        let panel: *mut AnyObject = msg_send![class!(NSOpenPanel), openPanel];
        if panel.is_null() {
            return None;
        }
        let _: () = msg_send![panel, setCanChooseDirectories: true];
        let _: () = msg_send![panel, setCanChooseFiles: false];
        let _: () = msg_send![panel, setAllowsMultipleSelection: false];
        let response: isize = msg_send![panel, runModal];
        if response != OK {
            return None;
        }
        path_of(panel)
    }

    /// Show an `NSSavePanel` that offers the name `suggested` and wait for the person.
    ///
    /// # Safety
    /// On the main thread.
    pub unsafe fn save(suggested: &CStr) -> Option<PathBuf> {
        let panel: *mut AnyObject = msg_send![class!(NSSavePanel), savePanel];
        if panel.is_null() {
            return None;
        }
        let name: *mut AnyObject =
            msg_send![class!(NSString), stringWithUTF8String: suggested.as_ptr()];
        if !name.is_null() {
            let _: () = msg_send![panel, setNameFieldStringValue: name];
        }
        let response: isize = msg_send![panel, runModal];
        if response != OK {
            return None;
        }
        path_of(panel)
    }

    /// The path the person settled on in `panel`.
    ///
    /// # Safety
    /// On the main thread, with `panel` an `NSSavePanel` (or the open panel, which is one)
    /// that has been answered.
    unsafe fn path_of(panel: *mut AnyObject) -> Option<PathBuf> {
        let url: *mut AnyObject = msg_send![panel, URL];
        if url.is_null() {
            return None;
        }
        let path: *mut AnyObject = msg_send![url, path];
        if path.is_null() {
            return None;
        }
        let text: *const c_char = msg_send![path, UTF8String];
        if text.is_null() {
            return None;
        }
        // SAFETY: `UTF8String` gives a NUL-terminated string that lives as long as `path`.
        CStr::from_ptr(text).to_str().ok().map(PathBuf::from)
    }
}
