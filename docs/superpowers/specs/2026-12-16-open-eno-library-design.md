# open-eno library: design

Date: 2026-12-16. Status: approved by the owner on 2026-12-16, with the answers in section 9.

Items marked **(decided)** were chosen by the project owner in conversation.
Items marked **(builder's call)** were filled in by the author of this document
and are open to correction.

This is the first of three projects in this repository. The other two (a
session app for meditation and work with visuals and generated sound, and
brain visualizations for the enophone's four sensors) get their own design
documents later and are out of scope here. **(decided: this order)**

## 1. Intent

A library for finding, connecting to, streaming from and recording an
enophone EEG headset, with a Rust core and Python wrappers, "along the lines
of" open-cognionics. **(decided)** Imported as `import open_eno as eno`.
**(builder's call)**

Audience: enophone owners who want to be able to use their device, and the
owner and others who want the recordings for hobby tinkering and research.
**(decided)** From that follows: installing must be easy, no account and no
server are involved, and recordings are saved in formats other tools can
open. **(builder's call)**

## 2. Goals, non-goals, anti-goals

Goals
- Works on macOS first, and Apple silicon must be supported. Other platforms
  follow ("we can expand from there"); ARM processors must be supported.
  **(decided)**
- Rust core, Python wrappers. **(decided)**
- A person with a paired enophone can connect, see live data and make a
  recording without typing an administrator password and without restarting
  the computer's Bluetooth. **(builder's call; see section 5)**
- The raw bytes of every recording are kept exactly as received, so anything
  the decoder gets wrong can be corrected later. **(builder's call, as in
  open-cognionics)**
- The same public API shape as open-cognionics where the devices allow it, so
  code and habits carry over. **(builder's call)**

Non-goals (this project)
- The session app, sound generation, scores, and visualizations.
- Windows and Linux transports. The transport is behind one interface so they
  can be added; only macOS is built and tested now.
- Phone apps.
- The headset's audio features, its control channel ("CSR GAIA"), firmware.
- Lab Streaming Layer output.

Anti-goals
- Writing any byte to the headset other than the single start byte `0xAA`
  that the vendor's app sends on connect. The control channel is never opened.
- Losing samples because a consumer of the stream is slow.
- Any recorded data leaving the machine. The library makes no network
  connection.
- Asking the user for `sudo`, or editing system Bluetooth files, as a normal
  part of use.

## 3. What is known about the device

Each fact says how it is known. "Live" means observed on the owner's headset
on 2026-12-16; "app" means read in the decompiled vendor Android app
(com.moonshot.eno 3.2) on the owner's phone; "BrainFlow" means the MIT-licensed
enophone driver in brainflow-dev/brainflow.

- Classic Bluetooth (BR/EDR), not Bluetooth LE (live, Android's device
  record). Android shows the name `enophone`, and the app accepts only that
  name, case-insensitive (live, app). The owner's Mac shows the same headset
  as `enophone (work)` (live), so the library matches any paired device whose
  name contains `enophone`, case-insensitive, and then checks that it offers
  the data service. **(builder's call)**
- Data service: Serial Port Profile (class 0x1101), service name `SPP Dev`,
  RFCOMM channel 1 (live on macOS and Android; BrainFlow). **The service list
  depends on the headset's state**: in pairing mode it lists `CSR GAIA` on
  channel 2 and no channel 1 (live). Channel 2 answers with the 10 bytes
  `FF 01 00 02 00 0A 10 05 01 00`, which the app calls "device not ready"
  (live, app).
- After the channel opens, the app writes one byte, `0xAA`, and reads (app).
  On the Mac the first bytes arrived about 10 ms after that write (live, one
  capture). Whether the stream would start without the byte is not known.
- Stream: 20-byte packets. Bytes 0-1 are `b` `S` (0x62 0x53). Bytes 2-3 are a
  big-endian 16-bit counter that goes up by 1 per packet (but see the start
  of a stream, below). Then four 4-byte
  words: a big-endian signed 24-bit sample followed by a tag byte. Tags are
  0x10, 0x11, 0x12, 0x13 in that order (live: 9,996 of 9,996 packets; app).
  The app accepts a packet when each tag byte has its high six bits equal to
  000100 (app).
- Start of a stream (live, one capture read from the very first byte): the
  byte `0xAA`, then 7 bytes that look like the tail of a packet, then 2 whole
  packets with ordinary tags and counters 40081 and 40082, then 5 packets with
  tags 0x50-0x53 and counters 0 to 4, then ordinary packets from counter 5 on.
  So the counter restarts at 0 at the start of a stream and the first 5
  packets of the new count are marked. The app discards packets with those
  tags; what they mean is not known. The two packets before them look like
  leftovers from before the start byte; that reading is a guess.
- Channel order: A2, A1, C4, C3 (BrainFlow, app). Not independently checked
  against the hardware; the blink and jaw-clench recording is consistent with
  two ear and two scalp sensors but does not prove left from right.
- Scale: microvolts = sample x 5 / 2^23 / 100 x 10^6 (BrainFlow, app). Not
  independently calibrated.
- Rate: 250 samples a second (BrainFlow, app; live 249.3 over 40 s by host
  clock).
- No battery, motion or heart fields in the stream (app).

Recordings and decompiler output from this investigation are kept only on the
owner's machine (`local/`, `notes/re/`, both ignored by git there).

## 4. Approaches

1. **Serial port only, as open-cognionics does.** Read the `/dev/cu.<name>`
   port macOS makes for a paired serial device, with the `serialport` crate.
   Smallest, and the recording code carries over unchanged. But on the owner's
   Mac the port was mapped to the wrong channel (2, saved at pairing time while
   the headset was in pairing mode) and had to be changed with `sudo`; and
   after one session closed, every later open returned no data until
   `bluetoothd` was restarted with `sudo`.
2. **Own classic-Bluetooth transport behind one interface (chosen).** Find
   the headset by name among paired devices, ask it for its services, and open
   the `SPP Dev` RFCOMM channel through the operating system's Bluetooth
   interface (IOBluetooth on macOS). The serial port stays available as a
   second transport. No dependence on the saved port mapping; Linux (BlueZ
   sockets) and Windows fit behind the same interface later. Risk: on the
   owner's Mac a direct channel open currently never completes, from two
   independent programs; the cause is not known.
3. **Wrap BrainFlow.** A large C++ dependency, no recording format, and it
   fails on the owner's Mac in the same way. Not pursued.

Chosen: 2, by the builder, with the owner's agreement to the builder owning
the how. **(builder's call)**

## 5. The Mac connection: first milestone

Nothing else is built on the transport until this is settled.

Observed on macOS (Darwin 27.2, Apple silicon), 2026-12-16:
- First open of the serial port after `bluetoothd` started: data at once,
  twice out of two tries (6 s and 40 s, no loss).
- Every later open (more than ten, over five runs): zero bytes. Not cured by
  disconnecting and reconnecting, by switching the Mac's Bluetooth off and on,
  or by switching the headset off and on. Cured by restarting `bluetoothd`.
- Direct RFCOMM opens (IOBluetooth through Python, and BrainFlow): never
  completed. None of these was tried as the first session after a
  `bluetoothd` restart.

Milestone: a small Rust test program that, on the owner's Mac with the
headset paired and switched on, connects, reads 5 seconds of whole packets,
closes, and does that 10 times in a row, with no password and no Bluetooth
restart. The work is an investigation: what the first session leaves behind
(for example a channel that is never properly closed), whether a native open
with a correct close behaves differently, and whether macOS needs the program
to be a signed app bundle with a Bluetooth usage description.

The implementation plan written from this document goes only as far as this
milestone plus the parts that do not depend on it (`packet`, `record`,
`replay`, `bdf` on captured bytes). The investigation is limited to two
working sessions; then the owner gets a report and the rest is planned from
what was found. Each test of a "first session" needs the owner to restart
`bluetoothd`, so those tests are batched. **(builder's call)**

If the milestone cannot be met on current macOS, the fallback is: the library
keeps one connection open for as long as possible (a small background process
that owns the link and hands data to any number of readers), and the
documentation says plainly what the user must do once after a restart. The
owner is told before the fallback is adopted. **(builder's call)**

## 6. Shape of the library

One Rust crate, `open-eno`, built as a Rust library and, with the `python`
feature, as the Python extension module `open_eno._core` (PyO3, maturin, uv),
the same arrangement as open-cognionics. **(builder's call)**

Rust modules, each with one job:
- `packet`: bytes in, samples out. Finds packet boundaries, checks the header
  and tags, reads the counter and the four samples, converts to microvolts,
  and reports lost samples from counter gaps (the counter wraps at 65,536).
  No I/O. This is where most tests are.
- `transport`: one trait with `open`, `read`, `write_start_byte`, `close`, and
  two implementations: native RFCOMM (macOS) and serial port. Also discovery:
  list paired enophones with name, address, and whether the data service is
  currently offered.
- `timing`: host time for sample numbers (a clock model as in
  open-cognionics), so chunks and recordings carry timestamps.
- `record`: writes a recording folder from the raw byte stream on the reader
  thread, independent of anyone consuming `stream()`.
- `replay`: reads a recording folder back as the same chunks, optionally at
  real-time speed.
- `bdf`: BDF+ export.
- `python`: the bindings.

Public Python API **(builder's call; mirrors open-cognionics)**:

```python
import open_eno as eno

eno.find_headsets()            # -> list[HeadsetInfo]: name, address, ready
hs = eno.connect()             # the one paired enophone; address=... if several
hs.channel_names               # ["A2", "A1", "C4", "C3"]
hs.sample_rate                 # 250.0
for chunk in hs.stream():      # chunk.data: float64 array, samples x 4, microvolts
    chunk.index, chunk.samples, chunk.time, chunk.lost
with hs.record("my-session", participant="P01") as rec:
    rec.mark("eyes closed")
hs.close()

for chunk in eno.replay("my-session", realtime=False): ...
data = eno.read_recording("my-session")
```

Errors, each a subclass of `eno.Error`: `NoHeadset`, `SeveralHeadsets`,
`NotReady` (the headset is in pairing mode or offers no data service; the
message says to switch it on normally), `OpenError`, `NoData` (opened, but
nothing arrived within 5 seconds), `Disconnected`.

Recording folder, the same five files as open-cognionics: `raw.bin` (bytes
exactly as received; see "Where a recording starts" below), `meta.json`, `markers.jsonl`, `clock.jsonl`, `recording.bdf`. `raw.bin` with
`meta.json` is the source of truth; the rest is derived. `record` refuses a
folder that already holds any of the files. A recording with no samples has
no `recording.bdf` (standard readers refuse a BDF file with no data).

Where a recording starts **(builder's call, amended 2026-12-16 during the
build; not yet confirmed by the owner)**: the first recording opened on a
connection, if it is opened before 300,000 bytes (about 60 seconds) have
arrived, starts at the first byte after the start byte was written, so its
sample numbers are the stream's. Any other recording starts at the moment it
is opened and numbers its samples from there. The limit keeps the memory the
library holds for this bounded.

Sample 0 and loss counting **(builder's call)**: if packets with tags
0x50-0x53 are seen in the first second of a connection, every packet before
the last of them is left out of the decoded stream (it stays in `raw.bin`),
and sample 0 is the first packet after them. If none is seen (a stream joined
part-way), sample 0 is the first whole packet. Lost samples are counted from
counter gaps after sample 0 only, so the restart of the counter at the start
of a stream is never reported as a loss.

After sample 0 a packet is accepted only with tags exactly 0x10, 0x11, 0x12,
0x13 (stricter than the app's rule; every one of 11,407 ordinary packets seen
live has them). **(builder's call)** A packet with any other tag pattern is
counted as a framing error, the decoder searches for the next `bS`, and the
samples it skipped are reported as lost by the counter.

Data are delivered as recorded, in microvolts, with no filtering and no
re-referencing. Which reference to use is left to the consumer. (On the
owner's first recording the A2 sensor carried about 170 microvolts of mains
hum; that is an observation from one recording, not a property the library
assumes.) **(builder's call)**

## 7. Testing

No mock objects. **(decided, standing instruction of the owner)**
- `packet` and `replay`: tested on real bytes captured from the headset,
  including a capture that starts mid-packet and one that contains the
  start-up packets; and on those bytes with deliberate damage (bytes removed,
  a flipped header) to check loss counting and resynchronization.
- `record`, `bdf`: real files written to a temporary folder and read back,
  the BDF also with MNE-Python.
- Serial transport: a real pseudo-terminal fed with captured bytes at 250
  packets a second, as open-cognionics does.
- Native transport and the section 5 milestone: a hardware check program run
  on the owner's Mac with the real headset. These cannot run in CI and are
  listed as such; they are never replaced by a stand-in.
- Python API: the same, through the bindings; documentation snippets are run
  as tests.
- CI (GitHub Actions): cargo tests, Python tests, linters and a strict
  documentation build on macOS arm64 and x86_64. A Linux job (x86_64 and
  aarch64) builds the crate and runs the tests that need no Bluetooth, so the
  code stays portable.

Captured bytes may be committed as test fixtures (section 9).

## 7a. Installing and scope notes **(builder's call)**

- For now the library is installed from a checkout with `uv` and `maturin`
  (a Rust toolchain is needed). Prebuilt wheels and any release to PyPI or
  GitHub are a later step and need the owner's say.
- Python 3.10 or newer.
- The local web server that open-cognionics has (`serve`) is not part of this
  project; live display belongs to the session app.

## 8. Documentation

MkDocs, as in open-cognionics: quickstart (pair, switch on normally, connect,
record), the device and protocol facts of section 3 with how each is known,
the recording format, the API reference from the type stubs, and a
troubleshooting page (pairing mode and the "not ready" state; what to do if
no data arrives). A README with install and a five-line example.

## 9. The owner's answers (2026-12-16)

1. Test fixtures: recordings from the headset may be committed to this public
   repository, including short ones made while the owner wears it.
   **(decided)**
2. Publishing: work branches are pushed as work proceeds. `notes/` and
   `local/` are never pushed, and nothing goes to `main` without asking.
   **(decided)**
3. The documentation states plainly how each protocol fact is known,
   including "read in the vendor's Android app". No code or assets from the
   app go in the repository. **(decided)**

## 10. Left to the builder

Crate layout details, dependency choices (for example `objc2` bindings for
IOBluetooth), the exact form of `meta.json`, chunk size (default about 10
chunks a second), thread and queue design, error message wording, and how the
hardware check program reports its ten rounds.
