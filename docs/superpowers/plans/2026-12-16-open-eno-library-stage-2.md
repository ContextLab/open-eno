# open-eno Library Stage 2 (native macOS connection) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On macOS, `open_eno.connect()` with no arguments finds a paired enophone and streams from it over a direct RFCOMM channel, repeatedly, without the serial port.

**Architecture:** A new `MacTransport` implements the existing `Transport` trait. It owns one worker thread that holds every IOBluetooth object, pumps its own run loop, and passes received bytes to `read` through a channel; `Headset` is unchanged. The decisions that need no device (which channel, which device) are pure functions compiled and tested on every platform.

**Tech Stack:** Rust (objc2 0.6, objc2-foundation 0.3, objc2-io-bluetooth 0.3, macOS only), PyO3 0.30, maturin, uv, pytest.

**Spec:** `docs/superpowers/specs/2026-12-16-open-eno-library-design.md` (section 5 and its stage 2 addendum, written in Task 1). Findings this plan rests on: `docs/macos-connection.md`.

## Global Constraints

- The only byte ever written to the headset is `0xAA`, at most once per transport.
- Never open the channel of a service record whose name contains `GAIA`, and never open RFCOMM channel 2.
- On macOS the native path never opens a `/dev/cu.*` or `/dev/tty.*` path. (Observed 2026-12-16: a serial session that returned data left the data channel unconnectable by either route on the same Bluetooth service process.)
- `MacTransport::close` closes the RFCOMM channel only. It never calls `closeConnection` (the headset's audio link stays up).
- No network connection. No firmware command. No `sudo` in any instruction or doc.
- No mock objects and no monkeypatching. Tests that need the headset are `#[ignore]` (Rust) or marked `hardware` (pytest) and are run by the controller with the headset present; when run without a headset they fail, they do not skip.
- No file may contain a person's name, an email address, a user name, a home-directory path or a Bluetooth address. Addresses in examples are written `XX-XX-XX-XX-XX-XX`.
- Public text (README, `docs/*.md`): facts only. Markdown tables use the minimum separator (`|-|-|`).
- Linux and Intel/ARM CI jobs keep passing: every macOS-only item is behind `#[cfg(target_os = "macos")]`.
- Python floor 3.10. Stubs (`python/open_eno/_core.pyi`) and `docs/api.md` match every signature.

## Review Focus

1. The open is issued before the framework's Bluetooth manager is powered on → the caller gets data anyway (the transport waits and retries), or `OpenError` within 15 s. Never a hang. (Task 3, hardware test `open_right_after_process_start`.)
2. Two enophones are paired and both are connected → `connect()` raises `SeveralHeadsets` with a message that lists both and names the `address` argument; it never picks one silently. (Task 2, `choose_two_connected`.)
3. The Mac's saved service list has no `SPP Dev` record (the usual state observed) → channel 1 is used; a list in which `SPP Dev` names channel 2 or a GAIA record's channel → refused. (Task 2, `select_channel_*`.)
4. The headset is switched off mid-stream → `read` returns `Disconnected` (channel-closed callback), the worker thread ends, and `close` returns within 5 s. (Task 3, hardware test `power_off_mid_stream`, run with the owner.)
5. `connect()` → close → `connect()` in one Python process, ten times → data every time; the worker thread of each closed transport has ended. (Task 5 milestone.)

---

### Task 1: Worker-thread spike and spec addendum (controller, with the headset)

The one unknown the design depends on: whether IOBluetooth delivers RFCOMM callbacks to a run loop on a thread that is not the main thread. The probe so far ran everything on the main thread.

**Files:**
- Modify: `examples/rfcomm_probe.rs` (`read` gains `--worker-thread`)
- Modify: `docs/superpowers/specs/2026-12-16-open-eno-library-design.md` (section 5 addendum)
- Modify: `docs/macos-connection.md`

- [ ] **Step 1:** Add `--worker-thread` to `read`: the whole session (delegate creation, run-loop pumping, open, write, read, close) runs on a spawned thread; the main thread only joins it. Objects are created on that thread (no `MainThreadMarker` on this path). `cargo clippy --all-targets --all-features -- -D warnings` clean.
- [ ] **Step 2:** Ask the owner to restart the Bluetooth service (the current process has had a serial session). Then run, in this order and nothing else: `read --seconds 5 --channel 1 --settle 1 --worker-thread` three times; then `--settle 0`, `0.1`, `0.2`, `0.3` three times each on the worker thread, recording for each the open result and the time from process start to the open call.
- [ ] **Step 3:** Record the outcome in `docs/macos-connection.md` (table: wait, tries, opens that worked). Decide:
  - Worker thread works → Task 3 as written.
  - Worker thread fails, main thread works → stop; Task 3 is redesigned around a helper process and the owner is told first (spec section 5, fallback paragraph).
- [ ] **Step 4:** Spec addendum under section 5, "Stage 2": the milestone result (10 of 10 direct sessions), the serial-session interference, the rule that the native path never opens the serial port, and the readiness policy chosen from Step 2 (wait `W` then open; on `0xe00002bc` retry with waits doubling up to a total of 15 s; `W` = the shortest wait that worked 3 of 3, doubled).
- [ ] **Step 5:** Commit: `macos: worker-thread probe result; spec addendum for the native transport`.

### Task 2: Rules that need no device

**Files:**
- Create: `src/transport/rules.rs`
- Modify: `src/transport/mod.rs` (`pub mod rules;`)
- Test: `tests/transport_rules.rs`

**Interfaces — Produces:**

```rust
pub struct ServiceRecord { pub name: String, pub rfcomm_channel: Option<u8> }
pub struct HeadsetInfo { pub name: String, pub address: String, pub connected: bool }

/// Channel of the record named "SPP Dev" if the list has one, else 1.
/// Err(Error::OpenError) if that channel is 2 or equals the channel of any
/// record whose name contains "GAIA" (case-insensitive).
pub fn select_channel(records: &[ServiceRecord]) -> Result<u8, Error>;

/// True for names that start with "enophone", case-insensitive.
pub fn is_enophone_name(name: &str) -> bool;

/// "AA:0B:..." or "AA-0b-..." -> lowercase, '-' separated; Err on anything
/// that is not six hex pairs.
pub fn normalize_address(address: &str) -> Result<String, Error>;

/// (Corrected after Task 4 to follow the design.)
/// `wanted` = Some(address): that one, or Error::NoHeadset.
/// None: no entry -> NoHeadset; one entry -> it, connected or not; several ->
/// the only connected one, else Error::SeveralHeadsets(["<name> (<address>)", ...]).
pub fn choose_headset(found: &[HeadsetInfo], wanted: Option<&str>) -> Result<HeadsetInfo, Error>;
```

- [ ] **Step 1: Failing tests** in `tests/transport_rules.rs`: `select_channel_empty_list_is_1`; `select_channel_spp_dev_on_1`; `select_channel_spp_dev_on_5_is_5`; `select_channel_refuses_2`; `select_channel_refuses_gaia_channel` (GAIA on 7, `SPP Dev` on 7); `select_channel_gaia_only_is_1` (GAIA on 2, no `SPP Dev`); `enophone_names` (`"enophone (work)"`, `"Enophone"` true; `"AirPods"`, `""` false); `normalize_address_forms` and `normalize_address_rejects` (`"zz-..."`, five pairs, empty); `choose_one_connected`; `choose_none_connected` (message contains each name); `choose_two_connected` (message contains both addresses and the word `address`); `choose_by_address_ignores_connected_flag`; `choose_by_address_unknown`.
- [ ] **Step 2:** Run `cargo test --test transport_rules`; expect compile failure.
- [ ] **Step 3:** Implement the four functions.
- [ ] **Step 4:** `cargo test --test transport_rules` passes on this Mac; the file has no `cfg`, so CI runs it on all four platforms.
- [ ] **Step 5:** Commit: `transport: channel and headset selection rules`.

### Task 3: `MacTransport`

**Files:**
- Create: `src/transport/mac.rs` (`#[cfg(target_os = "macos")]`)
- Modify: `src/transport/mod.rs`, `Cargo.toml` (move the three objc2 crates from macOS dev-dependencies to `[target.'cfg(target_os = "macos")'.dependencies]`, same versions and features)
- Modify: `examples/rfcomm_probe.rs` (use `rules::select_channel` in place of its own copy)
- Test: `tests/mac_hardware.rs` (`#![cfg(target_os = "macos")]`, every test `#[ignore = "needs a paired, connected enophone"]`)

**Interfaces — Consumes:** `Transport`, `START_BYTE`, `Error`, Task 2's functions. **Produces:**

```rust
/// Paired devices whose name passes `is_enophone_name`.
pub fn find_headsets() -> Result<Vec<HeadsetInfo>, Error>;

impl MacTransport {
    /// Chooses with `choose_headset`, waits for readiness per the spec
    /// addendum, opens `select_channel(saved records)`. OpenError within 15 s
    /// if the channel cannot be opened.
    pub fn open(address: Option<&str>) -> Result<MacTransport, Error>;
}
impl Transport for MacTransport { /* read, write_start_byte, close, describe */ }
```

Design, fixed here: one worker thread per transport, started by `open`. It creates the delegate and the device object, pumps its run loop in slices of at most 50 ms, and between slices serves commands from a `std::sync::mpsc` channel (`WriteStart`, `Close`). Received bytes go to `read` through a second `mpsc` channel as `Vec<u8>`; `read` uses `recv_timeout` and keeps the unread tail of a block. The channel-closed callback makes `read` return `Disconnected` once the queue is empty. `close` sends `Close`, the worker calls `closeChannel`, waits up to 5 s for the closed callback, drops its objects and returns; `close` joins the thread. `Drop` calls `close`. `describe` returns `"<name> (direct)"` with no address.

- [ ] **Step 1: Failing hardware tests** (`cargo test --test mac_hardware -- --ignored --test-threads=1`), each through `Headset::start(Box::new(MacTransport::open(None)?))`:
  - `five_seconds_of_data`: ≥ 1,000 samples in 5 s, `lost == 0`, first chunk `first_sample == 0`.
  - `ten_sessions_in_a_row`: ten times open → 5 s → close; every round ≥ 1,000 samples.
  - `open_right_after_process_start`: the test's first statement is the open; data arrives.
  - `second_write_is_refused`: `write_start_byte` twice on a raw `MacTransport` → second is `Err`.
  - `close_twice_is_ok` and `read_after_close_is_disconnected`.
  - `thread_ends_on_close`: count of threads named `open-eno-mac` is 0 after close (the worker thread is given that name).
  - `power_off_mid_stream` (run only with the owner; prints "switch the headset off now"): `Disconnected` within 10 s of the last byte, `close` returns within 5 s.
- [ ] **Step 2:** Run; expect compile failure.
- [ ] **Step 3:** Implement `find_headsets` and `MacTransport`.
- [ ] **Step 4:** Controller runs the hardware tests with the headset (the Bluetooth service process must have had no serial session). All pass except `power_off_mid_stream`, which waits for the owner.
- [ ] **Step 5:** `cargo fmt --check`, clippy, `cargo test --all-features` (non-ignored) clean.
- [ ] **Step 6:** Commit: `transport: native macOS RFCOMM transport`.

### Task 4: `connect()` without a port, discovery in Python

**Files:**
- Modify: `src/headset.rs`, `src/python.rs`, `python/open_eno/__init__.py`, `python/open_eno/_core.pyi`, `examples/hardware_check.rs`
- Test: `tests/python/test_api.py`, `tests/python/test_hardware.py` (marker `hardware`, registered in `pyproject.toml`, deselected by default with `addopts = "-m 'not hardware'"`)

**Interfaces — Produces:**

```rust
impl Headset {
    /// macOS: MacTransport::open(address). Elsewhere: Err(OpenError("give a serial port path")).
    pub fn connect(address: Option<&str>) -> Result<Headset, Error>;
}
```

```python
def connect(port: str | None = None, *, address: str | None = None) -> Headset: ...
def find_headsets() -> list[HeadsetInfo]: ...   # [] on platforms without discovery
class HeadsetInfo:  # read-only attributes name: str, address: str, connected: bool
```

`connect(port=...)` keeps the serial path unchanged. `connect(port=..., address=...)` raises `ValueError`. `Headset.port` is `None` for a direct connection. `hardware_check` with no port argument uses `Headset::connect(None)`.

- [ ] **Step 1: Failing tests** (no headset needed): `test_connect_port_and_address_is_value_error`; `test_connect_bad_address_is_open_error` (`address="nonsense"`); on Linux `test_connect_without_port_is_open_error` (message contains `serial port`); `test_find_headsets_returns_list`. Hardware-marked: `test_connect_default_streams` (≥ 1,000 samples in 5 s, `headset.port is None`), `test_record_60_s_reads_back_in_mne` (worn or on a desk; BDF opens in MNE with 4 EEG channels and ≥ 14,900 samples), `test_ten_connects_one_process`.
- [ ] **Step 2:** Run; expect failures.
- [ ] **Step 3:** Implement; update stubs.
- [ ] **Step 4:** `uv run pytest -q` passes; controller runs `uv run pytest -q -m hardware` with the headset.
- [ ] **Step 5:** Commit: `python: connect() with no port on macOS; find_headsets`.

### Task 5: Docs, CI and the milestone through the library

**Files:** `README.md`, `docs/quickstart.md`, `docs/device.md`, `docs/api.md`, `docs/troubleshooting.md`, `docs/macos-connection.md`, `tests/python/test_docs_snippets.py`, `.github/workflows/ci.yml` (no change expected; confirm the macOS jobs compile `src/transport/mac.rs`).

- [ ] **Step 1:** Quickstart on macOS becomes `open_eno.connect()`; the serial form stays documented for Linux. `docs/device.md`: what the native path opens (the channel rule) and what it never opens. `docs/troubleshooting.md`: the errors `connect()` can raise and what each was observed to mean. Doc-snippet tests updated so every snippet still runs against the pty device (snippets that call `connect()` with no port are compiled and import-checked, and run in the hardware pass).
- [ ] **Step 2 (milestone, controller with the headset):** `cargo run --example hardware_check -- 10 5` (ten rounds of 5 s, no port) → 10 of 10; `uv run pytest -q -m hardware` → all pass; results added to `docs/macos-connection.md` with the date.
- [ ] **Step 3:** All checks: `cargo fmt --check`; clippy; `cargo test --all-features`; `uv run pytest -q`; ruff check and format; `mkdocs build --strict`. Push; CI green on four platforms.
- [ ] **Step 4:** Commit: `docs: native macOS connection`.
