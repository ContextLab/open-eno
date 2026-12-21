//! A recording played as the link: the library's own headset reads it through a transport
//! that paces `raw.bin`, and a source hands out one link per part.

mod support;

use std::path::Path;
use std::time::{Duration, Instant};

use open_eno::error::Error;
use open_eno::headset::{Headset, Wait};
use open_eno::replay::read_recording;
use open_eno::transport::Transport;
use open_eno_app::say::say;
use open_eno_app::source::{Next, ReplaySpec, ReplayTransport, Source};
use support::{fixture, recording, TempDir};

/// The worn recording as a recording folder `worn` inside `dir`.
fn worn_dir(dir: &Path) -> std::path::PathBuf {
    let worn = dir.join("worn");
    recording(&worn, &fixture("worn_cues_40s.bin"));
    worn
}

/// Read a stream to its end: every row, and the error it ended with, if any.
fn drain(headset: &Headset) -> (Vec<[f64; 4]>, Option<Error>) {
    let mut rows = Vec::new();
    let mut last = None;
    for item in headset.stream(6000) {
        match item {
            Ok(chunk) => {
                assert!(last.is_none(), "a chunk after the error");
                assert_eq!(chunk.first_sample as usize, rows.len());
                assert_eq!(chunk.lost, 0);
                rows.extend(chunk.data);
            }
            Err(e) => last = Some(e),
        }
    }
    (rows, last)
}

fn assert_recording_ended(last: Option<Error>) {
    match last {
        Some(Error::Disconnected(reason)) => {
            assert!(reason.contains("the recording ended"), "{reason}")
        }
        other => panic!("the stream ended with {other:?}"),
    }
}

#[test]
fn the_headset_on_a_replay_gives_the_recorded_samples_then_a_lost_link() {
    let dir = TempDir::new("source-rows");
    let worn = worn_dir(&dir);
    let headset = Headset::start(Box::new(ReplayTransport::open(&worn, 50.0).unwrap())).unwrap();
    let (rows, last) = drain(&headset);
    let recorded = read_recording(&worn).unwrap().data;
    assert_eq!(recorded.len(), 9996);
    assert_eq!(rows, recorded);
    assert_recording_ended(last);
}

#[test]
fn a_recording_made_through_the_replayed_link_is_the_same_bytes() {
    let dir = TempDir::new("source-bytes");
    let worn = worn_dir(&dir);
    let out = dir.join("out");
    let headset = Headset::start(Box::new(ReplayTransport::open(&worn, 50.0).unwrap())).unwrap();
    let handle = headset.record(&out, None).unwrap();
    let (rows, last) = drain(&headset);
    assert_eq!(rows.len(), 9996);
    assert_recording_ended(last);
    let meta = handle.close().unwrap();
    assert_eq!(meta.samples, 9996);
    assert_eq!(
        std::fs::read(out.join("raw.bin")).unwrap(),
        std::fs::read(worn.join("raw.bin")).unwrap()
    );
    let back = read_recording(&out).unwrap();
    assert_eq!(back.meta.samples, 9996);
    assert!(back.meta.finished);
}

#[test]
fn the_pace_follows_the_speed() {
    let dir = TempDir::new("source-pace");
    let worn = worn_dir(&dir);

    // Speed 20: the 40 s take about 2 s from the first chunk to the end.
    let headset = Headset::start(Box::new(ReplayTransport::open(&worn, 20.0).unwrap())).unwrap();
    let mut stream = headset.stream(6000);
    let mut first = None;
    let mut rows = 0;
    for chunk in (&mut stream).flatten() {
        first.get_or_insert_with(Instant::now);
        rows += chunk.data.len();
    }
    let took = first.unwrap().elapsed().as_secs_f64();
    assert_eq!(rows, 9996);
    assert!((1.8..=3.5).contains(&took), "speed 20 took {took} s");

    // Speed 1: 2 s of wall time give about 500 samples.
    let began = Instant::now();
    let headset = Headset::start(Box::new(ReplayTransport::open(&worn, 1.0).unwrap())).unwrap();
    let mut stream = headset.stream(6000);
    let mut rows = 0;
    while began.elapsed() < Duration::from_secs(2) {
        let left = Duration::from_secs(2).saturating_sub(began.elapsed());
        if let Wait::Item(Ok(chunk)) = stream.next_timeout(left) {
            rows += chunk.data.len();
        }
    }
    assert!((400..=600).contains(&rows), "speed 1 gave {rows} samples");
    headset.close().unwrap();

    // The source's clock runs at the speed: after about a second it says twenty times the
    // time that really went by, which is measured (a busy machine sleeps longer than asked).
    let before = Instant::now();
    let source = Source::replay(ReplaySpec {
        parts: vec![worn.clone()],
        speed: 20.0,
        gap_s: 0.0,
        as_link: false,
    })
    .unwrap();
    let started = Instant::now();
    std::thread::sleep(Duration::from_secs(1));
    let least = 20.0 * started.elapsed().as_secs_f64();
    let now = source.now_s();
    let most = 20.0 * before.elapsed().as_secs_f64();
    assert!(now >= 19.0, "the clock said {now} s");
    assert!(
        (least - 1.0..=most + 1.0).contains(&now),
        "the clock said {now} s after {least} to {most} s at the speed"
    );
}

