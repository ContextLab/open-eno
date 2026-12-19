//! A disk that fills up during a session: a real small disk image, mounted for the test, on
//! which the writes really fail for want of space.

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use open_eno::analysis::state::SessionKind;
use open_eno_app::log::{read, scan};
use open_eno_app::session_files::{EndedBy, METRICS_FILE};
use support::session::{args, link, run, stepped_dir};
use support::TempDir;

/// A disk image of `megabytes`, mounted at a folder inside `dir` until dropped.
struct Disk {
    mount: PathBuf,
}

impl Disk {
    fn new(dir: &Path, megabytes: u32) -> Disk {
        let image = dir.join("disk.dmg");
        let mount = dir.join("disk");
        std::fs::create_dir(&mount).unwrap();
        let made = Command::new("hdiutil")
            .args([
                "create",
                "-quiet",
                "-fs",
                "HFS+",
                "-volname",
                "open-eno-test",
            ])
            .arg("-size")
            .arg(format!("{megabytes}m"))
            .arg(&image)
            .status()
            .unwrap();
        assert!(made.success(), "the disk image could not be made");
        let attached = Command::new("hdiutil")
            .args(["attach", "-quiet", "-nobrowse", "-mountpoint"])
            .arg(&mount)
            .arg(&image)
            .status()
            .unwrap();
        assert!(attached.success(), "the disk image could not be mounted");
        Disk { mount }
    }

    fn free_bytes(&self) -> u64 {
        let out = Command::new("df")
            .arg("-k")
            .arg(&self.mount)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let fields: Vec<&str> = text.lines().last().unwrap().split_whitespace().collect();
        fields[3].parse::<u64>().unwrap() * 1024
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _ = Command::new("hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(&self.mount)
            .status();
    }
}

#[test]
fn a_full_disk_is_said_at_once_and_leaves_whole_lines_the_log_reads() {
    let dir = TempDir::new("disk-full");
    let disk = Disk::new(&dir, 4);
    let sessions = disk.mount.join("sessions");
    // All of the disk but some 150 kB is taken: the recording grows by 5 kB a second of
    // signal and the lines by more than 1 kB, so the disk is full well before the end.
    let filler = disk.mount.join("filler");
    let take = disk.free_bytes() - 150_000;
    std::fs::write(&filler, vec![0u8; take as usize]).unwrap();
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &sessions,
    );
    s.events.wait_for(
        "a save error",
        |e| matches!(e, open_eno_app::engine::Event::Session(x) if x.save_error.is_some()),
    );
    let said_at = s
        .events
        .sessions()
        .iter()
        .find(|e| e.save_error.is_some())
        .map(|e| e.second)
        .unwrap();
    // Space returns.
    std::fs::remove_file(&filler).unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    let why = summary.save_error.clone().unwrap();
    println!("a full disk was said at second {said_at}: {why}");
    assert!(why.contains(METRICS_FILE) && why.ends_with('.'), "{why}");
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    assert!(said_at < 100, "{said_at}");
    // The session itself went on to its end.
    assert_eq!(summary.ended_by, EndedBy::SourceEnded);
    assert_eq!(s.events.count("metrics"), 160);
    // The file holds whole lines only, up to the line before the one that did not fit:
    // nothing of that line, and no line after it.
    let text = std::fs::read_to_string(s.folder().join(METRICS_FILE)).unwrap();
    assert!(text.ends_with('\n'));
    let kept: Vec<u64> = text
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["second"]
                .as_u64()
                .unwrap()
        })
        .collect();
    assert!(!kept.is_empty() && kept.len() < 160, "{}", kept.len());
    assert_eq!(kept, (1..=kept.len() as u64).collect::<Vec<u64>>());
    assert!(kept.len() as u64 <= said_at);
    // The Log lists the session, with the sentence.
    let found = scan(&sessions).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions.len(), 1);
    assert_eq!(found.sessions[0].save_error.as_deref(), Some(why.as_str()));
    assert!(found.sessions[0].finished);
    let whole = read(&sessions, &found.sessions[0].id).unwrap();
    assert_eq!(whole.metrics.len(), kept.len());
}
