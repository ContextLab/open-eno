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
