# open-eno Library, Stage 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust crate with Python wrappers that decodes, records, replays and exports enophone EEG data from real captured bytes and from a serial port, plus a settled answer on how to connect reliably on macOS.

**Architecture:** One crate, `open-eno` (`cdylib` + `rlib`), with the Python extension module `open_eno._core` behind the `python` feature (PyO3, maturin, uv), the same arrangement as open-cognionics. A pure decoder (`packet`) feeds a reader thread that writes the recording and hands chunks to consumers; transports sit behind one trait. Stage 1 ships the serial transport and investigates the native macOS one (Task 8); native discovery and `connect()` without a port are planned after Task 8 reports.

**Tech Stack:** Rust 2021, `serialport`, `serde`/`serde_json`, PyO3 0.30 + `numpy` crate, maturin, uv, pytest, MNE-Python (BDF read-back), MkDocs Material, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-16-open-eno-library-design.md`. Read it before any task.

**Reference code:** open-cognionics, same owner, MIT, in a local checkout of https://github.com/ContextLab/open-cognionics (`src/record.rs`, `src/replay.rs`, `src/bdf.rs`, `src/timing.rs`, `src/chunk.rs`, `src/python.rs`, `tests/common/pty_device.rs`, `tests/python/`, `pyproject.toml`, `Cargo.toml`, `build.rs`, `mkdocs.yml`). Where a task says "port", start from that file and change what the enophone needs; do not copy what it does not need (configuration reply, impedance, accelerometer, triggers, external channels, battery).

## Global Constraints

- The only byte ever written to the headset is `0xAA`. No code path opens the `CSR GAIA` service or RFCOMM channel 2.
- No mock objects, no stand-in devices. Tests use bytes captured from the real headset (`tests/fixtures/`), real files, real pseudo-terminals. A test that cannot be real fails or is a documented hardware check; it is never skipped silently.
- The library makes no network connection.
- Never commit or push `notes/`, `local/`, anything from the vendor app, or any path containing a user name. Push only the work branch `library`; nothing to `main`.
- Channel order `["A2", "A1", "C4", "C3"]`; sample rate `250.0`; microvolts per count `5.0 / 8388608.0 / 100.0 * 1e6`.
- Packet: 20 bytes; bytes 0-1 `0x62 0x53`; bytes 2-3 big-endian `u16` counter; four words of big-endian signed 24-bit sample + tag byte; ordinary tags exactly `0x10 0x11 0x12 0x13`; start-up tags exactly `0x50 0x51 0x52 0x53`.
- Python >= 3.10. Import name `open_eno`; examples use `import open_eno as eno`.
- Markdown tables use the minimum separator (`|-|-|`). American English spelling.
- Every commit message ends with the two attribution lines the session gives (Co-Authored-By, Claude-Session).
- Before each push: `cargo test --all-features`, `cargo clippy --all-features -- -D warnings`, `cargo fmt --check`, `uv run pytest`, `uv run ruff check .`, and from Task 7 on `uv run --group docs mkdocs build --strict`. If one is fixed, all are run again.

## Review Focus

1. A stream joined part-way, or with junk before the first packet: decoding starts at the first whole packet and reports no loss for the junk (Task 1, `joined_midstream`).
2. The bytes `62 53` occurring inside sample data: never taken as a header unless the tags also fit; output is identical however the input is split into pieces (Task 1, `split_invariance`).
3. The headset switched off or out of range mid-stream: the stream ends with `Disconnected` within 5 seconds, and the recording is closed with `"finished": true` and every byte received (Task 5, `link_drop_closes_recording`).
4. A consumer that reads `stream()` slowly or not at all: the recording still holds every sample; only `Chunk.index` shows the gap (Task 5, `slow_consumer_loses_no_recorded_samples`).
5. A recording longer than 262 seconds, where the 16-bit counter wraps: no loss is reported at the wrap (Task 1 unit test on `counter_gap`; Task 8 records a real capture of at least 6 minutes and adds `wrap_in_real_capture`).

---

### Task 1: Crate scaffold, fixtures, packet decoder

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `src/lib.rs`, `src/packet.rs`, `tests/packet.rs`, `tests/common/mod.rs`
- Create: `tests/fixtures/start_6s.bin` (copy of `local/captures/aa3.bin`, 28,328 bytes), `tests/fixtures/worn_cues_40s.bin` (copy of `local/captures/cues_40s.bin`, 199,936 bytes), `tests/fixtures/README.md`

**Interfaces:**
- Produces (in `open_eno::packet`):
  - `pub const PACKET_LEN: usize = 20; pub const SAMPLE_RATE: f64 = 250.0; pub const CHANNELS: [&str; 4] = ["A2", "A1", "C4", "C3"]; pub const MICROVOLTS_PER_COUNT: f64 = 5.0 / 8388608.0 / 100.0 * 1e6;`
  - `pub enum PacketKind { Ordinary, StartUp }`
  - `pub struct Packet { pub counter: u16, pub counts: [i32; 4], pub kind: PacketKind }`
  - `pub fn parse_packet(bytes: &[u8; 20]) -> Option<Packet>` (None unless header and one of the two exact tag patterns fit)
  - `pub fn counter_gap(prev: u16, next: u16) -> u64` (samples lost between two consecutive accepted packets; 0 when `next == prev + 1` modulo 65,536)
  - `pub struct Sample { pub index: u64, pub counter: u16, pub microvolts: [f64; 4] }` (`index` counts lost samples too)
  - `pub enum Event { Sample(Sample), Lost { at_index: u64, count: u64 } }`
  - `pub struct Decoder`; `Decoder::new() -> Self`; `fn push(&mut self, bytes: &[u8]) -> Vec<Event>`; `fn framing_errors(&self) -> u64`; `fn samples(&self) -> u64` (next index); `fn lost(&self) -> u64`

Start rule the decoder implements (spec section 6): it holds back output until either (a) a run of start-up packets has ended, in which case everything before the end of that run is dropped and the next ordinary packet is sample 0; or (b) 250 whole packets have been accepted with no start-up packet, in which case they are all emitted and the first is sample 0. Start-up packets seen after sample 0 are framing errors. `Lost` is emitted only for gaps after sample 0.

`tests/fixtures/README.md` states for each file: date 2026-12-16, an enophone read over macOS serial port after the start byte, raw bytes as received; `start_6s.bin` begins at the first byte after connect (headset state on or off the head not recorded); `worn_cues_40s.bin` begins 2 seconds after connect and was recorded on the project owner's head during 8-second segments relax, blink, relax, jaw clench, relax; published with the owner's permission.

- [ ] **Step 1: Scaffold.** `Cargo.toml` as in the reference (name `open-eno`, lib name `open_eno`, `crate-type = ["cdylib", "rlib"]`, version `0.0.1`, license MIT, features `serial`, `python` declared now with their optional deps), `.gitignore` (`target/`, `.venv/`, `site/`, `__pycache__/`, `*.so`, `local/`, `notes/`), `src/lib.rs` with `pub mod packet;`. Copy the two fixtures and write the README. Run `cargo build`; expected: builds.
- [ ] **Step 2: Write the failing tests** in `tests/packet.rs`:

```rust
const HEAD: [u8; 20] = [0x62,0x53,0x9c,0x91, 0x00,0x00,0xc5,0x10, 0x00,0x50,0x48,0x11, 0x00,0x00,0xc2,0x12, 0x00,0x00,0xbc,0x13];

