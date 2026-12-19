//! What may be opened for replay: a folder a person chose is read as untrusted input, and
//! checked before anything in it is played.

mod support;

use std::path::{Path, PathBuf};

use open_eno::headset::Wait;
use open_eno_app::commands::recording_to_play;
use open_eno_app::source::{
    check_recording, Next, ReplaySpec, ReplayTransport, Source, MAX_CLOCK_FILE, MAX_RAW_FILE,
    MAX_REPLAY_SAMPLES, MAX_SMALL_RECORDING_FILE,
};
use serde_json::Value;
use support::{fixture, packets, recording, signals, TempDir};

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
    assert!(!why.contains("  "), "{why}");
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
    // Said to a person using the app: no developer's example is named.
    assert!(
        why == "capture.bin is a file, not a recording folder." && !why.contains("examples"),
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
    ] {
        let folder = worn(&dir, name);
        edit_meta(&folder, |json| json[key] = value.into());
        let why = refused(&dir, &folder);
        assert!(why.contains("24 hours"), "{name}: {why}");
    }
    // `samples` in the metadata counts positions, lost ones included: more lost than that
    // cannot be.
    let folder = worn(&dir, "more-lost-than-positions");
    edit_meta(&folder, |json| json["lost"] = 9997.into());
    refused(&dir, &folder);
    let folder = worn(&dir, "meta-not-json");
    std::fs::write(folder.join("meta.json"), "{\"samples\": ").unwrap();
    refused(&dir, &folder);
    assert!(began.elapsed() < std::time::Duration::from_secs(10));
}

/// One start-up packet, as a link begins with, so that the next ordinary packet is sample 0.
fn start_up_packet() -> Vec<u8> {
    let mut bytes = vec![0x62, 0x53, 0xFF, 0xFF];
    for channel in 0..4u8 {
        bytes.extend_from_slice(&[0, 0, 0, 0x50 + channel]);
    }
    bytes
}

/// Bytes of `count` packets that all carry the same counter: each one after the first
/// says 65 535 samples were lost before it. A few kilobytes that claim hours.
fn jumping(count: usize) -> Vec<u8> {
    let rows = signals::stepped();
    let mut bytes = start_up_packet();
    for row in &rows[..count] {
        bytes.extend_from_slice(&packets(std::slice::from_ref(row), 7));
    }
    bytes
}

#[test]
fn the_limit_is_on_what_the_bytes_decode_to_not_on_what_the_metadata_says() {
    let dir = TempDir::new("open-decoded");
    // 400 packets, 8 kB, decode to 26 million positions: more than 24 hours. The metadata
    // beside them is that of a real recording of 40 seconds.
    let folder = worn(&dir, "small-meta-large-jumps");
    let bytes = jumping(400);
    assert!(bytes.len() < 10_000);
    const { assert!(399 * 65_536 > MAX_REPLAY_SAMPLES) };
    std::fs::write(folder.join("raw.bin"), &bytes).unwrap();
    let began = std::time::Instant::now();
    let why = refused(&dir, &folder);
    assert!(began.elapsed() < std::time::Duration::from_secs(2));
    assert!(why.contains("24 hours"), "{why}");
    // The same with metadata that says nothing (a recording that was never closed).
    let folder = worn(&dir, "unfinished-large-jumps");
    std::fs::write(folder.join("raw.bin"), &bytes).unwrap();
    edit_meta(&folder, |json| {
        json["finished"] = false.into();
        json["samples"] = 0.into();
        json["lost"] = 0.into();
    });
    assert!(refused(&dir, &folder).contains("24 hours"));
    assert!(Source::replay(ReplaySpec {
        parts: vec![folder],
        speed: 100.0,
        gap_s: 0.0,
        as_link: true,
    })
    .is_err());
}

