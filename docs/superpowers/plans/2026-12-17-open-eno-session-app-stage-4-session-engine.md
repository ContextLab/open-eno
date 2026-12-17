# Session App Stage 4 (Session Engine and Saved Sessions, on Replays) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The app's backend runs a whole session from a recorded file played as if it were the headset: baseline, states, task labels and markers, a lost and regained link, the session folder of design section 10, the Log built from those folders, and CSV export.

**Architecture:** The engine is a thread in `app/src-tauri/` that owns a real `open_eno::headset::Headset`. In this stage the headset's `Transport` is a `ReplayTransport` that reads a recording's `raw.bin` at a chosen speed, so the bytes take the same path a live link's will: the library's reader thread, its recorder, its chunks, then the `Analyzer` once a second. The engine writes the session's files itself, hands every event to a sink (in the app, `emit` to the page; in direct tests, a channel) and never waits for the page. The Log, the summary and the CSV are plain functions over session folders.

**Tech Stack:** Rust 1.100; `tauri` 2.13.1 (newest stable on crates.io, checked 2026-12-17; no plugin); the `open-eno` library crate by path with feature `analysis`; `serde`, `serde_json`. No new crate: CSV and UTC dates are written by hand. Page side: plain ES modules, self-test only.

**Spec:** `docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md`, sections 2 (goals 4, 7, 8; anti-goals), 3, 5, 6 ("Baseline", "State", "Usable signal"), 9 (what the screens will ask for), 10, 11, 12 ("Engine") and 13.

