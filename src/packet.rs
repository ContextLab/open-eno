//! Bytes in, samples out: finds packet boundaries in the enophone byte stream,
//! checks the header and tags, reads the counter and the four samples,
//! converts to microvolts, and reports lost samples from counter gaps.
//! No I/O.

/// Length of one packet in bytes.
pub const PACKET_LEN: usize = 20;
/// Samples per second.
pub const SAMPLE_RATE: f64 = 250.0;
/// Channel names in packet order.
pub const CHANNELS: [&str; 4] = ["A2", "A1", "C4", "C3"];
/// Microvolts per raw count: counts x 5 / 2^23 / 100 x 10^6.
pub const MICROVOLTS_PER_COUNT: f64 = 5.0 / 8388608.0 / 100.0 * 1e6;

/// Whole packets held back at the start of a joined stream before the decoder
/// concludes that no start-up packets are coming.
const HOLD_PACKETS: usize = 250;

const TAGS_ORDINARY: [u8; 4] = [0x10, 0x11, 0x12, 0x13];
const TAGS_START_UP: [u8; 4] = [0x50, 0x51, 0x52, 0x53];

/// Whether a packet is ordinary data or one of the marked packets sent at the
/// start of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    Ordinary,
    StartUp,
}

/// One decoded 20-byte packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packet {
    pub counter: u16,
    pub counts: [i32; 4],
    pub kind: PacketKind,
}

/// Decode one packet. Returns `None` unless the header is `bS` and the four
/// tag bytes are exactly 0x10..0x13 (ordinary) or 0x50..0x53 (start-up).
pub fn parse_packet(bytes: &[u8; PACKET_LEN]) -> Option<Packet> {
    if bytes[0] != 0x62 || bytes[1] != 0x53 {
        return None;
    }
    let mut tags = [0u8; 4];
    let mut counts = [0i32; 4];
    for i in 0..4 {
        let w = 4 + 4 * i;
        counts[i] = (i32::from_be_bytes([bytes[w], bytes[w + 1], bytes[w + 2], 0])) >> 8;
        tags[i] = bytes[w + 3];
    }
    let kind = if tags == TAGS_ORDINARY {
        PacketKind::Ordinary
    } else if tags == TAGS_START_UP {
        PacketKind::StartUp
    } else {
        return None;
    };
    Some(Packet {
        counter: u16::from_be_bytes([bytes[2], bytes[3]]),
        counts,
        kind,
    })
}

/// Samples lost between two consecutive accepted packets: 0 when
/// `next == prev + 1` modulo 65,536.
pub fn counter_gap(prev: u16, next: u16) -> u64 {
    u64::from(next.wrapping_sub(prev).wrapping_sub(1))
}

/// One sample, in microvolts. `index` counts lost samples too.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub index: u64,
    pub counter: u16,
    pub microvolts: [f64; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Sample(Sample),
    /// `count` samples starting at `at_index` never arrived.
    Lost {
        at_index: u64,
        count: u64,
    },
}

enum State {
    /// Before sample 0: ordinary packets held back; `in_run` once a start-up
    /// packet has been seen.
    Holding {
        held: Vec<Packet>,
        in_run: bool,
    },
    Running,
}

/// Incremental decoder: push bytes as they arrive, get events back. The
/// events do not depend on how the bytes are split between calls.
pub struct Decoder {
    buf: Vec<u8>,
    state: State,
    accepted_any: bool,
    in_error: bool,
    last_counter: Option<u16>,
    next_index: u64,
    lost: u64,
    framing_errors: u64,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Decoder {
            buf: Vec::new(),
            state: State::Holding {
                held: Vec::new(),
                in_run: false,
            },
            accepted_any: false,
            in_error: false,
            last_counter: None,
            next_index: 0,
            lost: 0,
            framing_errors: 0,
        }
    }

    /// Feed bytes; returns the events they complete.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Event> {
        self.buf.extend_from_slice(bytes);
        let mut events = Vec::new();
        let mut pos = 0;
        loop {
            let rest = &self.buf[pos..];
            if rest.is_empty() {
                break;
            }
            let header_ok = rest[0] == 0x62 && (rest.len() < 2 || rest[1] == 0x53);
            if header_ok {
                if rest.len() < PACKET_LEN {
                    break;
                }
                let window: [u8; PACKET_LEN] = rest[..PACKET_LEN].try_into().unwrap();
                if let Some(p) = parse_packet(&window) {
                    if !matches!((&self.state, p.kind), (State::Running, PacketKind::StartUp)) {
                        self.accepted_any = true;
                        self.in_error = false;
                        self.accept(p, &mut events);
                        pos += PACKET_LEN;
                        continue;
                    }
                }
            }
            // Refused window: skip one byte and look for the next header.
            if self.accepted_any && !self.in_error {
                self.framing_errors += 1;
                self.in_error = true;
            }
            pos += 1;
        }
        self.buf.drain(..pos);
        events
    }

    fn accept(&mut self, p: Packet, events: &mut Vec<Event>) {
        match &mut self.state {
            State::Running => self.emit(p, events),
            State::Holding { held, in_run } => match p.kind {
                PacketKind::StartUp => {
                    held.clear();
                    *in_run = true;
                }
                PacketKind::Ordinary if *in_run => {
                    self.state = State::Running;
                    self.emit(p, events);
                }
                PacketKind::Ordinary => {
                    held.push(p);
                    if held.len() == HOLD_PACKETS {
                        let held = std::mem::take(held);
                        self.state = State::Running;
                        for q in held {
                            self.emit(q, events);
                        }
                    }
                }
            },
        }
    }

    fn emit(&mut self, p: Packet, events: &mut Vec<Event>) {
        if let Some(prev) = self.last_counter {
            let gap = counter_gap(prev, p.counter);
            if gap > 0 {
                events.push(Event::Lost {
                    at_index: self.next_index,
                    count: gap,
                });
                self.next_index += gap;
                self.lost += gap;
            }
        }
        self.last_counter = Some(p.counter);
        events.push(Event::Sample(Sample {
            index: self.next_index,
            counter: p.counter,
            microvolts: p.counts.map(|c| f64::from(c) * MICROVOLTS_PER_COUNT),
        }));
        self.next_index += 1;
    }

    /// Refused windows after the first accepted packet; one per damaged stretch.
    pub fn framing_errors(&self) -> u64 {
        self.framing_errors
    }

    /// Index the next sample will get (samples emitted plus samples lost).
    pub fn samples(&self) -> u64 {
        self.next_index
    }

    /// Total samples reported lost.
    pub fn lost(&self) -> u64 {
        self.lost
    }
}
