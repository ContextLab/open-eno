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

/// Events (with `finish`) and the three counters of a decoder fed `bytes`
/// in pieces of `size` bytes.
fn decode_in_pieces(bytes: &[u8], size: usize) -> (Vec<Event>, (u64, u64, u64)) {
    let mut d = Decoder::new();
    let mut ev = Vec::new();
    for piece in bytes.chunks(size) {
        ev.extend(d.push(piece));
    }
    ev.extend(d.finish());
    (ev, (d.samples(), d.lost(), d.framing_errors()))
}

fn microvolts_of(events: &[Event]) -> Vec<[f64; 4]> {
    samples_of(events).iter().map(|s| s.microvolts).collect()
}

#[test]
fn split_invariance() {
    // A clean capture joined mid-stream, a damaged one (lost samples and
    // framing errors), and one with start-up packets.
    for (name, bytes) in [
        ("worn_cues_40s.bin", fixture("worn_cues_40s.bin")),
        ("damaged capture", damaged_capture()),
        ("start_6s.bin", fixture("start_6s.bin")),
    ] {
        let (whole, counters) = decode_in_pieces(&bytes, bytes.len());
        for size in [1usize, 7, 4096] {
            let (ev, c) = decode_in_pieces(&bytes, size);
            assert_eq!(ev, whole, "{name}: events, pieces of {size} bytes");
            assert_eq!(
                microvolts_of(&ev),
                microvolts_of(&whole),
                "{name}: microvolts, pieces of {size} bytes"
            );
            assert_eq!(
                c, counters,
                "{name}: (samples, lost, framing_errors), pieces of {size} bytes"
            );
        }
        match name {
            "worn_cues_40s.bin" => assert_eq!(counters, (9996, 0, 0)),
            "damaged capture" => {
                assert_eq!((counters.0, counters.1), (9996, 5));
                assert!(counters.2 >= 1);
            }
            _ => assert_eq!(counters, (1409, 0, 0)),
        }
    }
}

/// Start offsets of the whole packets the decoder's framing finds: a window
/// that parses is a packet, otherwise the search moves on by one byte.
fn packet_starts(bytes: &[u8]) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 20 <= bytes.len() {
        let window: &[u8; 20] = bytes[i..i + 20].try_into().unwrap();
        if parse_packet(window).is_some() {
            starts.push(i);
            i += 20;
        } else {
            i += 1;
        }
    }
    starts
}

#[test]
fn bs_inside_sample_data_is_never_taken_as_a_header() {
    // Every `62 53` that lies inside a whole packet of a real capture (in the
    // counter or the sample bytes, not at the packet's start). A decoder
    // started one byte before it must skip it while searching, join at the
    // next packet, and give exactly what a decoder started at that packet
    // gives: no framing error, no loss, consecutive counters.
    let mut cases = 0;
    for name in ["start_6s.bin", "worn_cues_40s.bin", "desk_6min.bin"] {
        let bytes = fixture(name);
        let starts = packet_starts(&bytes);
        for w in starts.windows(2) {
            let (j, next) = (w[0], w[1]);
            for e in j + 1..j + 19 {
                if bytes[e] != 0x62 || bytes[e + 1] != 0x53 {
                    continue;
                }
                cases += 1;
                // 600 packets after the next start: past the 250-packet
                // hold-back, and the end of the input is reached by `finish`.
                let end = (next + 600 * 20).min(bytes.len());
                let aligned = &bytes[next..end];
                let (expected, expected_counters) = decode_in_pieces(aligned, aligned.len());
                let searching = &bytes[e - 1..end];
                for size in [searching.len(), 1, 7] {
                    let (ev, counters) = decode_in_pieces(searching, size);
                    let at = format!("{name}: `62 53` at byte {e}, pieces of {size}");
                    assert_eq!(ev, expected, "{at}");
                    assert_eq!(counters, expected_counters, "{at}");
                    assert!(lost_of(&ev).is_empty(), "{at}");
                    assert_eq!(counters.1, 0, "{at}");
                    assert_eq!(counters.2, 0, "{at}");
                    let s = samples_of(&ev);
                    assert!(!s.is_empty(), "{at}");
                    for pair in s.windows(2) {
                        assert_eq!(pair[1].counter, pair[0].counter.wrapping_add(1), "{at}");
                    }
                }
            }
        }
    }
    // 1 in start_6s.bin (byte 133) and 6 in desk_6min.bin. (The `62 53` at
    // byte 1,872,548 of desk_6min.bin is the header of the cut-short last
    // packet, not sample data.)
    assert!(cases >= 1, "no embedded `62 53` found");
    assert_eq!(cases, 7);
}

/// Byte offset of packet `n` of `worn_cues_40s.bin` (packet n is sample n).
fn worn_at(n: usize) -> usize {
    7 + 20 * n
}