Needs stage 2 (the `Analyzer`, `examples/bin_to_recording.rs`) and stage 3 (`Metrics.areas`, `AreaWeights::shipped().model`) complete. Not in this plan, each a later plan: a live headset (`find_headsets`, `connect`, the Fit screen's faster contact values), sound, the screens and the "Open a recording" menu item, signing.

## Global Constraints

- No stand-in or mock objects in tests. The engine is driven by real recorded files in `tests/fixtures/` and by synthesized signals with known answers that are encoded as packets and written through the library's real `RecordingWriter`; the app tests start the real app binary through the self-test harness of stage 1. A channel that collects the engine's events is the engine's real output, not a stand-in.
- Never weaken a test to make it pass. If the code disagrees with a number here, find out which of the code or the plan is wrong and say so in the report; never move a number, widen a tolerance, skip or delete a test.
- The committed worn recording (`worn_cues_40s.bin`) has 0 usable segments of 38 under the provisional thresholds. A test on it asserts what it really yields: 39 lines, no index, no state, baseline never closed, A2 off. Cases that need readings use synthesized recordings. The thresholds are provisional (design section 13 item 3) and every document that shows a state says so.
- The app and the library make no network connection. The content security policy in `app/src-tauri/tauri.conf.json` and `capabilities/default.json` (`core:default` only) stay as they are; no Tauri plugin is added; nothing is fetched at run time.
- No recorded data, and nothing derived from it, leaves the machine. The engine writes only under the sessions folder and to the CSV path it is given.
- No file in the repository holds a user name, a home-directory path, an email address or a headset's Bluetooth address. `session.json` never stores the path of a replayed recording. Tests write only under the system temporary directory or the self-test folder, never the user's Documents.
- The only byte ever written to a headset is `0xAA`. This plan opens no headset. `ReplayTransport::write_start_byte` writes nothing anywhere.
- The engine does not depend on the page: a covered or hidden window gets no animation frames, but events, timers and files carry on (`docs/app/webview-proof.md`). No engine step waits for an answer from the page.
- The design's numbers, verbatim: baseline "60 s by default"; states "focused, calm, neither, no reading"; "A second with too little usable signal gets no index and no state. It is counted and shown as 'no reading', never filled in"; "Computed states are not markers; they are in `metrics.jsonl`"; "each stretch is its own recording in a numbered subfolder (`part-01`, `part-02`, ...)"; "With saving switched off nothing is written and the session does not appear in the Log"; "A recording opened for replay ... is shown as a session but saves nothing new"; "The Log is built by reading these folders. There is no database"; "CSV export writes one row per task stretch".
- Wording: text says what was computed, never that a mental state was measured. Every sentence a user can read (error messages, the `Info.plist` line, the documentation page) is a draft listed in the report for the owner to approve.
- These keep passing. Library: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`, `cargo build` (no features), `uv run pytest`, `uv run ruff check .`, `uv run ruff format --check .`, `uv run --group docs mkdocs build --strict`. App, from `app/src-tauri/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test -- --test-threads=1`. If a fix changes anything, run all of them again. Quick loop: `cargo test --test engine` in `app/src-tauri/`.
- Documentation is updated when behaviour it describes changes. Pages under `docs/` (outside `docs/superpowers/`) use only `bash`, `python` or `text` code fences; this stage adds `text` and `bash` only. Markdown tables use the minimum separator `|-|-|`.

## Builder's calls

The design leaves these open (section 14), is silent, or cannot be met in this stage. Each was decided by the writer and may be changed by the owner.

|Choice|Decision|Reason|
|-|-|-|
|How a replay drives the engine|A `Transport` that plays `raw.bin`; the engine holds a real `Headset`|"One engine runs both a live headset and a replayed recording, behind the same interface" (section 5); the live plan then changes only where the transport comes from|
|Two kinds of replay|`open_replay` (the design's command) shows a recording as a session and saves nothing. A second, self-test-only command, `selftest_source`, plays recordings in the role of the link, so saving and reconnection can be tested without a headset|Section 10 forbids saving for the first; this stage must test saving|
|Layout of the folder|One recording: its five files lie in the session folder beside `session.json` and `metrics.jsonl`. When the link comes back, the first recording's files are moved into `part-01` and the new one starts in `part-02`|The literal reading of section 10 ("in a file beside it"; "if the link was lost and came back, each stretch is its own recording in a numbered subfolder"). The design does not say where a single recording lies; see the report|
|Session timeline|Sample positions at 250 a second from the session's first sample; a part's first position is the previous part's end plus the gap. Task times come from marker samples, never from the wall clock|A replay at 16 times speed and a live session then give the same files|
|User pause|None. The only pause is a lost link|Section 9 has no pause control|
|Tasks while the link is lost|`switch_task` and `add_marker` are refused with a sentence|A marker needs a sample to sit on, and the recording is closed|
|Planned length|Counted from the session's start, baseline included; the engine ends the session at that second|Simplest reading of "a chosen length"|
|Marker texts|`session start`, `baseline end`, `task: <label>` (or `task: (none)`), `marker: <text>`, `session end`|The design names the events, not the texts|
|`baseline end` marker|Placed when the engine learns the baseline closed; the exact second is `baseline_end_s` in `session.json`|The recorder marks only at its newest sample|
|No `session end` marker when the source ends or the link is lost for good|The end is in `session.json` only|The recording is already closed|
|A fifth event, `session`|Phase, timers and time in each state, once a second and at every change|The design's four events cannot say that a session ended by itself or is waiting for the link|
|`contact` event rate|Once a second, from the analyzer's line|The design says "a few times a second"; the analyzer classifies 2 s segments once a second. A faster value is the Fit screen's (live plan)|
|`trace` event|Every 0.5 s: 25 points per channel, each the mean of 5 filtered samples|"Down-sampled signals for the small traces"; 100 numbers an event|
|A command the design does not list|`load_settings`|The page cannot otherwise read what `save_settings` stored|
|Settings|`sessions_dir`, `mains_hz`, `baseline_s`, `save_sessions`, as JSON in the app's configuration folder|Section 14|
|Dates|UTC in folder names and the CSV; grouping by local day is done by the page|No time-zone dependency in the backend|
|CSV path|`export_csv` takes a path, or writes into the sessions folder when given none|A save dialog needs a plugin; the screens plan decides|
|Where the engine lives|A library target `open_eno_app` in `app/src-tauri/` beside the binary|Direct Rust tests and an example can then use it|
|State seconds|A line is `baseline` while the baseline is open, else its state, else `unassigned` (Record only); `no_index` counts every line without an index, whatever its phase|The Summary's four states plus what the anti-goal requires: a session with an unusable signal says so in numbers|

## Review Focus

1. The sessions folder cannot be written, or is removed during a session: starting fails with a sentence and leaves nothing half-made; later the session carries on and says, in every `session` event and in the summary, that it is not being saved. Task 3.
2. Commands out of order: start while a session runs, switch or end with none, end twice, switch while the link is lost. Each is refused with a sentence; none panics or leaves a thread behind. Tasks 3, 4 and 6.
3. A task label or marker that is empty, 500 characters long, or holds a comma, a quote or a line break: trimmed, refused or quoted, and the CSV still parses. Tasks 3 and 5.
4. A sessions folder holding other things: a folder that is no session, a `session.json` that is not JSON, a last line of `metrics.jsonl` cut short by a crash, the move into `part-01` interrupted half-way. The Log lists every good session and names what it skipped. Tasks 4 and 5.
5. `read_session` with an id such as `../x` or an absolute path: refused; nothing outside the sessions folder is read. Task 5.

---

### Task 1: Library link, session file types, settings

**Files:**
- Modify: `app/src-tauri/Cargo.toml` (`[lib] name = "open_eno_app"`, `path = "src/lib.rs"`; dependency `open-eno = { path = "../..", features = ["analysis"] }`), `app/src-tauri/Cargo.lock`, `app/src-tauri/src/main.rs` (use the library target), `src/analysis/state.rs` (add `Deserialize` to `SessionKind` and `State`), `app/src-tauri/Info.plist` (`NSDocumentsFolderUsageDescription`, draft: `open-eno saves your sessions in a folder in Documents.`)
- Create: `app/src-tauri/src/lib.rs`, `app/src-tauri/src/session_files.rs`, `app/src-tauri/src/settings.rs`, `app/src-tauri/tests/common/mod.rs`
- Test: `app/src-tauri/tests/session_files.rs`

**Interfaces:**
- Produces (`session_files`), all `Debug, Clone, PartialEq, Serialize, Deserialize`, field names as written, enums in snake case:
  - `pub struct SampleRef { pub part: u32, pub sample: u64 }` (`part` counts from 1; `sample` is the index in that part's recording)
  - `pub struct TaskStretch { pub label: Option<String>, pub start: SampleRef, pub start_s: f64, pub end: Option<SampleRef>, pub end_s: Option<f64> }` (`_s` values are seconds on the session timeline)
  - `pub struct Part { pub dir: String, pub began_unix: f64, pub first_session_sample: u64, pub samples: Option<u64>, pub lost: Option<u64> }` (`dir` is `"."` or `"part-NN"`)
  - `pub enum EndedBy { User, PlannedLength, SourceEnded }`
  - `pub struct StateSeconds { pub baseline: u64, pub focused: u64, pub calm: u64, pub neither: u64, pub no_reading: u64, pub unassigned: u64, pub no_index: u64 }` (also `Default, Copy`)
  - `pub struct SessionFile { pub format: String, pub version: u32, pub id: String, pub kind: SessionKind, pub started_unix: f64, pub planned_s: Option<u32>, pub actual_s: Option<f64>, pub finished: bool, pub ended_by: Option<EndedBy>, pub app_version: String, pub library_version: String, pub model: String, pub analysis: serde_json::Value, pub sound: serde_json::Value, pub source: String, pub baseline_end_s: Option<u64>, pub seconds: Option<StateSeconds>, pub parts: Vec<Part>, pub tasks: Vec<TaskStretch> }` (`format` is `open-eno-session`, `version` 1; `analysis` is the analyzer's `Config` as serialised, which holds the state rule's numbers; `source` is `replay` or `headset`)
- Produces: `pub const RECORDING_FILES: [&str; 5]` (the library's `record::FILES`); `pub fn session_id(started_unix: f64, kind: SessionKind) -> String` (`2026-12-17T19-02-21Z-focus`; kinds `focus`, `meditation`, `record-only`); `pub fn utc(unix: f64) -> String` (`2026-12-17T19:02:21Z`); `pub fn new_folder(sessions_dir: &Path, id: &str) -> io::Result<(String, PathBuf)>` (creates `<sessions_dir>/<id>`, or `<id>-2`, `-3`, ... when it exists; returns the id used); `pub fn write_session(folder: &Path, session: &SessionFile) -> io::Result<()>` (pretty JSON to `session.json.tmp`, then rename); `pub fn read_session_file(folder: &Path) -> Result<SessionFile, String>`; `pub struct MetricsLog` with `pub fn create(folder: &Path) -> io::Result<MetricsLog>` and `pub fn append(&mut self, line: &Metrics) -> io::Result<()>` (one JSON line, flushed); `pub fn read_metrics(folder: &Path) -> io::Result<Vec<serde_json::Value>>` (a last line that does not parse is left out; any other is an error).
- Produces (`settings`): `pub struct Settings { pub sessions_dir: Option<String>, pub mains_hz: u32, pub baseline_s: u32, pub save_sessions: bool }` (`Default`: `None`, 60, 60, `true`); `pub struct Places { pub settings_file: PathBuf, pub default_sessions_dir: PathBuf }`; `pub fn load(places: &Places) -> Settings` (a missing or unreadable file gives the default); `pub fn save(places: &Places, settings: &Settings) -> Result<Settings, String>` (refuses `mains_hz` other than 50 or 60, `baseline_s` outside 10 to 600, and a `sessions_dir` that is not absolute or exists and is not a folder); `pub fn sessions_dir(places: &Places, settings: &Settings) -> PathBuf`.
- Produces (`tests/common/mod.rs`, begins `#![allow(dead_code)]`): `#[path = "../../../../tests/common/signals.rs"] pub mod signals;` (the library's own test signals; that file's `use super::fixture` finds the next item); `pub fn fixture(name: &str) -> Vec<u8>` (a file of the repository's `tests/fixtures/`); `pub struct TempDir` (as the library's `tests/common/temp.rs`); `pub fn packets(rows: &[[f64; 4]], first_counter: u16) -> Vec<u8>`; `pub fn recording(dir: &Path, bytes: &[u8])` (`RecordingWriter::create(dir, None, 1_795_000_000.0)`, the bytes written 400 at a time each 0.08 s later, `close`).

`packets`: per row 20 bytes: `62 53`, the counter (`first_counter` plus the row number, wrapping) as two bytes big-endian, then for each channel in row order the count `round(µV / MICROVOLTS_PER_COUNT)` as three bytes big-endian two's complement followed by the tag `0x10 + channel`.

- [ ] **Step 1: Prove the link first.** Add the dependency and the `[lib]` target with an empty `lib.rs`; `cargo build` and `cargo test --test build` in `app/src-tauri/`. Expected: builds; the library's own lock file and `cargo package --list --allow-dirty` at the repository root are unchanged. (The library also declares a `cdylib`; if that breaks the app's build, stop and report with the error.)