#[test]
fn the_start_byte_goes_nowhere_and_only_once() {
    let dir = TempDir::new("source-start-byte");
    let worn = worn_dir(&dir);
    let before = std::fs::read(worn.join("raw.bin")).unwrap();
    let mut transport = ReplayTransport::open(&worn, 50.0).unwrap();
    assert_eq!(transport.write_start_byte(), Ok(()));
    assert!(matches!(
        transport.write_start_byte(),
        Err(Error::OpenError(_))
    ));
    assert_eq!(transport.describe(), "replay of worn");
    transport.close().unwrap();
    transport.close().unwrap();
    assert_eq!(std::fs::read(worn.join("raw.bin")).unwrap(), before);
    // Nothing else appeared in the folder either.
    let mut names: Vec<String> = std::fs::read_dir(&worn)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "clock.jsonl",
            "markers.jsonl",
            "meta.json",
            "raw.bin",
            "recording.bdf"
        ]
    );
}

/// The link `next` gives; panics on anything else.
fn link(source: &mut Source) -> open_eno_app::source::Link {
    match source.next() {
        Next::Link(link) => link,
        Next::Wait(why) => panic!("expected a link, got a wait: {why}"),
        Next::Finished => panic!("expected a link, got the end"),
    }
}

#[test]
fn parts_follow_each_other_after_the_gap() {
    let dir = TempDir::new("source-parts");
    let worn = worn_dir(&dir);
    let spec = ReplaySpec {
        parts: vec![worn.clone(), worn.clone()],
        speed: 50.0,
        gap_s: 10.0,
        as_link: true,
    };
    let mut source = Source::replay(spec).unwrap();
    assert_eq!(source.kind(), "replay");
    assert!(source.may_save());
    assert_eq!(source.name(), "worn");

    let first = link(&mut source);
    assert_eq!(first.gap_s, None);
    assert!(first.began_unix > 1.7e9);
    let (rows, last) = drain(&first.headset);
    assert_eq!(rows.len(), 9996);
    assert_recording_ended(last);

    // The gap of 10 s at speed 50 is 0.2 s of wall time, counted from the first call after
    // the link ended.
    let asked = Instant::now();
    let second = loop {
        match source.next() {
            Next::Wait(why) => {
                assert_eq!(why, "Waiting for the signal to come back.");
                std::thread::sleep(Duration::from_millis(5));
            }
            Next::Link(link) => break link,
            Next::Finished => panic!("the source ended before its second part"),
        }
    };
    let waited = asked.elapsed().as_secs_f64();
    assert!(waited >= 0.15, "waited only {waited} s");
    assert!(waited < 2.0, "waited {waited} s");
    assert_eq!(second.gap_s, Some(10.0));
    assert!(second.began_unix >= first.began_unix);
    let (rows, last) = drain(&second.headset);
    assert_eq!(rows.len(), 9996);
    assert_recording_ended(last);
    assert!(matches!(source.next(), Next::Finished));
    assert!(matches!(source.next(), Next::Finished));

    let mut again = source.again();
    let first = link(&mut again);
    assert_eq!(first.gap_s, None);
    let (rows, _) = drain(&first.headset);
    assert_eq!(rows.len(), 9996);
}

fn spec_of(parts: Vec<std::path::PathBuf>) -> ReplaySpec {
    ReplaySpec {
        parts,
        speed: 50.0,
        gap_s: 0.0,
        as_link: false,
    }
}

#[test]
fn a_folder_that_is_no_recording_is_refused() {
    let dir = TempDir::new("source-refused");
    let empty = dir.join("an-empty-folder");
    std::fs::create_dir_all(&empty).unwrap();
    let only_raw = dir.join("only-raw");
    std::fs::create_dir_all(&only_raw).unwrap();
    std::fs::write(only_raw.join("raw.bin"), fixture("start_6s.bin")).unwrap();
    let whole = dir.to_str().unwrap().to_string();
    for (folder, name) in [(&empty, "an-empty-folder"), (&only_raw, "only-raw")] {
        let why = Source::replay(spec_of(vec![folder.clone()])).err().unwrap();
        assert!(why.contains(name), "{why}");
        assert!(!why.contains(&whole), "{why}");
        assert!(!why.contains('/'), "{why}");
        assert!(why.ends_with('.'), "{why}");
        let why = ReplayTransport::open(folder, 1.0).err().unwrap();
        assert!(why.contains(name) && !why.contains('/'), "{why}");
    }
    // What else a source refuses, each with a sentence.
    let worn = worn_dir(&dir);
    assert!(Source::replay(spec_of(Vec::new())).is_err());
    for speed in [0.5, 100.5, f64::NAN] {
        let spec = ReplaySpec {
            speed,
            ..spec_of(vec![worn.clone()])
        };
        assert!(Source::replay(spec).is_err(), "speed {speed}");
    }
    let spec = ReplaySpec {
        gap_s: -1.0,
        ..spec_of(vec![worn.clone()])
    };
    assert!(Source::replay(spec).is_err());
    let source = Source::replay(spec_of(vec![worn])).unwrap();
    assert!(!source.may_save());
}

#[test]
fn every_error_has_a_sentence() {
    let x = || "x".to_string();
    let cases = [
        (
            Error::NoHeadset,
            "No paired enophone was found. Pair the headset in System Settings, Bluetooth, then try again.",
        ),
        (
            Error::SeveralHeadsets(vec!["A".into(), "B".into()]),
            "2 enophones are paired. Choose one.",
        ),
        (
            Error::NotReady(x()),
            "The headset is in pairing mode. Switch it off, switch it on normally and connect again.",
        ),
        (Error::OpenError(x()), "The headset could not be opened: x."),
        (
            Error::NoData,
            "The headset was opened but sent nothing for 5 seconds. Switch it off and on, then connect again.",
        ),
        (
            Error::Disconnected(x()),
            "The connection to the headset was lost: x.",
        ),
        (Error::Closed(x()), "x."),
    ];
    for (error, sentence) in cases {
        assert_eq!(say(&error), sentence);
        assert!(!say(&error).contains("Error"));
    }
}
