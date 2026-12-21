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
    /// packet has been seen. `errors` counts the damaged stretches seen while
    /// holding: they become framing errors only if the held packets become
    /// samples.
    Holding {
        held: Vec<Packet>,
        in_run: bool,
        errors: u64,
    },
    Running,
}

/// Incremental decoder: push bytes as they arrive, get events back, and call
/// [`Decoder::finish`] when the input ends. The events do not depend on how
/// the bytes are split between calls.
///
/// Start rule: a start-up packet (tags 0x50..0x53) clears whatever came
/// before it, and the first ordinary packet after the start-up packets is
/// sample 0. A stream joined part-way has no start-up packets: the decoder
/// holds back up to 250 ordinary packets (1 second) in case start-up packets
/// follow, then releases them as samples 0, 1, ... If the input ends first,
/// [`Decoder::finish`] releases them the same way.
///
/// Framing errors are counted from sample 0 on: damage before sample 0 (such
/// as a stale packet cut short just before the stream restarts) is not
/// counted.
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
                errors: 0,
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
                match &mut self.state {
                    State::Running => self.framing_errors += 1,
                    State::Holding { errors, .. } => *errors += 1,
                }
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
            State::Holding {
                held,
                in_run,
                errors,
            } => match p.kind {
                // Everything before the start-up packets is discarded, damage
                // included.
                PacketKind::StartUp => {
                    held.clear();
                    *in_run = true;
                    *errors = 0;
                }
                PacketKind::Ordinary if *in_run => {
                    self.state = State::Running;
                    self.emit(p, events);
                }
                PacketKind::Ordinary => {
                    held.push(p);
                    if held.len() == HOLD_PACKETS {
                        self.release(events);
                    }
                }
            },
        }
    }

    /// Emit the held packets as samples 0, 1, ... and start running; the
    /// damage seen among them counts as framing errors.
    fn release(&mut self, events: &mut Vec<Event>) {
        let previous = std::mem::replace(&mut self.state, State::Running);
        if let State::Holding { held, errors, .. } = previous {
            self.framing_errors += errors;
            for q in held {
                self.emit(q, events);
            }
        }
    }

    /// The input has ended: release the packets still held back (a stream
    /// joined part-way that ended within its first 250 packets) as samples,
    /// as the hold-back would have. Bytes of a packet cut short are dropped.
    /// Returns the events released; empty if nothing was held. The decoder
    /// can take more bytes afterwards; they continue the stream.
    pub fn finish(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        match &self.state {
            State::Holding {
                held,
                in_run: false,
                ..
            } if !held.is_empty() => self.release(&mut events),
            _ => {}
        }
        events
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

    /// Damaged stretches (refused windows, one per stretch) from sample 0 on;
    /// damage before sample 0 is not counted (see [`Decoder`]).
    pub fn framing_errors(&self) -> u64 {
        self.framing_errors
    }

    /// Index the next sample will get: samples emitted plus samples lost,
    /// and, while packets are held back at the start of a stream joined
    /// part-way, the positions those packets will take (they become samples
    /// 0, 1, ... with counter gaps counted as lost). This is the position a
    /// marker placed now belongs at.
    pub fn samples(&self) -> u64 {
        match &self.state {
            State::Holding { held, .. } => match (held.first(), held.last()) {
                (Some(first), Some(last)) => {
                    u64::from(last.counter.wrapping_sub(first.counter)) + 1
                }
                _ => 0,
            },
            State::Running => self.next_index,
        }
    }

    /// True until sample 0 has been emitted: the decoder is still looking for
    /// the start of the stream or holding packets back.
    pub fn before_first_sample(&self) -> bool {
        matches!(self.state, State::Holding { .. })
    }

    /// Total samples reported lost.
    pub fn lost(&self) -> u64 {
        self.lost
    }
}