- [ ] **Step 2: Write the failing tests** in `tests/session_files.rs`:
  - `packets_decode_to_the_rows_they_were_made_from`: `packets(&signals::steady(4), 0)` through `open_eno::packet::Decoder` (`push`, then `finish`): 1000 samples, none lost, every value within 0.003 µV of its row.
  - `ids_and_dates_are_utc`: `session_id(1_797_534_141.0, SessionKind::Focus)` is `"2026-12-17T19-02-21Z-focus"`, with `RecordOnly` it ends `-record-only`; `utc(1_797_534_141.9)` is `"2026-12-17T19:02:21Z"`; `utc(951_782_400.0)` is `"2000-02-29T00:00:00Z"`.
  - `a_second_session_in_the_same_second_gets_its_own_folder`: two `new_folder` calls with one id give `<id>` and `<id>-2`, both existing.
  - `a_session_file_round_trips_and_is_replaced_whole`: write, read back `==`; write again with `finished: true`; no `session.json.tmp` is left; the JSON text has the keys `kind`, `planned_s`, `actual_s`, `sound`, `app_version`, `model`, `analysis`, `tasks`, `parts`.
  - `a_cut_last_line_is_left_out_and_a_cut_middle_line_is_an_error`: append three real lines (from `Analyzer` on `signals::steady(5)`), then add `{"second":4,"usab` by hand: `read_metrics` gives 3; with that text inserted as line 2 instead it is an error.
  - `settings_are_checked_and_kept`: `load` with no file is the default; `save` then `load` round-trips; `mains_hz: 55`, `baseline_s: 5`, `sessions_dir: Some("relative/path")` and a `sessions_dir` that is an existing file are each refused with a sentence and leave the stored file as it was.

- [ ] **Step 3: Run them.** `cargo test --test session_files`. Expected: FAIL.

- [ ] **Step 4: Implement.** `utc` turns days since 1970 into a civil date with integer arithmetic (no crate).

- [ ] **Step 5: Run the tests.** Expected: PASS, 6 tests.

- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add app/src-tauri src/analysis/state.rs
git commit -m "app: library link, session file types and settings"
```

### Task 2: A recording played as the link

**Files:**
- Create: `app/src-tauri/src/source.rs`, `app/src-tauri/src/say.rs`
- Modify: `app/src-tauri/src/lib.rs`
- Test: `app/src-tauri/tests/source.rs`

**Interfaces:**
- Consumes: `open_eno::transport::Transport`, `open_eno::headset::{Headset, Wait}`, `open_eno::error::Error`, `open_eno::replay::{replay, read_recording}`; `packets`, `recording`, `fixture`, `TempDir`.
- Produces: `pub struct ReplayTransport` with `pub fn open(recording: &Path, speed: f64) -> Result<ReplayTransport, String>`, implementing `Transport`.
- Produces: `pub struct ReplaySpec { pub parts: Vec<PathBuf>, pub speed: f64, pub gap_s: f64, pub as_link: bool }`; `pub struct Link { pub headset: Headset, pub gap_samples: u64, pub began_unix: f64 }`; `pub enum Next { Link(Link), Wait(String), Finished }`; `pub struct Source` with `pub fn replay(spec: ReplaySpec) -> Result<Source, String>` (refuses no parts, a speed outside 1.0 to 100.0, a negative gap, a part that `open_eno::replay::replay` refuses), `pub fn next(&mut self) -> Next`, `pub fn kind(&self) -> &'static str` (`"replay"`), `pub fn may_save(&self) -> bool` (`as_link`).
- Produces (`say`): `pub fn say(error: &Error) -> String`, drafts for the owner:

|Error|Sentence|
|-|-|
|`NoHeadset`|`No paired enophone was found. Pair the headset in System Settings, Bluetooth, then try again.`|
|`SeveralHeadsets(names)`|`Several enophones are paired (<names, comma separated>). Choose one.`|
|`NotReady(_)`|`The headset is in pairing mode. Switch it off, switch it on normally and connect again.`|
|`OpenError(m)`|`The headset could not be opened: <m>.`|
|`NoData`|`The headset was opened but sent nothing for 5 seconds. Switch it off and on, then connect again.`|
|`Disconnected(r)`|`The connection to the headset was lost: <r>.`|
|`Closed(m)`|`<m>.`|

`ReplayTransport`: `open` checks the folder with `open_eno::replay::replay(dir, false, 25)` and opens `raw.bin`. `read`: the bytes due are `5000 × speed × seconds since the first read`, rounded down; it returns up to `buf.len()` of those not yet given, waiting up to `timeout` for the next 20; at the end of the file it returns `Err(Error::Disconnected("the recording ended".into()))`. `write_start_byte` writes nothing, succeeds once and refuses a second call with `OpenError`. `close` does nothing. `describe` is `replay of <the folder's name>`.

`Source::next`: the first call starts a `Headset` on part 1 (`gap_samples` 0). After a link has ended, calls return `Wait("Waiting for the signal to come back.")` until `gap_s / speed` seconds of wall time have passed, then the next part with `gap_samples = round(gap_s × 250)`; with no part left, `Finished`. A `Headset::start` error is `Wait(say(&e))`. `began_unix` is the wall clock at the start.

- [ ] **Step 1: Write the failing tests** in `tests/source.rs`. `worn_dir()` is `recording(dir, &fixture("worn_cues_40s.bin"))`.
  - `the_headset_on_a_replay_gives_the_recorded_samples_then_a_lost_link`: `Headset::start(Box::new(ReplayTransport::open(&worn, 50.0)?))`, `stream(6000)` read to its end: the rows of all chunks equal `read_recording(&worn).data` (9996 rows); the last item is `Err(Error::Disconnected(_))` whose text contains `the recording ended`.
  - `a_recording_made_through_the_replayed_link_is_the_same_bytes`: the same, with `headset.record(&out, None)` called straight after `start`; after the stream ended, `out/raw.bin` equals `worn/raw.bin` byte for byte and `read_recording(&out).meta.samples == 9996`.
  - `the_pace_follows_the_speed`: at speed 20 the 40 s recording takes between 1.8 and 3.5 s of wall time from the first chunk to the end; at speed 1 the first 2 s of wall time give between 400 and 600 samples.
  - `the_start_byte_goes_nowhere_and_only_once`: `write_start_byte` twice: `Ok`, then `Err(OpenError(_))`; `worn/raw.bin` is unchanged in length and content.
  - `parts_follow_each_other_after_the_gap`: two parts, speed 50, `gap_s` 10: `next` gives a link; once its stream has ended, `Wait` for at least 0.15 s, then a link with `gap_samples == 2500`, then, after that one ended, `Finished`.
  - `a_folder_that_is_no_recording_is_refused`: an empty folder, and a folder with `raw.bin` but no `meta.json`: `Source::replay` is `Err` with a sentence naming the folder's name, not its full path.
  - `every_error_has_a_sentence`: `say` of each variant equals the table's sentence for it (with `names` `["A", "B"]`, `m` and `r` `"x"`), and none contains the text `Error`.

- [ ] **Step 2: Run them.** `cargo test --test source`. Expected: FAIL.

- [ ] **Step 3: Implement.**