#[test]
fn held_packets_count_in_samples_and_finish_releases_them() {
    let bytes = fixture("worn_cues_40s.bin");
    let reference = Decoder::new().push_all(bytes.clone());
    let reference = samples_of(&reference);
    // Joined inside packet 3000: 100 whole packets follow, fewer than the
    // 250 the decoder holds back.
    let joined = &bytes[worn_at(3000) + 5..worn_at(3101)];
    let mut d = Decoder::new();
    let mut held = Vec::new();
    for (k, piece) in joined.chunks(20).enumerate() {
        held.extend(d.push(piece));
        // Whole packets seen so far: the position a marker would get.
        let whole = (20 * (k + 1)).saturating_sub(15) / 20;
        assert_eq!(d.samples(), whole as u64, "after {} bytes", 20 * (k + 1));
    }
    assert!(held.is_empty(), "nothing is emitted while holding");
    assert!(d.before_first_sample());
    assert_eq!(d.samples(), 100);
    let released = d.finish();
    assert!(!d.before_first_sample());
    let s = samples_of(&released);
    assert_eq!(s.len(), 100);
    for (i, x) in s.iter().enumerate() {
        assert_eq!(x.index, i as u64);
        assert_eq!(x.counter, reference[3001 + i].counter);
        assert_eq!(x.microvolts, reference[3001 + i].microvolts);
    }
    assert!(lost_of(&released).is_empty());
    assert_eq!(d.samples(), 100);
    assert_eq!(d.lost(), 0);
    assert_eq!(d.framing_errors(), 0);
    assert!(d.finish().is_empty(), "a second finish releases nothing");
}

#[test]
fn held_packets_with_a_counter_gap_count_the_lost_samples() {
    // Packets 990..=999 and 1003..=1009 of a joined stream: 17 packets over
    // 20 positions.
    let bytes = fixture("worn_cues_40s.bin");
    let mut input = bytes[worn_at(990)..worn_at(1000)].to_vec();
    input.extend_from_slice(&bytes[worn_at(1003)..worn_at(1010)]);
    let mut d = Decoder::new();
    assert!(d.push(&input).is_empty());
    assert_eq!(d.samples(), 20);
    let ev = d.finish();
    assert_eq!(samples_of(&ev).len(), 17);
    assert_eq!(lost_of(&ev), vec![(10, 3)]);
    assert_eq!((d.samples(), d.lost()), (20, 3));
}

#[test]
fn finish_after_a_resolved_start_releases_nothing() {
    let mut d = Decoder::new();
    let ev = d.push_all(fixture("start_6s.bin"));
    assert_eq!(samples_of(&ev).len(), 1409);
    assert!(d.finish().is_empty());
    assert_eq!(d.samples(), 1409);
}

#[test]
fn damage_between_held_packets_is_counted_once_they_are_samples() {
    // Joined at packet 100; 30 bytes removed inside packet 150; input ends
    // before the hold-back resolves.
    let bytes = fixture("worn_cues_40s.bin");
    let mut input = bytes[worn_at(100)..worn_at(150) + 4].to_vec();
    input.extend_from_slice(&bytes[worn_at(150) + 4 + 30..worn_at(200)]);
    let mut d = Decoder::new();
    assert!(d.push(&input).is_empty());
    let ev = d.finish();
    assert_eq!(lost_of(&ev), vec![(50, 2)]);
    assert_eq!(samples_of(&ev).len(), 98);
    assert_eq!(d.framing_errors(), 1);
}

#[test]
fn a_stale_packet_cut_short_before_the_restart_is_not_a_framing_error() {
    // restart_cut_packet_5s.bin: the echoed start byte, one whole stale
    // packet (counter 0x045F), a stale packet cut short after 10 bytes, then
    // the start-up packets from counter 0.
    let bytes = fixture("restart_cut_packet_5s.bin");
    assert_eq!(bytes.len(), 22_112);
    assert_eq!(bytes[0], 0xAA);
    assert_eq!(&bytes[1..5], &[0x62, 0x53, 0x04, 0x5F]);
    assert_eq!(&bytes[21..25], &[0x62, 0x53, 0x04, 0x60]);
    assert_eq!(&bytes[31..35], &[0x62, 0x53, 0x00, 0x00]);
    assert!(matches!(
        parse_packet(bytes[31..51].try_into().unwrap()).map(|p| p.kind),
        Some(PacketKind::StartUp)
    ));
    for size in [bytes.len(), 1, 7] {
        let (ev, (samples, lost, framing_errors)) = decode_in_pieces(&bytes, size);
        assert_eq!(samples_of(&ev).len(), 1099, "pieces of {size}");
        assert_eq!(samples, 1099);
        assert_eq!(lost, 0);
        assert_eq!(framing_errors, 0, "pieces of {size}");
        assert_eq!(samples_of(&ev)[0].index, 0);
    }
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
