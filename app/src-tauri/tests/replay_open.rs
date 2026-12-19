//! What may be opened for replay: a folder a person chose is read as untrusted input, and
//! checked before anything in it is played.

mod support;

use std::path::{Path, PathBuf};

use open_eno_app::commands::recording_to_play;
use open_eno_app::source::{
    MAX_CLOCK_FILE, MAX_RAW_FILE, MAX_REPLAY_SAMPLES, MAX_SMALL_RECORDING_FILE,
};
use serde_json::Value;
use support::{fixture, recording, TempDir};

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// A real recording of the worn capture in `dir/<name>`.
fn worn(dir: &Path, name: &str) -> PathBuf {
    let folder = dir.join(name);
    recording(&folder, &fixture("worn_cues_40s.bin"));
    folder
}

/// The sentence `chosen` is refused with: it names no path.
fn refused(dir: &Path, chosen: &Path) -> String {
    let why = recording_to_play(chosen).expect_err("it was not refused");
    assert!(why.ends_with('.') && why.len() > 20, "{why}");
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    why
}

fn edit_meta(folder: &Path, change: impl FnOnce(&mut Value)) {
    let path = folder.join("meta.json");
    let mut json: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut json);
    std::fs::write(&path, json.to_string()).unwrap();
}

#[test]
fn a_recording_folder_and_a_session_folder_can_be_opened() {
    let dir = TempDir::new("open-good");
    let folder = worn(&dir, "worn");
    assert_eq!(recording_to_play(&folder).unwrap(), folder);
    // A session folder: its first part is played.
    let session = dir.join("a-session");
    copy_tree(&folder, &session.join("part-01"));
    std::fs::write(session.join("session.json"), "{}").unwrap();
    assert_eq!(
        recording_to_play(&session).unwrap(),
        session.join("part-01")
    );
    // The limits themselves, as the sentences state them.
    assert_eq!(MAX_REPLAY_SAMPLES, 24 * 3600 * 250);
    assert_eq!(MAX_RAW_FILE, MAX_REPLAY_SAMPLES * 20 + 1024 * 1024);
}

#[test]
fn what_is_not_a_recording_folder_is_refused() {
    let dir = TempDir::new("open-not");
    let raw = dir.join("capture.bin");
    std::fs::write(&raw, fixture("start_6s.bin")).unwrap();
    let why = refused(&dir, &raw);
    assert!(
        why.contains("capture.bin") && why.contains("examples/bin_to_recording.rs"),
        "{why}"
    );
    let why = refused(&dir, &dir.join("nothing-here"));
    assert!(why.contains("nothing-here"), "{why}");
    let empty = dir.join("empty");
    std::fs::create_dir(&empty).unwrap();
    assert!(refused(&dir, &empty).contains("not a recording"));
    let no_meta = worn(&dir, "no-meta");
    std::fs::remove_file(no_meta.join("meta.json")).unwrap();
    assert!(refused(&dir, &no_meta).contains("meta.json"));
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new("open-links");
    // A whole recording outside the folder that is chosen: nothing of it may be read.
    let outside = worn(&dir, "outside");

    let link = dir.join("folder-is-a-link");
    symlink(&outside, &link).unwrap();
    assert!(refused(&dir, &link).contains("link"));

    for file in ["raw.bin", "meta.json", "markers.jsonl", "clock.jsonl"] {
        let folder = worn(&dir, &format!("link-{file}"));
        std::fs::remove_file(folder.join(file)).unwrap();
        symlink(outside.join(file), folder.join(file)).unwrap();
        let why = refused(&dir, &folder);
        assert!(why.contains(file) && why.contains("link"), "{why}");
    }

    // A session folder whose first part is a link to the recording outside.
    let session = dir.join("session-with-a-linked-part");
    std::fs::create_dir(&session).unwrap();
    std::fs::write(session.join("session.json"), "{}").unwrap();
    symlink(&outside, session.join("part-01")).unwrap();
    assert!(refused(&dir, &session).contains("link"));
    // A session folder whose session file is a link is not taken for a session folder.
    let session = dir.join("session-with-a-linked-file");
    copy_tree(&outside, &session.join("part-01"));
    symlink(outside.join("meta.json"), session.join("session.json")).unwrap();
    refused(&dir, &session);
}

#[test]
fn files_larger_than_a_recording_can_have_are_refused() {
    let dir = TempDir::new("open-large");
    let big = |name: &str, file: &str, bytes: u64| -> String {
        let folder = worn(&dir, name);
        // The length is set without writing the bytes: the file takes no room on the disk.
        let handle = std::fs::OpenOptions::new()
            .write(true)
            .open(folder.join(file))
            .unwrap();
        handle.set_len(bytes).unwrap();
        let began = std::time::Instant::now();
        let why = refused(&dir, &folder);
        assert!(
            began.elapsed() < std::time::Duration::from_secs(2),
            "{file}"
        );
        assert!(why.contains(file) && why.contains("larger"), "{why}");
        why
    };
    big("big-markers", "markers.jsonl", MAX_SMALL_RECORDING_FILE + 1);
    big("big-meta", "meta.json", MAX_SMALL_RECORDING_FILE + 1);
    big("big-clock", "clock.jsonl", MAX_CLOCK_FILE + 1);
    let why = big("big-raw", "raw.bin", MAX_RAW_FILE + 1);
    assert!(why.contains("24 hours"), "{why}");
}

#[test]
fn a_recording_that_claims_more_samples_than_a_day_holds_is_refused() {
    let dir = TempDir::new("open-claims");
    let began = std::time::Instant::now();
    for (name, key, value) in [
        ("samples-over", "samples", MAX_REPLAY_SAMPLES + 1),
        ("samples-huge", "samples", u64::MAX),
        ("lost-over", "lost", MAX_REPLAY_SAMPLES + 1),
        ("lost-huge", "lost", u64::MAX),
    ] {
        let folder = worn(&dir, name);
        edit_meta(&folder, |json| json[key] = value.into());
        let why = refused(&dir, &folder);
        assert!(why.contains("24 hours"), "{name}: {why}");
    }
    // Together over the limit, each under it.
    let folder = worn(&dir, "together-over");
    edit_meta(&folder, |json| {
        json["samples"] = (MAX_REPLAY_SAMPLES / 2 + 1).into();
        json["lost"] = (MAX_REPLAY_SAMPLES / 2 + 1).into();
    });
    assert!(refused(&dir, &folder).contains("24 hours"));
    let folder = worn(&dir, "meta-not-json");
    std::fs::write(folder.join("meta.json"), "{\"samples\": ").unwrap();
    refused(&dir, &folder);
    assert!(began.elapsed() < std::time::Duration::from_secs(10));
}