#[test]
fn a_closed_recording_whose_metadata_disagrees_with_its_bytes_is_refused() {
    let dir = TempDir::new("open-disagree");
    // What a real recording gives: the counts decoded from its bytes, which are those of
    // its metadata.
    let folder = worn(&dir, "worn");
    let counts = check_recording(&folder).unwrap();
    assert_eq!((counts.positions, counts.lost), (9996, 0));
    // Bytes under the limit that the metadata does not describe.
    let folder = worn(&dir, "other-bytes");
    std::fs::write(folder.join("raw.bin"), jumping(10)).unwrap();
    let why = refused(&dir, &folder);
    assert!(
        why.contains("meta.json") && why.contains("does not agree"),
        "{why}"
    );
    // One sample more or less is a disagreement too: the library's writer counts exactly.
    for (name, key, value) in [
        ("one-more", "samples", 9997),
        ("one-fewer", "samples", 9995),
        ("one-lost", "lost", 1),
    ] {
        let folder = worn(&dir, name);
        edit_meta(&folder, |json| json[key] = value.into());
        let why = refused(&dir, &folder);
        assert!(why.contains("does not agree"), "{name}: {why}");
    }
    // A recording that was never closed has no counts in its metadata (the library leaves
    // them 0): its bytes are counted instead.
    let folder = worn(&dir, "never-closed");
    std::fs::write(folder.join("raw.bin"), jumping(10)).unwrap();
    edit_meta(&folder, |json| {
        json["finished"] = false.into();
        json["samples"] = 0.into();
        json["lost"] = 0.into();
    });
    let counts = check_recording(&folder).unwrap();
    assert_eq!(
        (counts.positions, counts.lost),
        (9 * 65_536 + 1, 9 * 65_535)
    );
}

/// What a link gives until it ends: the last position it reached and why it ended.
fn play(headset: &open_eno::headset::Headset) -> (u64, String) {
    let mut stream = headset.stream(100_000);
    let began = std::time::Instant::now();
    let reason = loop {
        assert!(
            began.elapsed() < std::time::Duration::from_secs(30),
            "no end"
        );
        match stream.next_timeout(std::time::Duration::from_millis(200)) {
            Wait::Item(Ok(_)) | Wait::TimedOut => {}
            Wait::Item(Err(e)) => break e.to_string(),
            Wait::End => break "the stream ended".to_string(),
        }
    };
    (headset.sample_index(), reason)
}

#[test]
fn a_recording_changed_after_it_was_checked_is_played_as_it_was_checked() {
    let dir = TempDir::new("open-changed");
    let folder = dir.join("changed");
    let mut bytes = start_up_packet();
    bytes.extend_from_slice(&packets(&signals::stepped()[..1000], 0));
    recording(&folder, &bytes);
    let mut source = Source::replay(ReplaySpec {
        parts: vec![folder.clone()],
        speed: 100.0,
        gap_s: 0.0,
        as_link: true,
    })
    .unwrap();
    // The check has passed. Now the bytes on the disk become ones that decode to far more
    // than 24 hours, and then the folder goes altogether.
    std::fs::write(folder.join("raw.bin"), jumping(2000)).unwrap();
    let Next::Link(link) = source.next() else {
        panic!("no link");
    };
    std::fs::remove_dir_all(&folder).unwrap();
    // The link plays what was checked: the 1000 samples, to their end. Nothing is read
    // from the folder after the check.
    let (reached, reason) = play(&link.headset);
    assert_eq!(reached, 1000);
    assert!(reason.contains("the recording ended"), "{reason}");
    let _ = link.headset.close();
    // And the same source again, from the same bytes.
    let mut again = source.again();
    let Next::Link(link) = again.next() else {
        panic!("no link");
    };
    assert_eq!(play(&link.headset).0, 1000);
    let _ = link.headset.close();
}

#[test]
fn a_replayed_link_ends_at_the_limit_whatever_bytes_it_is_given() {
    // Bytes that never went through the check: 2000 packets, 131 million positions.
    let transport = ReplayTransport::from_bytes("unchecked", jumping(2000).into(), 100.0).unwrap();
    let headset = open_eno::headset::Headset::start(Box::new(transport)).unwrap();
    let (reached, reason) = play(&headset);
    assert!(reason.contains("24 hours"), "{reason}");
    // Cut at the last packet within the limit: the next would have been 65 536 positions on.
    assert_eq!(reached, 329 * 65_536 + 1);
    assert!(reached <= MAX_REPLAY_SAMPLES && reached + 65_536 > MAX_REPLAY_SAMPLES);
    let _ = headset.close();
}
