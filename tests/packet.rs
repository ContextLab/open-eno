mod common;

use common::{damaged_capture, fixture, PushAll};
use open_eno::packet::{
    counter_gap, parse_packet, Decoder, Event, PacketKind, Sample, MICROVOLTS_PER_COUNT,
};

const HEAD: [u8; 20] = [
    0x62, 0x53, 0x9c, 0x91, 0x00, 0x00, 0xc5, 0x10, 0x00, 0x50, 0x48, 0x11, 0x00, 0x00, 0xc2, 0x12,
    0x00, 0x00, 0xbc, 0x13,
];

fn samples_of(events: &[Event]) -> Vec<&Sample> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s),
            Event::Lost { .. } => None,
        })
        .collect()
}

fn lost_of(events: &[Event]) -> Vec<(u64, u64)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Lost { at_index, count } => Some((*at_index, *count)),
            Event::Sample(_) => None,
        })
        .collect()
}

#[test]
fn parses_a_real_packet() {
    let p = parse_packet(&HEAD).unwrap();
    assert_eq!(p.counter, 40081);
    assert_eq!(p.counts, [197, 20552, 194, 188]);
    assert!(matches!(p.kind, PacketKind::Ordinary));
}

#[test]
fn negative_counts_are_sign_extended() {
    // ff ff 28 -> -216, ff fb 01 -> -1279
    let mut b = HEAD;
    b[4..7].copy_from_slice(&[0xff, 0xff, 0x28]);
    b[12..15].copy_from_slice(&[0xff, 0xfb, 0x01]);
    assert_eq!(parse_packet(&b).unwrap().counts, [-216, 20552, -1279, 188]);
}

#[test]
fn wrong_header_or_tags_are_refused() {
    let mut bad_header = HEAD;
    bad_header[0] = 0x63;
    assert!(parse_packet(&bad_header).is_none());

    let mut bad_second_header = HEAD;
    bad_second_header[1] = 0x54;
    assert!(parse_packet(&bad_second_header).is_none());

    let mut bad_tag = HEAD;
    bad_tag[7] = 0x14;
    assert!(parse_packet(&bad_tag).is_none());

    let mut mixed_tags = HEAD;
    mixed_tags[7] = 0x10;
    mixed_tags[11] = 0x11;
    mixed_tags[15] = 0x12;
    mixed_tags[19] = 0x53;
    assert!(parse_packet(&mixed_tags).is_none());
}

#[test]
fn microvolt_scale() {
    assert!((197.0 * MICROVOLTS_PER_COUNT - 1.174211502).abs() < 1e-9);
}

#[test]
fn counter_gap_values() {
    assert_eq!(counter_gap(5, 6), 0);
    assert_eq!(counter_gap(65535, 0), 0);
    assert_eq!(counter_gap(5, 8), 2);
    assert_eq!(counter_gap(65534, 1), 2);
}

#[test]
fn start_fixture() {
    // 1416 whole packets: 2 stale, 5 start-up (counters 0..=4), 1409 ordinary from counter 5
    let mut d = Decoder::new();
    let ev = d.push_all(fixture("start_6s.bin"));
    let s = samples_of(&ev);
    assert_eq!(s.len(), 1409);
    assert_eq!(s[0].index, 0);
    assert_eq!(s[0].counter, 5);
    assert_eq!(s[s.len() - 1].index, 1408);
    assert!(lost_of(&ev).is_empty());
    assert_eq!(d.framing_errors(), 0);
    assert_eq!(d.samples(), 1409);
}

#[test]
fn joined_midstream() {
    // first 'bS' at byte 7
    let mut d = Decoder::new();
    let ev = d.push_all(fixture("worn_cues_40s.bin"));
    let s = samples_of(&ev);
    assert_eq!(s.len(), 9996);
    assert_eq!(s[0].counter, 410);
    for (i, x) in s.iter().enumerate() {
        assert_eq!(x.index, i as u64);
    }
    assert_eq!(s[9995].index, 9995);
    assert!(lost_of(&ev).is_empty());
    assert_eq!(d.framing_errors(), 0);
}

#[test]
fn split_invariance() {
    let bytes = fixture("worn_cues_40s.bin");
    let whole = Decoder::new().push_all(bytes.clone());
    for size in [1usize, 7, 4096] {
        let mut d = Decoder::new();
        let mut ev = Vec::new();
        for piece in bytes.chunks(size) {
            ev.extend(d.push(piece));
        }
        assert_eq!(ev, whole, "pieces of {size} bytes");
    }
    assert_eq!(samples_of(&whole).len(), 9996);
}

#[test]
fn removed_bytes_are_reported_as_loss() {
    let damaged = damaged_capture();
    let mut d = Decoder::new();
    let ev = d.push_all(damaged);
    assert_eq!(lost_of(&ev), vec![(1000, 3), (5000, 2)]);
    assert_eq!(d.samples(), 9996);
    assert_eq!(d.lost(), 5);
    assert!(d.framing_errors() >= 1);
}

#[test]
fn wrap_in_real_capture() {
    // desk_6min.bin: 375 s, 93,627 whole packets. The counter wraps from
    // 65535 to 0 once, after the restart to 0 at the stream's start.
    let bytes = fixture("desk_6min.bin");
    assert_eq!(bytes.len(), 1_872_561);

    // Find the wrap in the raw bytes: a whole packet with counter 65535
    // directly followed by a whole packet with counter 0, after the stream's
    // start (the first counter-0 packet is the restart at the start).
    let packet_at = |at: usize| {
        let chunk: &[u8; 20] = bytes[at..at + 20].try_into().unwrap();
        parse_packet(chunk)
    };
    let first_zero = (0..bytes.len() - 20)
        .find(|&i| packet_at(i).is_some_and(|p| p.counter == 0))
        .expect("no packet with counter 0");
    let wraps: Vec<usize> = (first_zero + 1..bytes.len() - 40)
        .filter(|&i| {
            matches!(
                (packet_at(i), packet_at(i + 20)),
                (Some(a), Some(b)) if a.counter == 65535 && b.counter == 0
            )
        })
        .collect();
    assert_eq!(wraps.len(), 1, "wrap offsets: {wraps:?}");

    let mut d = Decoder::new();
    let ev = d.push_all(bytes);
    assert!(lost_of(&ev).is_empty());
    assert_eq!(d.lost(), 0);
    assert_eq!(d.samples(), 93_620);
    assert_eq!(d.framing_errors(), 0);
}
