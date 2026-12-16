//! Groups decoded samples into chunks with host timestamps.

use crate::packet::{Decoder, Event};
use crate::timing::ClockModel;

/// A run of consecutive received samples, in microvolts.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    /// Number of chunks made before this one.
    pub index: u64,
    /// Sample index of row 0.
    pub first_sample: u64,
    /// Host Unix time of row 0, from the clock model.
    pub time: f64,
    /// Samples lost immediately before the first row or inside the chunk.
    pub lost: u64,
    pub data: Vec<[f64; 4]>,
}

/// Decodes bytes and cuts the samples into chunks.
pub struct Chunker {
    decoder: Decoder,
    clock: ClockModel,
    samples_per_chunk: usize,
    made: u64,
    first_sample: u64,
    lost: u64,
    last_time: f64,
    /// Host time of the last read, for the samples `finish` releases.
    last_received: f64,
    rows: Vec<[f64; 4]>,
}

impl Chunker {
    pub fn new(samples_per_chunk: usize) -> Self {
        assert!(samples_per_chunk > 0, "samples_per_chunk must be positive");
        Self {
            decoder: Decoder::new(),
            clock: ClockModel::new(),
            samples_per_chunk,
            made: 0,
            first_sample: 0,
            lost: 0,
            last_time: f64::NEG_INFINITY,
            last_received: f64::NAN,
            rows: Vec::new(),
        }
    }

    /// Feed bytes read from the device at host time `received_at`. Returns
    /// the chunks completed by them.
    pub fn push(&mut self, bytes: &[u8], received_at: f64) -> Vec<Chunk> {
        self.last_received = received_at;
        let events = self.decoder.push(bytes);
        self.take(events, received_at)
    }

    fn take(&mut self, events: Vec<Event>, received_at: f64) -> Vec<Chunk> {
        // Observe every sample of the read before stamping any chunk: the
        // newest sample waited least, so it places the others.
        for event in &events {
            if let Event::Sample(s) = event {
                self.clock.observe(s.index, received_at);
            }
        }
        let mut done = Vec::new();
        for event in events {
            match event {
                Event::Lost { count, .. } => self.lost += count,
                Event::Sample(s) => {
                    if self.rows.is_empty() {
                        self.first_sample = s.index;
                    }
                    self.rows.push(s.microvolts);
                    if self.rows.len() == self.samples_per_chunk {
                        done.push(self.cut());
                    }
                }
            }
        }
        done
    }

    /// Index the next sample will get (samples decoded plus samples lost),
    /// including rows not yet cut into a chunk.
    pub fn samples(&self) -> u64 {
        self.decoder.samples()
    }

    /// True until the decoder has emitted sample 0 (see
    /// [`Decoder::before_first_sample`]).
    pub fn before_first_sample(&self) -> bool {
        self.decoder.before_first_sample()
    }

    /// The input has ended: the samples the decoder still held back (see
    /// [`Decoder::finish`]) cut into chunks, then the partial last chunk if
    /// any rows are waiting. Empty if there is nothing left.
    pub fn finish(&mut self) -> Vec<Chunk> {
        let events = self.decoder.finish();
        let mut done = self.take(events, self.last_received);
        if !self.rows.is_empty() {
            done.push(self.cut());
        }
        done
    }

    fn cut(&mut self) -> Chunk {
        // Never earlier than the previous chunk, even if the offset moved down.
        let time = self.clock.time_of(self.first_sample).max(self.last_time);
        self.last_time = time;
        let chunk = Chunk {
            index: self.made,
            first_sample: self.first_sample,
            time,
            lost: self.lost,
            data: std::mem::take(&mut self.rows),
        };
        self.made += 1;
        self.lost = 0;
        chunk
    }
}
