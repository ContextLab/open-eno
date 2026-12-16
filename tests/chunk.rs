mod common;

use common::{damaged_capture, fixture, PushAll};
use open_eno::chunk::{Chunk, Chunker};
use open_eno::packet::{Decoder, Event};

fn run(bytes: &[u8]) -> Vec<Chunk> {
    let mut chunker = Chunker::new(25);
    let mut chunks = Vec::new();
    for (k, part) in bytes.chunks(400).enumerate() {
        chunks.extend(chunker.push(part, 1.0e9 + 0.08 * (k + 1) as f64));
    }
    chunks.extend(chunker.finish());
    chunks
}

#[test]
fn clean_capture_gives_399_full_chunks_and_a_partial() {
    let bytes = fixture("worn_cues_40s.bin");
    let chunks = run(&bytes);
    assert_eq!(chunks.len(), 400);
    assert_eq!(chunks[399].data.len(), 21);
    for (k, c) in chunks.iter().enumerate() {
        assert_eq!(c.index, k as u64);
        assert_eq!(c.first_sample, 25 * k as u64);
        assert_eq!(c.lost, 0);
        if k < 399 {
            assert_eq!(c.data.len(), 25);
        }
    }
    let rows: Vec<[f64; 4]> = chunks.iter().flat_map(|c| c.data.clone()).collect();
    let expected: Vec<[f64; 4]> = Decoder::new()
        .push_all(bytes)
        .into_iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.microvolts),
            Event::Lost { .. } => None,
        })
        .collect();
    assert_eq!(rows.len(), 9996);
    assert_eq!(rows, expected);
}

#[test]
fn chunk_times_follow_the_sample_rate() {
    let chunks = run(&fixture("worn_cues_40s.bin"));
    for pair in chunks[20..399].windows(2) {
        let step = pair[1].time - pair[0].time;
        assert!((step - 0.1).abs() < 0.011, "step {step}");
    }
}

#[test]
fn removed_bytes_are_counted_in_lost() {
    let chunks = run(&damaged_capture());
    assert_eq!(chunks.iter().map(|c| c.lost).sum::<u64>(), 5);
    assert_eq!(chunks.iter().map(|c| c.data.len()).sum::<usize>(), 9991);
}

#[test]
fn chunk_times_never_decrease_when_the_offset_moves_down() {
    // The first 50 pushes arrive 0.3 s late, then the link catches up, so
    // the clock model's offset moves down by 0.3 s.
    let bytes = fixture("worn_cues_40s.bin");
    let mut chunker = Chunker::new(25);
    let mut chunks = Vec::new();
    for (k, part) in bytes.chunks(400).enumerate() {
        let late = if k < 50 { 0.3 } else { 0.0 };
        chunks.extend(chunker.push(part, 1.0e9 + 0.08 * (k + 1) as f64 + late));
    }
    chunks.extend(chunker.finish());
    assert_eq!(chunks.len(), 400);
    for pair in chunks.windows(2) {
        assert!(
            pair[1].time >= pair[0].time,
            "chunk {} time {} < previous {}",
            pair[1].index,
            pair[1].time,
            pair[0].time
        );
    }
    // The catch-up really happened: unclamped, the last time would be
    // earlier than the late start implies.
    assert!(chunks[399].time > chunks[0].time);
}

#[test]
fn a_joined_stream_shorter_than_the_hold_back_is_chunked_by_finish() {
    // 100 whole packets of a stream joined part-way: the decoder still holds
    // them when the input ends.
    let bytes = fixture("worn_cues_40s.bin");
    let input = &bytes[7 + 20 * 3000 + 5..7 + 20 * 3101];
    let mut chunker = Chunker::new(25);
    let mut chunks = Vec::new();
    for (k, part) in input.chunks(400).enumerate() {
        chunks.extend(chunker.push(part, 1.0e9 + 0.08 * (k + 1) as f64));
    }
    assert!(chunks.is_empty());
    assert_eq!(chunker.samples(), 100);
    chunks.extend(chunker.finish());
    assert_eq!(chunks.len(), 4);
    for (k, c) in chunks.iter().enumerate() {
        assert_eq!(c.index, k as u64);
        assert_eq!(c.first_sample, 25 * k as u64);
        assert_eq!(c.data.len(), 25);
        assert!(c.time.is_finite());
    }
    assert!(chunker.finish().is_empty());
}