- [ ] **Step 4: Run the tests.** Expected: PASS, 7 tests.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app/src-tauri
git commit -m "app: a recording played as the link, through the library's own headset"
```

### Task 3: The engine: one session on one link

**Files:**
- Create: `app/src-tauri/src/engine.rs`, `app/src-tauri/src/summary.rs`
- Modify: `app/src-tauri/src/lib.rs`
- Test: `app/src-tauri/tests/engine.rs`, `app/src-tauri/tests/summary.rs`

**Interfaces:**
- Consumes: Tasks 1 and 2; `open_eno::analysis::pipeline::{Analyzer, Config, Metrics}`, `filter::{Chain, Mains}`, `quality::Contact`, `areas::AreaWeights`.
- Produces (`summary`): `pub enum Category { Baseline, Focused, Calm, Neither, NoReading, Unassigned }`; `pub fn category(line: &serde_json::Value) -> Category` (`in_baseline` true: `Baseline`; else by `state`: `"focused"`, `"calm"`, `"neither"`, `"no_reading"`; `null`: `Unassigned`); `pub fn count(lines: &[serde_json::Value]) -> StateSeconds` (`no_index` counts lines whose `focus` is `null`); `pub struct Longest { pub focused: u64, pub calm: u64 }` and `pub fn longest(lines: &[serde_json::Value]) -> Longest` (longest run of consecutive lines); `pub struct TaskTotals { pub label: Option<String>, pub stretches: u32, pub seconds: f64, pub state: StateSeconds }`; `pub fn by_stretch(tasks: &[TaskStretch], lines: &[serde_json::Value], total_s: f64) -> Vec<(f64, StateSeconds)>` (per stretch its length and counts; an open stretch ends at `total_s`; the line of second `n` belongs to the stretch that holds session time `n − 1`, lines before the first stretch's start to the first); `pub fn by_task(...same arguments...) -> Vec<TaskTotals>` (stretches with the same label added up, in order of first appearance).
- Produces (`engine`), serialised in snake case:
  - `pub struct StartArgs { pub kind: SessionKind, pub planned_s: Option<u32>, pub task: Option<String>, pub save: bool, pub sound: Option<serde_json::Value> }` (`Deserialize`)
  - `pub struct SessionStarted { pub id: String, pub saved: bool, pub folder: Option<String>, pub baseline_s: u32, pub model: String }`
  - `pub struct MarkerPlaced { pub part: u32, pub sample: u64, pub session_s: f64 }`
  - `pub struct SessionSummary { pub id: String, pub saved: bool, pub folder: Option<String>, pub save_error: Option<String>, pub actual_s: f64, pub ended_by: EndedBy, pub baseline_end_s: Option<u64>, pub seconds: StateSeconds, pub longest_s: Longest, pub parts: u32, pub tasks: Vec<TaskTotals> }`
  - `pub enum LinkState { Connected, Lost, Reconnecting, Ended }`; `pub struct LinkEvent { pub state: LinkState, pub reason: Option<String>, pub part: u32 }`
  - `pub struct ContactEvent { pub second: u64, pub contact: Option<[Contact; 4]> }` (order A2, A1, C4, C3)
  - `pub struct TraceEvent { pub first_sample: u64, pub samples_per_point: u32, pub points: Vec<[f32; 4]> }`
  - `pub enum Phase { Baseline, Running, Reconnecting, Ended }`; `pub struct SessionEvent { pub id: String, pub phase: Phase, pub second: u64, pub task: Option<String>, pub task_s: f64, pub seconds: StateSeconds, pub saved: bool, pub save_error: Option<String>, pub ended_by: Option<EndedBy> }`
  - `pub enum Event { Link(LinkEvent), Contact(ContactEvent), Trace(TraceEvent), Metrics(Box<Metrics>), Session(SessionEvent) }` with `pub fn name(&self) -> &'static str` (`"link"`, `"contact"`, `"trace"`, `"metrics"`, `"session"`); `pub type Sink = Box<dyn Fn(Event) + Send>;`
  - `pub struct Engine` with `pub fn start(source: Source, args: StartArgs, settings: &Settings, sessions_dir: &Path, sink: Sink) -> Result<(Engine, SessionStarted), String>`, `pub fn switch_task(&self, label: Option<String>) -> Result<TaskStretch, String>`, `pub fn add_marker(&self, text: String) -> Result<MarkerPlaced, String>`, `pub fn end(&self) -> Result<SessionSummary, String>`, `pub fn wait(&self) -> SessionSummary` (blocks until the session has ended, however it ended), `pub fn is_running(&self) -> bool`.

The rules:

