//! The app's settings: one JSON file in the app's configuration folder.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::session_files::Measure;

/// The largest `ui` object stored, as JSON text.
const UI_MOST_BYTES: usize = 1_000_000;

/// What the app remembers between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The folder sessions are saved in, as a full path; `None` for the default folder.
    pub sessions_dir: Option<String>,
    /// The mains frequency the filters remove: 50 or 60.
    pub mains_hz: u32,
    /// The second at which the baseline closes if it has enough values: 10 to 600.
    pub baseline_s: u32,
    /// Whether a session is saved unless its start says otherwise.
    pub save_sessions: bool,
    /// Which measure the screens show first.
    pub measure: Measure,
    /// An object the page owns (sound settings, last task labels, ...).
    pub ui: serde_json::Value,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            sessions_dir: None,
            mains_hz: 60,
            baseline_s: 60,
            save_sessions: true,
            measure: Measure::App,
            ui: serde_json::json!({}),
        }
    }
}

/// Where the settings file is and where sessions go when the settings name no folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Places {
    pub settings_file: PathBuf,
    pub default_sessions_dir: PathBuf,
}

/// The stored settings. A missing file, or one that cannot be read as settings, gives the
/// default; a file without `measure` or `ui` gets their defaults.
pub fn load(places: &Places) -> Settings {
    fs::read_to_string(&places.settings_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        // The file can be edited by hand: what `save` would refuse is not used.
        .filter(|settings| check(settings).is_ok())
        .unwrap_or_default()
}

/// Why `settings` cannot be stored, if anything.
fn check(settings: &Settings) -> Result<(), String> {
    if settings.mains_hz != 50 && settings.mains_hz != 60 {
        return Err("The mains frequency must be 50 or 60 Hz.".into());
    }
    if !(10..=600).contains(&settings.baseline_s) {
        return Err("The baseline must be between 10 and 600 seconds long.".into());
    }
    if let Some(dir) = &settings.sessions_dir {
        let path = Path::new(dir);
        if !path.is_absolute() {
            return Err("The sessions folder must be given as a full path.".into());
        }
        if path.exists() && !path.is_dir() {
            return Err("The sessions folder's path names a file, not a folder.".into());
        }
    }
    if !settings.ui.is_object() {
        return Err("The page's own settings must be an object.".into());
    }
    let size = serde_json::to_string(&settings.ui).map_or(usize::MAX, |text| text.len());
    if size > UI_MOST_BYTES {
        return Err("The page's own settings are too large to store (over 1 MB).".into());
    }
    Ok(())
}

/// Check `settings` and store them; returns what was stored. A refusal is a sentence and
/// leaves the stored file as it was.
pub fn save(places: &Places, settings: &Settings) -> Result<Settings, String> {
    check(settings)?;
    let failed = |e: std::io::Error| format!("The settings could not be stored: {e}.");
    let text = serde_json::to_vec_pretty(settings)
        .map_err(|e| format!("The settings could not be stored: {e}."))?;
    if let Some(parent) = places.settings_file.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    let tmp = places.settings_file.with_extension("json.tmp");
    let written = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, &places.settings_file));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.map_err(failed)?;
    Ok(settings.clone())
}

/// The folder sessions are saved in under `settings`.
pub fn sessions_dir(places: &Places, settings: &Settings) -> PathBuf {
    settings
        .sessions_dir
        .as_ref()
        .map_or_else(|| places.default_sessions_dir.clone(), PathBuf::from)
}