#[test] fn parses_a_real_packet() {
    let p = parse_packet(&HEAD).unwrap();
    assert_eq!(p.counter, 40081);
    assert_eq!(p.counts, [197, 20552, 194, 188]);
    assert!(matches!(p.kind, PacketKind::Ordinary));
}
#[test] fn negative_counts_are_sign_extended() {       // ff ff 28 -> -216, ff fb 01 -> -1279
    let mut b = HEAD; b[4..7].copy_from_slice(&[0xff,0xff,0x28]); b[12..15].copy_from_slice(&[0xff,0xfb,0x01]);
    assert_eq!(parse_packet(&b).unwrap().counts, [-216, 20552, -1279, 188]);
}
#[test] fn wrong_header_or_tags_are_refused() {         // b[0]=0x63; b[7]=0x14; tags 0x10,0x11,0x12,0x53 mixed
    /* three asserts, each parse_packet(..).is_none() */
}
#[test] fn microvolt_scale() { assert!((197.0 * MICROVOLTS_PER_COUNT - 1.174211502).abs() < 1e-9); }
#[test] fn counter_gap_values() {
    assert_eq!(counter_gap(5, 6), 0); assert_eq!(counter_gap(65535, 0), 0);
    assert_eq!(counter_gap(5, 8), 2); assert_eq!(counter_gap(65534, 1), 2);
}
#[test] fn start_fixture() {                            // tests/fixtures/start_6s.bin
    // 1416 whole packets: 2 stale, 5 start-up (counters 0..=4), 1409 ordinary from counter 5
    let ev = Decoder::new().push_all(fixture("start_6s.bin"));
    // samples == 1409; first sample index 0 counter 5; last index 1408; no Lost event; framing_errors == 0
}
#[test] fn joined_midstream() {                         // worn_cues_40s.bin: first 'bS' at byte 7
    // samples == 9996; first counter 410; indices 0..=9995 contiguous; no Lost; framing_errors == 0
}
#[test] fn split_invariance() {
    // decode worn_cues_40s.bin pushed whole, in 1-byte pieces, in 7-byte pieces, in 4096-byte pieces:
    // the four event lists are equal
}
#[test] fn removed_bytes_are_reported_as_loss() {
    // take worn_cues_40s.bin, cut out bytes of packets 1000..1003 (3 whole packets) and 30 bytes
    // (1.5 packets) starting inside packet 5000; decode: exactly two Lost events,
    // counts 3 and 2, at_index 1000 and 5000; samples() == 9996; lost() == 5; framing_errors() >= 1
}
```

  `push_all` is a test helper in `tests/common/mod.rs` (`fn fixture(name) -> Vec<u8>` too).
- [ ] **Step 3: Run** `cargo test --test packet`. Expected: fails to compile (names not defined).
- [ ] **Step 4: Implement `src/packet.rs`** to the interface and start rule above. Resynchronization: on a refused 20-byte window, advance one byte and search for the next `62 53` whose window parses.
- [ ] **Step 5: Run** `cargo test --test packet` and `cargo clippy -- -D warnings` and `cargo fmt --check`. Expected: 9 tests pass, no warnings.
- [ ] **Step 6: Commit** `Cargo.toml Cargo.lock .gitignore src tests` with message `packet: decoder for the enophone stream, tested on two real captures`.

### Task 2: Chunks and host timing

**Files:**
- Create: `src/chunk.rs`, `src/timing.rs`, `tests/chunk.rs`, `tests/timing.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `packet::{Decoder, Event, Sample, SAMPLE_RATE}`
- Produces:
  - `pub struct Chunk { pub index: u64, pub first_sample: u64, pub time: f64, pub lost: u64, pub data: Vec<[f64; 4]> }` (`index` counts chunks made; `first_sample` is the sample index of row 0; `time` is the host Unix time of row 0 from the clock model; `lost` is samples lost immediately before this chunk's first row or inside it)
  - `pub struct Chunker`; `Chunker::new(samples_per_chunk: usize) -> Self` (default used by callers: 25); `fn push(&mut self, bytes: &[u8], received_at: f64) -> Vec<Chunk>`; `fn finish(&mut self) -> Option<Chunk>` (the partial last chunk)
  - `pub struct ClockModel`; `ClockModel::new() -> Self`; `fn observe(&mut self, sample_index: u64, host_time: f64)`; `fn time_of(&self, sample_index: u64) -> f64`; `fn rate(&self) -> f64`

Port `timing.rs` from the reference (same clock model: host time of sample numbers, robust to bursty delivery), with nominal rate 250.0.

- [ ] **Step 1: Write failing tests.** `tests/chunk.rs`: decode `worn_cues_40s.bin` through `Chunker::new(25)` in 400-byte pushes with `received_at` advancing 0.08 s per push: 399 full chunks + `finish()` gives 1 chunk of 21 rows; rows concatenated equal the `Decoder` output; `index` runs 0..=399; `first_sample` of chunk k is `25*k`; all `lost == 0`. With the damaged input of Task 1's `removed_bytes_are_reported_as_loss`: the sum of `lost` over chunks is 5. `tests/timing.rs`: feeding `observe(n, t0 + n/250.0 + jitter)` for the real arrival pattern of 400-byte pushes gives `time_of(5000)` within 0.02 s of `t0 + 20.0` and `rate()` within 0.5 of 250.0.
- [ ] **Step 2: Run** `cargo test --test chunk --test timing`. Expected: compile failure.
- [ ] **Step 3: Implement** `src/chunk.rs`, `src/timing.rs`; add the modules to `lib.rs`.
- [ ] **Step 4: Run** the tests, clippy, fmt. Expected: pass.
- [ ] **Step 5: Commit** with message `chunk, timing: chunks of samples with host timestamps`.

### Task 3: Recording folder, replay, read

**Files:**
- Create: `src/record.rs`, `src/replay.rs`, `tests/record.rs`, `tests/replay.rs`, `tests/common/temp.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `Chunker`, `ClockModel`, `packet` constants
- Produces:
  - `pub struct Meta` (serde): `format: "open-eno-recording"`, `version: 1`, `device: "enophone"`, `sample_rate: 250.0`, `channels: ["A2","A1","C4","C3"]`, `microvolts_per_count`, `participant: Option<String>`, `started_unix: f64`, `finished: bool`, `samples: u64`, `lost: u64`, `library_version: String`
  - `pub struct Marker { pub label: String, pub sample: u64, pub unix_time: f64 }`
  - `pub struct RecordingWriter`; `RecordingWriter::create(dir: &Path, participant: Option<&str>, started_unix: f64) -> io::Result<Self>` (creates `dir` and parents; `ErrorKind::AlreadyExists` if any of the five files is there, changing nothing); `fn write(&mut self, bytes: &[u8], received_at: f64)`; `fn mark(&mut self, label: &str, unix_time: f64) -> u64` (returns the sample number: next sample index); `fn close(self) -> io::Result<Meta>` (rewrites `meta.json` with `finished: true`, writes `recording.bdf` via Task 4's function once it exists; until then the BDF step is a `todo` only inside this task's branch and Task 4 removes it)
  - `pub struct Recording { pub meta: Meta, pub markers: Vec<Marker>, pub data: Vec<[f64; 4]>, pub lost_runs: Vec<(u64, u64)> }` (`lost_runs`: sample index and count)
  - `pub fn read_recording(dir: &Path) -> Result<Recording, ReadError>`
  - `pub struct Replay` implementing `Iterator<Item = Chunk>`; `pub fn replay(dir: &Path, realtime: bool, samples_per_chunk: usize) -> Result<Replay, ReadError>`; `Replay::meta()`, `Replay::markers()`
  - `pub enum ReadError { Missing(PathBuf), BadMeta(String), Io(io::Error) }`

Files and their meaning are those of spec section 6 and of the reference's `docs/recordings.md`: `raw.bin` every byte passed to `write`; `markers.jsonl` one object per marker; `clock.jsonl` about one line a second `{"sample", "unix_time"}`; first write error is kept and `close` returns it.

- [ ] **Step 1: Write failing tests.** `tests/record.rs`: write `start_6s.bin` in 400-byte pieces into a temp folder with two marks (after pieces 10 and 40): four files exist (`raw.bin`, `meta.json`, `markers.jsonl`, `clock.jsonl`; `recording.bdf` comes in Task 4); `raw.bin` equals the fixture byte for byte; `meta.json` has `finished: true`, `samples: 1409`, `lost: 0`; markers have the sample numbers the decoder had reached; a second `create` on the same folder fails with `AlreadyExists` and the files are unchanged; a recording dropped without `close` leaves `finished: false` and a `raw.bin` holding every byte written. `tests/replay.rs`: `read_recording` returns 1409 rows equal to the `Decoder` output and both markers; `replay(dir, false, 25)` yields chunks whose rows concatenate to the same; `replay(dir, true, 25)` on the first 2 seconds takes between 1.8 and 2.6 s of wall time; a folder with `raw.bin` but no `meta.json` gives `ReadError::Missing`.
- [ ] **Step 2: Run** the two test files. Expected: compile failure.
- [ ] **Step 3: Implement** by porting `record.rs` and `replay.rs` from the reference.
- [ ] **Step 4: Run** tests, clippy, fmt. Expected: pass.
- [ ] **Step 5: Commit** with message `record, replay: recording folder written from raw bytes and read back`.

### Task 4: BDF+ export

**Files:**
- Create: `src/bdf.rs`, `tests/bdf.rs`, `tests/common/bdf.rs` (the reference's independent BDF reader for tests)
- Modify: `src/record.rs` (call the export in `close`), `src/lib.rs`

**Interfaces:**
- Consumes: `Recording`, `Meta`, `Marker`
- Produces: `pub fn write_bdf(path: &Path, rec: &Recording) -> io::Result<()>`: four signals labeled `EEG A2`, `EEG A1`, `EEG C4`, `EEG C3`, physical dimension `uV`, 250 Hz, 24-bit, the raw counts stored unchanged with physical min/max set from `MICROVOLTS_PER_COUNT` so readers recover microvolts exactly; one `BDF Annotations` signal with the markers and one `lost <n>` annotation per lost run; lost samples are stored as the previous value (as the reference does) so sample numbers line up.

- [ ] **Step 1: Write failing tests** `tests/bdf.rs`: export the Task 3 recording of `start_6s.bin`; read back with `tests/common/bdf.rs`: 4 EEG signals with those labels, 1409 samples each, values equal to the decoder's microvolts within `MICROVOLTS_PER_COUNT / 2`; annotations contain both marker labels at `sample / 250.0` seconds. With the damaged capture: two annotations `lost 3` and `lost 2` at the right times and 9,996 samples per signal.
- [ ] **Step 2: Run.** Expected: compile failure.
- [ ] **Step 3: Implement** by porting the reference's `bdf.rs` (drop accelerometer and trigger signals); wire into `RecordingWriter::close`; extend the Task 3 record test to expect `recording.bdf`.
- [ ] **Step 4: Run** all cargo tests, clippy, fmt. Expected: pass.
- [ ] **Step 5: Commit** with message `bdf: BDF+ export of a recording`.

### Task 5: Transport trait, serial transport, Headset

**Files:**
- Create: `src/transport/mod.rs`, `src/transport/serial.rs`, `src/headset.rs`, `src/error.rs`, `tests/common/pty_device.rs`, `tests/transport.rs`, `tests/headset.rs`, `examples/hardware_check.rs`
- Modify: `src/lib.rs`, `Cargo.toml` (dev-dependency `nix` for unix, as the reference)

**Interfaces:**
- Consumes: `Chunker`, `RecordingWriter`, `Chunk`
- Produces:
  - `pub enum Error { NoHeadset, SeveralHeadsets(Vec<String>), NotReady(String), OpenError(String), NoData, Disconnected(String) }` implementing `std::error::Error`
  - `pub trait Transport: Send { fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, Error>; fn write_start_byte(&mut self) -> Result<(), Error>; fn close(&mut self) -> Result<(), Error>; fn describe(&self) -> String; }` (`read` returns `Ok(0)` on timeout; `write_start_byte` writes exactly `[0xAA]`; there is no other write method)
  - `pub struct SerialTransport`; `SerialTransport::open(path: &str) -> Result<Self, Error>`
  - `pub struct Headset`; `Headset::start(transport: Box<dyn Transport>) -> Result<Headset, Error>` (writes the start byte, starts the reader thread, returns once the first sample is decoded; `Error::NotReady` if the bytes received are exactly `FF 01 00 02 00 0A 10 05 01 00`; `Error::NoData` if no sample within 5 seconds); `fn stream(&self, maxsize: usize) -> Stream` (`Stream: Iterator<Item = Result<Chunk, Error>>`, own bounded queue per stream, a chunk that does not fit is dropped for that stream only); `fn record(&self, dir: &Path, participant: Option<&str>) -> Result<RecordingHandle, Error>` (`RecordingHandle::mark(&self, label) -> u64`, `close(self) -> io::Result<Meta>`); `fn sample_index(&self) -> u64`; `fn close(self) -> Result<(), Error>`
  - Reader thread: reads with a 0.2 s timeout; 5 s without bytes ends every stream with `Error::Disconnected("no data for 5 seconds")`, closes an open recording, and closes the transport.

`tests/common/pty_device.rs` (port): opens a real pseudo-terminal, waits for one byte from the client, asserts it is `0xAA`, then plays a fixture at 20 bytes every 4 ms; options: stop after N bytes and go silent; send the 10 "not ready" bytes instead.

- [ ] **Step 1: Write failing tests.** `tests/transport.rs`: `SerialTransport` on the pty: after `write_start_byte` the device saw exactly one byte `0xAA`; bytes read equal the fixture; `read` with nothing pending returns `Ok(0)` after the timeout. `tests/headset.rs`: `Headset::start` on the pty playing `start_6s.bin`: the first chunk has `first_sample == 0`; collecting the stream to the end gives 1409 rows equal to the decoder output; `not_ready_pattern` gives `Error::NotReady`; a silent device gives `Error::NoData` in 5 to 6 s; `link_drop_closes_recording` (device stops after 10,000 bytes while recording): stream ends with `Disconnected` between 5 and 6.5 s later, `meta.json` has `finished: true`, `raw.bin` has every byte the device sent after the start byte; `slow_consumer_loses_no_recorded_samples` (one stream with `maxsize` 2 that sleeps 0.5 s per chunk, recording on): `read_recording` has all 1409 rows while the slow stream's `index` values have gaps; a second stream opened at the same time sees every chunk.
- [ ] **Step 2: Run.** Expected: compile failure.
- [ ] **Step 3: Implement** transport, serial transport (feature `serial`), error type, headset with reader thread. `examples/hardware_check.rs` (feature `serial`): arguments `<port> <rounds> <seconds>`; each round opens, starts, counts samples and loss for `<seconds>`, closes, prints one line `round k: samples N lost L rate R` or `round k: FAILED <error>`; exit status 0 only if every round got samples.
- [ ] **Step 4: Run** `cargo test --all-features`, clippy, fmt. Expected: pass.
- [ ] **Step 5: Commit** with message `transport, headset: serial transport, reader thread, live stream and recording`.

### Task 6: Python bindings

**Files:**
- Create: `pyproject.toml`, `build.rs`, `.python-version`, `src/python.rs`, `python/open_eno/__init__.py`, `python/open_eno/_core.pyi`, `python/open_eno/py.typed`, `tests/python/conftest.py`, `tests/python/pty_device.py`, `tests/python/test_api.py`, `tests/python/test_bdf_readback.py`
- Modify: `src/lib.rs`, `Cargo.toml`

**Interfaces:**
- Consumes: everything above
- Produces, in `open_eno` (stubs in `_core.pyi`, every public name with a docstring):
  - `__version__: str`; `CHANNELS: list[str]`; `SAMPLE_RATE: float`
  - `class Error(Exception)` and subclasses `NoHeadset`, `SeveralHeadsets`, `NotReady`, `OpenError`, `NoData`, `Disconnected`
  - `connect(port: str) -> Headset` (stage 1: the serial port path is required; a call without it raises `TypeError` from the signature. Discovery arrives after Task 8.)
  - `Headset`: properties `channel_names`, `sample_rate`, `port`, `sample_index`; `stream(maxsize: int = 100) -> Stream`; `record(directory, participant: str | None = None) -> Recording`; `close()`; context manager
  - `Stream`: iterator of `Chunk`; `Chunk`: `index`, `first_sample`, `samples`, `time`, `lost`, `data` (`numpy.ndarray`, float64, shape `(samples, 4)`, microvolts)
  - `Recording`: `directory`, `mark(label: str) -> int`, `close()`, context manager; a folder that already holds a recording raises `FileExistsError`
  - `replay(directory, realtime: bool = False) -> Replay` (iterator of `Chunk`; `.markers`, `.meta` as dict); `read_recording(directory) -> RecordingData` with `.data` (n x 4 float64), `.markers` (list of `Marker(label, sample, unix_time)`), `.meta`, `.lost` (list of `(sample, count)`)
  - The GIL is released while waiting for chunks; Ctrl-C interrupts a blocked `next()`.

- [ ] **Step 1: Write failing tests** `tests/python/test_api.py` (pty device from `tests/python/pty_device.py`, a port of the reference's; fixtures from `tests/fixtures/`): connect to the pty, collect the stream: 1409 rows, `data.dtype == float64`, shape `(n, 4)`, first row equals `[c * MICROVOLTS for c in counts]` of the first ordinary packet after the start-up run in `start_6s.bin` (compute the expected counts in the test from the fixture bytes with `int.from_bytes(..., "big", signed=True)`); record with two marks then `read_recording`: same rows, both markers; `replay` equals `read_recording`; existing folder raises `FileExistsError`; the "not ready" device raises `eno.NotReady`; the silent device raises `eno.NoData`; `eno.CHANNELS == ["A2", "A1", "C4", "C3"]`. `test_bdf_readback.py`: `mne.io.read_raw_bdf` on a recording gives channel names `["A2", "A1", "C4", "C3"]` after stripping `EEG `, `sfreq == 250.0`, data in volts equal to microvolts * 1e-6 within 1e-9.
- [ ] **Step 2: Run** `uv sync --all-groups` then `uv run pytest tests/python -q`. Expected: import error.
- [ ] **Step 3: Implement** by porting `python.rs`, `pyproject.toml` (project name `open-eno`, module `open_eno._core`, dev group `pytest`, `mne`, `maturin`, `ruff`; docs group as the reference; no workspace members), `build.rs`.
- [ ] **Step 4: Run** `uv run pytest tests/python -q`, `uv run ruff check .`, and the cargo checks. Expected: pass.
- [ ] **Step 5: Commit** with message `python: open_eno bindings, stubs and tests`.

### Task 7: Documentation, README, CI

**Files:**
- Create: `mkdocs.yml`, `docs/index.md`, `docs/quickstart.md`, `docs/device.md`, `docs/protocol.md`, `docs/recordings.md`, `docs/api.md`, `docs/troubleshooting.md`, `tests/python/test_docs_snippets.py`, `.github/workflows/ci.yml`
- Modify: `README.md` (create), `pyproject.toml`

**Interfaces:**
- Consumes: the public API of Task 6

Content rules: `docs/protocol.md` and `docs/device.md` carry the facts of spec section 3, each with how it is known (live measurement on 2026-12-16, BrainFlow, or "read in the vendor's Android app"); unknowns are listed as unknown. `docs/troubleshooting.md` describes pairing mode versus normal mode and the "not ready" bytes, and says plainly that on macOS a second connection may return no data until Bluetooth is restarted, with the state of the investigation (Task 8 updates it). `docs/quickstart.md` gives install from a checkout (`uv sync`, Rust toolchain needed) and a record-then-replay example. No statement of project policy beyond what the spec's owner-decided items say; descriptions of what the code does only.

- [ ] **Step 1: Write the failing test** `tests/python/test_docs_snippets.py` (port): every fenced `python` block in `docs/*.md` and `README.md` marked runnable is executed against the pty device or a recording made from a fixture and must not raise.
- [ ] **Step 2: Run** it. Expected: fails (no docs).
- [ ] **Step 3: Write** the docs, README and `mkdocs.yml` (mkdocstrings reading `_core.pyi`). `ci.yml`: on push and pull request; jobs `macos-15` (arm64) and `macos-15-intel`: cargo fmt check, clippy `-D warnings`, `cargo test --all-features`, `uv sync --all-groups`, `uv run pytest`, `uv run ruff check .`, `uv run --group docs mkdocs build --strict`; job `ubuntu-24.04` and `ubuntu-24.04-arm`: the same (the pty tests run there too).
- [ ] **Step 4: Run** every check of the Global Constraints list locally. Expected: all pass.
- [ ] **Step 5: Commit** with message `docs, ci: documentation, README and CI`; push branch `library`; watch every CI job to completion and fix failures in the code, not the tests.

### Task 8: The macOS connection (investigation with the real headset)

Run by the session owner with the project owner present, in parallel with Tasks 2 to 7. Limited to two working sessions (spec section 5). Each "fresh" condition needs the Bluetooth service to be restarted, so experiments are batched per restart. (Amended 2026-12-19: the owner restarted the Bluetooth service once during that hardware session; the command is not recorded here.)

**Files:**
- Create: `examples/rfcomm_probe.rs` (macOS only; `objc2` + `objc2-io-bluetooth` or direct `objc2` message sends), `docs/macos-connection.md`
- Create later, if the milestone is met: `src/transport/macos.rs`
- Modify: `docs/troubleshooting.md`, `tests/fixtures/` (a desk capture of at least 6 minutes, `desk_6min.bin`, and its README entry), `tests/packet.rs` (`wrap_in_real_capture`: decoding it gives no `Lost` event across the counter wrap and `samples() >= 90_000`)

**Interfaces:**
- Consumes: `Transport` trait (Task 5), `examples/hardware_check.rs`
- Produces: a written answer in `docs/macos-connection.md`: what was tried, what was observed, and which of these holds: (a) native open works repeatedly (then `MacTransport` implements `Transport`), (b) serial port works repeatedly under a stated condition, (c) only one session per `bluetoothd` start (then the fallback of spec section 5 is proposed to the owner).

- [ ] **Step 1: Write `examples/rfcomm_probe.rs`:** finds the paired device whose name contains `enophone`, prints its service records (name, class, RFCOMM channel), opens the `SPP Dev` channel with `openRFCOMMChannelSync` on the main run loop with a delegate, writes `0xAA`, counts whole packets for N seconds, closes the channel with `closeChannel` and waits for the close callback, and (flag `--close-connection`) also calls `closeConnection` on the device. Prints one line per step with the IOReturn code.
- [ ] **Step 2: Experiments after one fresh restart, in this order, each result written down as it happens:** (1) native open as the very first session; (2) native open again after a clean `closeChannel`; (3) again after `closeConnection` and a reconnect; (4) serial port after native sessions; then, after a second fresh restart: (5) serial first, closed after draining and with `tcdrain`/explicit close, then serial again; (6) serial held open by one process while a second opens it. Record for each the system log lines of `bluetoothd` and the kernel that mention RFCOMM in that minute (`/usr/bin/log show`).
- [ ] **Step 3: If a repeatable route exists,** run `hardware_check` (or the probe) for 10 rounds of 5 seconds with no restart: the milestone. Record the 6-minute desk capture in the same sitting and add `wrap_in_real_capture`.
- [ ] **Step 4: Write `docs/macos-connection.md`** and update `docs/troubleshooting.md`; report to the owner: milestone met or not, and the proposed next plan (native transport + discovery + `connect()` without a port, or the fallback).
- [ ] **Step 5: Commit** with message `macos: connection investigation, probe and findings`.