1. `start` takes the first link from the source (`Next::Wait` or `Finished` here is an `Err` with the reason). `saved` is `args.save && source.may_save()`. When saved it makes the folder (`new_folder`), calls `headset.record(folder, None)` before anything else (the first recording of a connection begins at the connection's first byte, so its sample numbers are the stream's), marks `session start` and `task: <label>`, writes `session.json` with `finished: false`, and creates `metrics.jsonl`. Any failure here is an `Err` with a sentence, and a folder this call made is removed. Then it opens `headset.stream(6000)` and starts the engine thread. The analyzer is `Analyzer::new(config)` with `Config::new(kind)` changed by `settings.mains_hz` and `settings.baseline_s`.
2. The thread takes chunks with `next_timeout(100 ms)`, answers commands between them, and gives each chunk to `push_chunk` with `first_sample` moved by the part's `first_session_sample`. Each `Metrics` line is appended to `metrics.jsonl` (when saved), then sent as `Metrics`, `Contact` (its `second` and `contact`) and `Session`. The same chunks go through four `Chain::eeg` filters of the engine's own (restarted after a gap) for `Trace`: one event per 125 samples, 25 points, each the mean of 5 consecutive filtered samples.
3. Phase is `Baseline` until a line with `in_baseline: false` arrives. At that line the engine marks `baseline end` and stores `baseline_end_s` (that line's second minus 1).
4. A marker is placed with `RecordingHandle::mark`, which returns its sample; with saving off the position is `headset.sample_index()` and nothing is written. `add_marker` trims the text, refuses an empty one, one longer than 60 characters or one with a control character, and marks `marker: <text>`. `switch_task` trims the label (an empty one is no label), applies the same limits, does nothing and returns the current stretch when the label is the current one, and otherwise marks `task: <label>` (or `task: (none)`), ends the current stretch at that sample and begins the next there. `session.json` is rewritten after every change of tasks, parts or baseline.
5. The session ends when `end` is called (`User`), when a line's second reaches `planned_s` (`PlannedLength`), or when the link is lost and the source is `Finished` (`SourceEnded`; Task 4 adds reconnection). For the first two the engine marks `session end`, then `headset.close()`, then takes the recording's `Meta`. In every case it then reads the stream to its end so that each complete recorded second has its line, closes the last stretch at the part's last sample, writes `session.json` with `finished: true`, `ended_by`, `actual_s` (session samples divided by 250), `seconds` and the part's `samples` and `lost`, and sends `Session` with phase `Ended` and `Link` with state `Ended`. With saving off, the part's length is the end of the last chunk read.
6. A failed write to `metrics.jsonl` or `session.json`, or a recording that closed with an error, does not stop the session: the first such error becomes `save_error`, a sentence naming the file, in every later `Session` event and in the summary.
7. After the end, `switch_task` and `add_marker` are `Err("No session is running.")`; `end` and `wait` return the same summary again.

- [ ] **Step 1: Write the failing tests of `summary`** in `tests/summary.rs`. `lines()` is the real analyzer's output for `signals::stepped()` with `Config::new(SessionKind::Focus)`, each line through `serde_json::to_value` (stage 2 Task 7 pins its states: none for seconds 1 to 60, neither 61 to 64, focused 65 to 113, neither 114 to 160).
  - `seconds_in_each_state`: `count` is `{baseline: 60, focused: 49, calm: 0, neither: 51, no_reading: 0, unassigned: 0, no_index: 5}` (seconds 1 to 5 have no index); `longest` is `{focused: 49, calm: 0}`.
  - `record_only_is_unassigned_after_the_baseline`: the same signal with `RecordOnly`: `{baseline: 60, unassigned: 100}`, the rest 0 but `no_index: 5`.
  - `two_tasks_share_the_session`: stretches `write` from 0.0 to 90.0 and `read` from 90.0, open, with `total_s` 160.0: `by_task` gives `write`: 90.0 s, `{baseline: 60, neither: 4, focused: 26, no_index: 5}`, and `read`: 70.0 s, `{focused: 23, neither: 47}`.
  - `a_label_used_twice_is_added_up`: `write` 0 to 40, `read` 40 to 100, `write` 100 to 160: `write` has `stretches: 2`, 100.0 s, `{baseline: 40, focused: 14, neither: 46, no_index: 5}`; `read` 60.0 s, `{baseline: 20, neither: 4, focused: 36}`.
  - `a_boundary_inside_a_second`: `write` 0 to 90.4, `read` from 90.4: the line of second 91 (session time 90.0) is `write`'s: `write` has `focused: 27`.

- [ ] **Step 2: Write the failing tests of the engine** in `tests/engine.rs`. Helpers: `stepped_dir()` is `recording(dir, &packets(&signals::stepped(), 0))`; `link(parts, gap_s)` is `Source::replay` at speed 50 with `as_link: true`; `run(source, args)` starts the engine with default settings, a fresh sessions folder and a sink that sends every event into a `std::sync::mpsc` channel, and returns the engine, the folder and the receiver; `args(kind)` has `save: true` and nothing else set.
  - `a_focus_session_gives_the_known_states_and_the_folder_of_the_design`: `stepped_dir()`, `Focus`, task `write`; `wait()`. The summary: `ended_by: SourceEnded`, `actual_s` 160.0, `seconds` `{baseline: 60, focused: 49, neither: 51, no_index: 5}`, `longest_s.focused` 49, `baseline_end_s` 60, `parts` 1, `save_error` none. The folder holds exactly `raw.bin`, `meta.json`, `markers.jsonl`, `clock.jsonl`, `recording.bdf`, `session.json`, `metrics.jsonl` and no subfolder. `metrics.jsonl` has 160 lines, `second` 1 to 160; `state` is `null` for 1 to 60, `"neither"` 61 to 64, `"focused"` 65 to 113, `"neither"` 114 to 160; every line from second 6 has `band_power`, `focus`, `calm` and `areas` (five values a band); line 60 has `baseline.focus.median` within 1e-3 of `0.201736`. `open_eno::replay::read_recording(folder)` gives 40000 rows, none lost, and markers `session start`, `task: write`, `baseline end`, in that order, with no `session end`. `session.json`: `finished`, `kind` `"focus"`, `model` `"fsaverage-eloreta-5areas-1"`, `source` `"replay"`, `analysis.numbers.enter_sd` 1.0, `analysis.baseline_seconds` 60, one part with `dir` `"."`, `samples` 40000, one task `write` whose `start.sample` is the `task: write` marker's sample and whose `end_s` is 160.0, and no string in the file contains the recording's path. The events: 160 `metrics` in order, equal as JSON to the file's lines; 160 `contact`; 320 `trace` of 25 points each, every value finite and below 100 in size; the last `session` has phase `ended`.
  - `the_user_ends_the_session`: `end()` once the `metrics` event of second 70 has arrived: `ended_by: User`; the last marker is `session end`; `meta.finished`; `recording.bdf` exists; the lines number `meta.samples / 250` rounded down and are at least 70; `actual_s` is `meta.samples / 250`; `end()` again returns an equal summary; `switch_task` then is `Err("No session is running.")`.
  - `a_planned_length_ends_the_session`: `planned_s: Some(70)`: `ended_by: PlannedLength`, at least 70 lines, `session.json` has `planned_s` 70 and `actual_s` of at least 70.0.
  - `tasks_and_markers_are_placed_on_samples`: after second 70 `switch_task(Some(" read ".into()))`, then `switch_task(Some("read".into()))`, then `add_marker("door".into())`, then `end()`. Two stretches, `write` and `read`; the first ends where the second starts; that sample is the `task: read` marker's and is at least 17500; the second `switch_task` returned the same stretch and wrote no marker; `markers.jsonl` has `marker: door`; the stretches' lengths add up to `actual_s`.
  - `labels_and_markers_are_checked`: `add_marker("  ")`, a 61-character text and `"a\nb"` are each `Err`; `switch_task(Some("x".repeat(500)))` is `Err`; `switch_task(Some("a, \"b\"".into()))` is `Ok`; `switch_task(None)` marks `task: (none)`. No refused call wrote a marker.
  - `saving_off_writes_nothing`: `save: false`: the sessions folder holds nothing afterwards; `saved` is false in `SessionStarted`, in every `session` event and in the summary; 160 `metrics` events with the same states; the summary's `seconds` equal the first test's.
  - `a_replay_opened_for_viewing_saves_nothing_even_when_asked`: `as_link: false`, `save: true`: as the test before.
  - `the_worn_recording_has_no_reading_and_says_so`: `recording(dir, &fixture("worn_cues_40s.bin"))`, `Focus`: 39 lines; no line has `focus`, `band_power`, `areas`, `state` or `links`; `usable_fraction` 0.0 throughout; `contact[0]` (A2) is `"off"` from second 2; the summary: `seconds` `{baseline: 39, no_index: 39}`, `baseline_end_s` none, `actual_s` 39.984; the folder's recording reads back as 9996 rows.
  - `samples_lost_inside_a_recording_are_no_reading`: the packets of `stepped()` with packets 30000 up to 37500 left out, as one recording: 160 lines; `"no_reading"` for seconds 125 to 155, `"neither"` for 121 to 124 and 156 to 160; `meta.lost` 7500; `seconds` `{baseline: 60, focused: 49, neither: 20, no_reading: 31, no_index: 36}`.
  - `a_real_damaged_stream_goes_through`: the bytes of the library tests' `damaged_capture` (rebuilt here from `fixture("worn_cues_40s.bin")` with the same cuts: packets 1000 to 1002 and 30 bytes inside packet 5000, the first packet at byte 7): the session ends, the lines number `meta.samples / 250` rounded down, `second` runs without a break, no line has an index.
  - `a_sessions_folder_that_cannot_be_made_is_said_at_the_start`: the sessions folder path is an existing file: `start` is `Err` with a sentence holding the folder's name, and the file is unchanged. With `save: false` the same call succeeds.
  - `a_folder_removed_during_the_session_is_said_and_the_session_goes_on`: `remove_dir_all(folder)` once second 20 has arrived: the session runs to its end with 160 `metrics` events; `save_error` is `Some` in the summary and in the last `session` event; nothing panicked.

- [ ] **Step 3: Run them.** `cargo test --test summary --test engine`. Expected: FAIL.

- [ ] **Step 4: Implement** `summary`, then the engine by rules 1 to 7. Commands reach the thread over a channel, each with its own reply channel.

- [ ] **Step 5: Run the tests.** Expected: PASS, 5 and 12 tests, in under a minute. A wrong second here means the code or this plan is wrong; find which and report it.

- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add app/src-tauri
git commit -m "app: the session engine on a replayed link: baseline, states, tasks, markers, the session folder"
```

### Task 4: A lost link, reconnection and parts

**Files:**
- Modify: `app/src-tauri/src/engine.rs`, `app/src-tauri/src/session_files.rs`
- Test: `app/src-tauri/tests/reconnect.rs`

**Interfaces:**
- Consumes: Task 3.
- Produces (`session_files`): `pub fn move_into_part_01(folder: &Path) -> io::Result<()>` and `pub fn finish_move(folder: &Path) -> io::Result<bool>` (true when it had something to finish).

The rules, replacing "the link is lost and the source is `Finished`" of Task 3 rule 5:

1. When the stream gives `Err(Disconnected)`, the engine reads what is left of the stream, takes the recording's `Meta` (the library has already closed it properly), stores the part's `samples` and `lost`, sends `Link { state: Lost, reason: Some(say(&e)), part }` (for a replay source the reason is `The recording ended.`) and `Session` with phase `Reconnecting`, and rewrites `session.json`.
2. While reconnecting it asks `source.next()` four times a second. `Wait(reason)`: `Link { state: Reconnecting, reason }`, at most once a second. `Finished`: the session ends with `SourceEnded`. `Link(link)`: a new part.
3. A new part `k`: `first_session_sample` is the previous part's plus its `samples` plus `link.gap_samples`. When saved: if the previous part's `dir` is `"."`, `move_into_part_01`, which creates `part-01` and renames into it `markers.jsonl`, `clock.jsonl`, `recording.bdf` (if there), `meta.json` and `raw.bin`, in that order, and the part's `dir` becomes `"part-01"`; then `headset.record(folder/part-NN, None)`, the marker `task: <current label>` at its start, and `session.json` rewritten with the new part and its `began_unix`. The current stretch carries on across the gap. Then `Link { state: Connected, part: k }` and the phase the session was in.
4. The analyzer is the same one throughout: the positions between the parts were never given, so it reports them as lost, and the seconds of the gap come out as lines with no index when the next part's first chunk arrives. Nothing is filled in.
5. While reconnecting, `switch_task` and `add_marker` are `Err("The headset is not connected. Try again when the signal is back.")`; `end` ends the session with `User`, and `actual_s` reaches to the end of the last part.
6. `finish_move`: when `folder` holds `part-01` and any of the five recording files, it renames those into `part-01` (the move was interrupted; `raw.bin` moves last, so a folder still holding it has every file either here or there).

- [ ] **Step 1: Write the failing tests.** `two_parts()` is `stepped()` cut in two recordings: samples 0 to 29999 and samples 37500 to 39999 (the second made with `packets(.., 4000)`), played with `gap_s: 30.0`, so that the session timeline is `stepped()` with positions 30000 to 37499 missing.
  - `a_lost_link_makes_a_second_part_and_the_gap_is_no_reading`: `Focus`, `wait()`. The folder holds `session.json`, `metrics.jsonl`, `part-01` and `part-02` and none of the five recording files itself. `read_recording` of the parts gives 30000 and 2500 rows. `session.json` parts: `dir` `"part-01"` and `"part-02"`, `first_session_sample` 0 and 37500, `samples` 30000 and 2500, `began_unix` of the second later than the first. 160 lines; `"no_reading"` for seconds 125 to 155, `"neither"` 121 to 124 and 156 to 160, `"focused"` 65 to 113; `seconds` `{baseline: 60, focused: 49, neither: 20, no_reading: 31, no_index: 36}`; `actual_s` 160.0. `part-02/markers.jsonl` begins with `task: (none)` at sample 0. The `link` events, in order, with repeats removed: `connected` (part 1), `lost` with reason `The recording ended.`, `reconnecting`, `connected` (part 2), `lost`, `ended`.
  - `one_stretch_runs_across_the_gap`: the same with task `write`: one stretch, `start.part` 1, `end` `{part: 2, sample: 2500}`, `end_s` 160.0; `by_task` gives `write` 160.0 s.
  - `commands_while_the_link_is_lost`: `gap_s: 600.0` (12 s of wall time at speed 50): once the `lost` event has arrived, `add_marker("x")` and `switch_task(Some("y"))` are `Err` with the sentence of rule 5; `end()` gives `ended_by: User`, `actual_s` 120.0, 120 lines, `parts` 1, and the recording still lies in the session folder itself (no `part-01`).
  - `three_parts`: `worn_dir()` three times, `gap_s: 10.0`: `part-01`, `part-02`, `part-03`, each 9996 rows; `first_session_sample` 0, 12496, 24992; the lines number 139 (34988 positions) and none has an index.
  - `an_interrupted_move_is_finished`: a finished one-part session folder (from Task 3's first test); create `part-01` and rename `markers.jsonl` and `clock.jsonl` into it by hand; `finish_move` returns true, the folder then holds none of the five files, and `read_recording(folder/part-01)` gives 40000 rows; a second call returns false.

- [ ] **Step 2: Run them.** `cargo test --test reconnect`. Expected: FAIL.

- [ ] **Step 3: Implement.**

- [ ] **Step 4: Run the tests,** and Task 3's again. Expected: PASS, 5 tests; Task 3's first test still ends with `SourceEnded` and one part.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app/src-tauri
git commit -m "app: a lost link pauses the session; the next link starts a new part and the gap is no reading"
```

### Task 5: The Log, reading a session, CSV

**Files:**
- Create: `app/src-tauri/src/log.rs`
- Modify: `app/src-tauri/src/lib.rs`
- Test: `app/src-tauri/tests/log.rs`

**Interfaces:**
- Consumes: Tasks 1, 3 and 4.
- Produces, serialised in snake case:
  - `pub struct SessionEntry { pub id: String, pub kind: SessionKind, pub started_unix: f64, pub planned_s: Option<u32>, pub actual_s: f64, pub finished: bool, pub ended_by: Option<EndedBy>, pub parts: u32, pub model: String, pub seconds: StateSeconds, pub tasks: Vec<TaskStretch> }`
  - `pub struct Skipped { pub folder: String, pub reason: String }`; `pub struct SessionList { pub sessions: Vec<SessionEntry>, pub skipped: Vec<Skipped> }`
  - `pub struct PartMarker { pub part: u32, pub label: String, pub sample: u64, pub unix_time: f64 }`
  - `pub struct SessionDetail { pub session: SessionFile, pub metrics: Vec<serde_json::Value>, pub seconds: StateSeconds, pub longest_s: Longest, pub tasks: Vec<TaskTotals>, pub markers: Vec<PartMarker> }`
  - `pub struct CsvWritten { pub path: String, pub rows: usize }`
  - `pub fn scan(sessions_dir: &Path) -> Result<SessionList, String>`; `pub fn read(sessions_dir: &Path, id: &str) -> Result<SessionDetail, String>`; `pub fn export_csv(sessions_dir: &Path, out: Option<&Path>) -> Result<CsvWritten, String>`; `pub const CSV_HEADER: &str`.

The rules:

1. `scan`: a missing sessions folder is an empty list. Every direct subfolder is looked at, in name order. One with no `session.json` is not a session and is passed over silently. Before reading one, `finish_move`. A `session.json` that cannot be read, or whose `format` is not `open-eno-session`, goes into `skipped` with a sentence. Sessions are returned newest first. For an unfinished session (`finished: false`: the app quit or crashed) `actual_s` is the number of lines in `metrics.jsonl`, `seconds` is counted from those lines, and an open stretch has `end_s` set to `actual_s` and `end` left `None`.
2. `read`: `id` must be the name of one direct subfolder: one with `/`, `\`, `..`, a leading `.` or an absolute path is refused before anything is opened. Markers come from every part's `markers.jsonl`.
3. `export_csv` writes one row per task stretch of every session `scan` lists, oldest session first, to `out`, or to `<sessions_dir>/open-eno-work-log.csv` (replaced when there). `CSV_HEADER` is `session_id,kind,finished,session_start_utc,task,stretch_start_utc,start_s,end_s,duration_s,baseline_s,focused_s,calm_s,neither_s,no_reading_s,unassigned_s,no_index_s,start_part,start_sample,end_part,end_sample`. A field holding a comma, a quote, a carriage return or a line feed is put in quotes with quotes doubled; no label is `task` empty; an open end leaves `end_part` and `end_sample` empty; seconds are written with at most 3 decimals; lines end with `\r\n`.

- [ ] **Step 1: Write the failing tests** in `tests/log.rs`. `sessions()` makes, with the real engine at speed 50, in one sessions folder: `A`, the two-task session of Task 3 (`write`, then `read` after second 70, to the source's end); `B`, the two-part session of Task 4; and `C`, a Record-only session of the worn recording.
  - `the_log_lists_what_the_folders_hold`: three entries, newest first; `A` has `actual_s` 160.0, `parts` 1, two tasks; `B` has `parts` 2 and `seconds.no_reading` 31; `C` has `kind` `"record_only"`, `seconds` `{baseline: 39, no_index: 39}`. Removing `B`'s folder and scanning again gives two entries.
  - `other_things_in_the_folder_do_not_break_the_log`: add an empty folder, a folder holding only `notes.txt`, a file `stray.csv`, and a folder whose `session.json` is `{"format": "open-eno-session", "vers`: still three entries; `skipped` has one item, naming that folder, with a sentence.
  - `an_unfinished_session_is_listed_as_unfinished`: in a copy of `A`'s folder set `finished` to false, `actual_s`, `ended_by` and `seconds` to `null` and the last task's `end` and `end_s` to `null`, as the file stands while a session runs, and cut the last 60 lines and half of the line before them from `metrics.jsonl`: the entry has `finished: false`, `actual_s` 99.0, `seconds` counted from 99 lines (`{baseline: 60, neither: 4, focused: 35, no_index: 5}`), and its last task's `end_s` is 99.0. (Task 6 makes a truly killed one.)
  - `a_session_is_read_whole`: `read(dir, A)`: 160 lines; `seconds` and `longest_s` equal the engine's summary; `tasks` has `write` and `read` whose seconds add up to 160.0; `markers` holds `session start`, `task: write`, `baseline end`, `task: read`, all `part` 1. `read(dir, B)`: markers of both parts, `part` 1 and 2.
  - `an_id_that_is_not_a_folder_name_is_refused`: `read` with `"../A"`, `"A/../A"`, `"."`, `".hidden"`, an absolute path to `A`, and `"nobody"`: each `Err` with a sentence; for the first five no file outside the sessions folder was opened (a file `session.json` placed in the sessions folder's parent is not what comes back).
  - `the_csv_has_one_row_per_stretch`: `export_csv(dir, None)`: `rows` 4 (two of `A`, one of `B`, one of `C`); the file's first line is `CSV_HEADER`; read back by a parser written in the test for quoted fields, every row has 20 fields; `A`'s rows have `task` `write` and `read`, `duration_s` adding up to 160, and `focused_s` adding up to 49; `B`'s row has `start_part` 1, `end_part` 2, `end_sample` 2500, `no_reading_s` 31; `C`'s row has an empty `task` and `no_index_s` 39; `session_start_utc` matches `^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$`.
  - `a_label_with_a_comma_and_a_quote_survives_the_csv`: a session whose task is `a, "b"`: the row's `task` field reads back as `a, "b"` and the row still has 20 fields.

- [ ] **Step 2: Run them.** `cargo test --test log`. Expected: FAIL.

- [ ] **Step 3: Implement** by rules 1 to 3, using `summary::count`, `longest`, `by_stretch` and `by_task`.

- [ ] **Step 4: Run the tests.** Expected: PASS, 7 tests.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app/src-tauri
git commit -m "app: the Log from session folders, reading a session, CSV with one row per task stretch"
```

### Task 6: Commands and events in the app, tested in the real binary

**Files:**
- Create: `app/src-tauri/src/commands.rs`, `app/ui/selftest-session.html`, `app/ui/js/selftest/session-main.js`, `app/ui/js/selftest/checks-session.js`
- Modify: `app/src-tauri/src/lib.rs`, `app/src-tauri/src/main.rs`, `app/src-tauri/src/selftest.rs` (page `selftest-session.html` allowed; the two commands below), `app/ui/js/selftest/run.js` (`register(name, fn, limitMs = 20000)`)
- Test: `app/src-tauri/tests/session_app.rs`, `app/src-tauri/tests/build.rs` (the new page and scripts join `page_loads_nothing_from_outside`)

**Interfaces:**
- Consumes: Tasks 1 to 5; the harness of stage 1 (`OPEN_ENO_APP_SELFTEST`, `_PAGE`, `_TIMEOUT_S`, `_WINDOW`; `register`, `invoke`, `listen`, `expect`).
- Produces: the commands, registered in every run. Argument names are as the page writes them; a failure is a rejected promise whose value is the sentence.

|Command|Arguments|Result|
|-|-|-|
|`load_settings`|none|`Settings`|
|`save_settings`|`{ settings: Settings }`|`Settings`|
|`open_replay`|`{ path: string, speed?: number }` (speed 1 when left out)|`ReplayInfo`|
|`start_session`|`{ args: StartArgs }`|`SessionStarted`|
|`switch_task`|`{ label: string or null }`|`TaskStretch`|
|`add_marker`|`{ text: string }`|`MarkerPlaced`|
|`end_session`|none|`SessionSummary`|
|`list_sessions`|none|`SessionList`|
|`read_session`|`{ id: string }`|`SessionDetail`|
|`export_csv`|`{ path?: string }`|`CsvWritten`|

- Produces: `pub struct ReplayInfo { pub name: String, pub seconds: f64, pub samples: u64, pub lost: u64, pub finished: bool, pub markers: Vec<open_eno::record::Marker> }` (`name` is the folder's name, never its path).
- Produces: the events `link` (`LinkEvent`), `contact` (`ContactEvent`), `trace` (`TraceEvent`), `metrics` (the `Metrics` line), `session` (`SessionEvent`), sent with `app.emit(event.name(), payload)` from the engine's sink.
- Produces, in a self-test run only: `selftest_source { parts: string[], speed: number, gapS: number }` (a replay source with `as_link: true`) and `selftest_scenario` (the JSON of the file named by `OPEN_ENO_APP_SELFTEST_SCENARIO`).
- `find_headsets` and `connect` are not registered in this stage.

The rules: one `Mutex` holds the source that was opened and the engine of the running or last session. `open_replay` and `selftest_source` are refused while a session runs (`A session is running. End it first.`). `start_session` is refused while one runs (`A session is already running.`) and with no source (`Nothing is connected. Open a recording first.`); it consumes the source. `switch_task`, `add_marker` and `end_session` with no session at all are `No session is running.` Settings and sessions live where `Places` says: in a normal run `app.path().app_config_dir()/settings.json` and `app.path().document_dir()/open-eno`; in a self-test run `<self-test folder>/settings.json` and `<self-test folder>/sessions`, so no test touches the user's files.

- [ ] **Step 1: Write the page.** `selftest-session.html` loads `session-main.js`, which imports `checks-session.js` and calls `run()`. `checks-session.js` reads `selftest_scenario` and registers one check named after the scenario's `name`, with a limit of 60 s:
  - `session`: listen to the five events; `selftest_source` with the scenario's `parts`, `speed` and `gap_s`; `start_session` with the scenario's `args`; on the `metrics` event of second 90 `switch_task("read")`; on second 100 `add_marker("door")`; when a `session` event has phase `ended`: `list_sessions`, `read_session` of the first entry, `export_csv` with no path. `info`: `started`, the list of `second` values of the `metrics` events received, the counts of each event, the `link` states in order, the last `session` event, `visibility` (`document.visibilityState`), `list`, the detail's `seconds`, and `csv`. A scenario with no `switch_at` leaves the two commands out.
  - `order`: before any source `start_session` (expect the sentence), `end_session`, `switch_task`; then `selftest_source` and `start_session`, a second `start_session`, `selftest_source` again; `end_session` twice; `read_session` with id `../x`. `info` holds each rejection's text.
  - `crash`: start a session and never report.
  - `log`: `list_sessions` and `read_session` of the first entry; `info` holds both.

- [ ] **Step 2: Write the failing tests** in `tests/session_app.rs`, on the pattern of `webview.rs` (`run_app`, one run at a time). `scenario(dir, json)` writes the scenario file and returns the environment for the run, with `OPEN_ENO_APP_SELFTEST_PAGE=selftest-session.html` and `OPEN_ENO_APP_SELFTEST_TIMEOUT_S=120`. The recordings are made by the test with `packets` and `recording` under the system temporary directory.
  - `a_focus_session_runs_end_to_end_in_the_app`: `stepped()` at speed 16, `Focus`, task `write`, `save: true`. Exit code 0. The page received `metrics` seconds 1 to 160 in order, none missing. `<run folder>/sessions` holds one session folder with the seven files; `metrics.jsonl` has 160 lines with `"focused"` for 65 to 113; `read_recording` gives 40000 rows and the markers `session start`, `task: write`, `baseline end`, `task: read`, `marker: door`; `session.json` is finished with two tasks; the page's `list` has one entry with `seconds.focused` 49; the CSV has 2 rows; the `write` stretch is between 90 and 92 s long and the two add up to 160. `settings.json`, if written, is in the run folder.
  - `with_the_window_hidden_the_session_still_runs_and_saves`: the same with `OPEN_ENO_APP_SELFTEST_WINDOW=hidden`: `visibility` is `hidden` in the report; 160 lines in the file; `session.json` finished; the page received all 160 `metrics` events.
  - `the_worn_recording_is_reported_as_no_reading_in_the_app`: `worn_cues_40s.bin` as a recording, speed 8, `Focus`: 39 `metrics` events; no line has `focus` or `state`; the last `session` event's `seconds` is `{baseline: 39, no_index: 39}` and the rest 0; the `contact` events from second 2 have `"off"` first.
  - `a_lost_link_makes_two_parts_in_the_app`: `two_parts()` of Task 4, speed 16, `gap_s` 30: `part-01` and `part-02` each read back; the `link` states the page saw, repeats removed, are `connected`, `lost`, `reconnecting`, `connected`, `lost`, `ended`; `"no_reading"` for seconds 125 to 155.
  - `commands_out_of_order_are_refused_with_sentences`: scenario `order`: every rejection is one of the sentences of this task (or Task 5's for the id), exit code 0, and exactly one session folder exists.
  - `a_killed_app_leaves_a_readable_unfinished_session`: scenario `crash` with `stepped()` at speed 8; the test starts the app with `spawn`, waits until the session folder's `metrics.jsonl` has 30 lines (at most 60 s), and kills the process. Then: `session.json` has `finished: false`; `read_recording(folder)` succeeds with `meta.finished == false` and at least 7500 rows; `markers.jsonl` holds `session start`. A second run with scenario `log` and the same run folder: one entry, `finished: false`, `actual_s` at least 30; the detail has at least 30 lines.

- [ ] **Step 3: Run them.** `cargo test --test session_app -- --test-threads=1`. Expected: FAIL (the page is refused as not a self-test page).

- [ ] **Step 4: Implement** the commands, the sink and the two self-test commands.

- [ ] **Step 5: Run the tests.** Expected: PASS, 6 tests, and `webview.rs` and `build.rs` as before. If the page misses `metrics` events at 16 a second, that is a finding about the web view: report the counts and stop; do not lower the speed or the count.

- [ ] **Step 6: Look once at the real folder.** Build the bundle (`cargo tauri build --debug`), open it, and confirm only that it starts and shows its page as before. Whether macOS asks for permission when the app first writes to Documents cannot be seen until a screen can start a session; say so in the report.

- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: session commands and events; sessions run, saved, listed and exported in the real app on replays"
```

### Task 7: Read back from Python, documents, CI

**Files:**
- Create: `app/src-tauri/examples/replay_session.rs`, `tests/python/test_session_folder.py`, `docs/app/sessions.md`
- Modify: `pyproject.toml` (`addopts = "-m 'not hardware and not model and not app'"`; marker `app: builds the Mac app crate (run with -m app on macOS)`), `.github/workflows/ci.yml` (job `app`: set up uv, `uv sync --all-groups`, then `uv run pytest -m app` from the repository root), `mkdocs.yml` (nav `"App: sessions": app/sessions.md`), `app/README.md`, `README.md` (one factual line)

**Interfaces:**
- Consumes: the engine; `examples/bin_to_recording.rs` (stage 2 Task 8); `open_eno.read_recording`.
- Produces: `cargo run --manifest-path app/src-tauri/Cargo.toml --example replay_session -- <sessions folder> <focus|meditation|record_only> <speed> <gap seconds> <recording folder>...`: runs one saved session with the recordings as the link's parts, prints the session folder's path, exits 0.

- [ ] **Step 1: Write the failing test** in `tests/python/test_session_folder.py`, marked `app`. A fixture builds a recording folder from `worn_cues_40s.bin` with `cargo run --quiet --example bin_to_recording`.
  - `test_a_session_folder_is_a_recording_the_package_reads`: one part, `focus`, speed 50: `open_eno.read_recording(folder)` has 9996 rows of 4 and the markers `session start`, `task: (none)`; `json.loads` of each of the 39 lines of `metrics.jsonl` has the keys `second`, `usable_fraction`, `contact`, `band_power`, `focus`, `calm`, `state`, `areas`, `links`, and `focus` is `None` in all; `session.json` has `format` `open-eno-session`, `finished` true, `kind` `focus`.
  - `test_each_part_reads_on_its_own`: the same recording twice, gap 10: `read_recording(folder / "part-01")` and `(folder / "part-02")` each have 9996 rows; `session.json` lists both with `first_session_sample` 0 and 12496; `metrics.jsonl` has 89 lines.

- [ ] **Step 2: Run it.** `uv run pytest -m app`. Expected: FAIL (no example).

- [ ] **Step 3: Write the example,** then run the test. Expected: PASS, 2 tests.

- [ ] **Step 4: Write `docs/app/sessions.md`** for someone reading sessions from their own code: where sessions are saved and that nothing is saved with saving off or for a recording opened for viewing; the folder's files with one part and with several; a table of `session.json`'s fields; the `metrics.jsonl` line's fields with a link to `analysis.md` for how each is computed, and the plain statements that the thresholds are provisional, that a line without an index is a second with no reading and is never filled in, and that the states say what the rule computed from the two indices and are not a measurement of a mental state; the marker texts, and that `baseline end` is placed when the app learnt of it while the exact second is `baseline_end_s`; how positions on the session timeline map to a part and a sample; what an unfinished session looks like; the CSV's columns; reading a folder with `open_eno.read_recording` and `json` (a `text` fence). State that this stage was tested on replayed recordings only and that no session has been run with a headset.

- [ ] **Step 5: Update the other documents** listed under Files. `app/README.md`: what the backend now does, the commands and events by name, how to run the tests.

- [ ] **Step 6: Run every check in Global Constraints (including `mkdocs build --strict`, `uv run pytest`, and `uv run pytest -m app`), then commit.**

```bash
git add app tests/python/test_session_folder.py docs/app/sessions.md mkdocs.yml pyproject.toml .github/workflows/ci.yml README.md
git commit -m "app: session folders read back with the Python package; documented; in CI"
```

- [ ] **Step 7: Report.** List: every builder's call above; every sentence a user can read, for the owner to approve; what the web view did with events at 16 times speed and with the window hidden; that `find_headsets`, `connect` and a `contact` value faster than once a second are left to the live plan; what the live plan must settle (a session started on a connection older than 60 s gets a recording that numbers its samples from its own start, so the engine needs the offset between the stream and the recording; this stage always starts the link with the session); `docs/app/sessions.md` as a page for the owner to read before it is pushed; any expected value in this plan that turned out wrong, with what the code gives and why.
