# Session App Stage 3 (Head-Model Weights and Area Activity) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A small weights file, built at development time from a standard head model and shipped inside the library, and a Rust module that turns each second's sensor data into an activity value for each of five merged areas.

**Architecture:** `scripts/model/build_weights.py` (MNE-Python, run by a developer, never by the app or the library) builds the forward model, the eLORETA kernel and the five areas' weights, checks them against the numbers the prototype measured, and writes `src/analysis/data/areas-v1.json` with a provenance file beside it. `src/analysis/areas.rs` embeds that file at compile time, checks it, and computes per-segment area power from the Fourier coefficients the analyzer already keeps; `pipeline::Analyzer` adds the result to each second's line.

**Tech Stack:** Rust 1.100 (no new runtime dependency; `sha2` 0.10 as a dev-dependency, 0.10.9 is the newest of that line on crates.io, checked 2026-12-17, and the app crate already uses the line). Development only, pinned in `scripts/model/requirements.in`: Python 3.12, `mne` 1.13.2, `numpy` 2.5.5, `scipy` 1.18.1, `nibabel` 5.5.0, `pooch` 1.9.0 (all five checked on PyPI 2026-12-17; these are the versions the prototype's numbers were made with, and `nibabel` is needed by MNE to read the fsaverage surfaces).

**Spec:** `docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md`, sections 3, 5, 6 ("Reference"), 8 ("Areas", "Middle", "Sides", "Weights", "Wording"), 10, 12 ("Model") and 13 item 4. The method and the numbers come from the throwaway prototype in `local/prototypes/network-view/` (git-excluded, present on the owner's machine): `scripts/srcmodel.py`, `scripts/build_model.py`, `MODEL_REPORT.md` section 4b.

Needs stage 2 complete, Tasks 7 and 8 included (`Analyzer`, `scripts/analysis/reference.py`, `docs/analysis.md`). Not in this plan: where the area nodes are drawn and the shading of each area's cortex (the screens plan takes those from the same script); the beamformer; links between areas (design section 8 rules them out); any Python binding.

## Global Constraints

- No stand-in or mock objects in tests. Inputs are the shipped weights file, signals synthesized through that file's own lead fields (a known source pattern gives a known answer), and the committed recordings in `tests/fixtures/` decoded by the real `Decoder`.
- Never weaken a test to make it pass. Every expected number here was computed on 2026-12-17 by running the prototype's own functions with the pinned package versions, or with numpy from the weights that run gave. If the code disagrees, find out which of the code or the plan is wrong and say so in the report; never move a number, widen a tolerance, skip or delete a test.
- The app and the library make no network connection. The content security policy in `app/src-tauri/tauri.conf.json` stays as it is. Nothing is fetched at run time. MNE and the fsaverage files are development-time only: the build script downloads fsaverage through MNE into a cache folder the developer names, and nothing under `src/`, `app/` or `python/` imports MNE or reads that cache.
- No recorded data leaves the machine. The build script reads no recording.
- No file in the repository holds a user name, a home-directory path, an email address or a headset's Bluetooth address. The provenance file records package versions, positions and a date, and never the cache path or the machine.
- The only byte ever written to a headset is `0xAA`. This plan adds no write and opens no device.
- `src/analysis/` stays pure computation: nothing in it opens a device, reads or writes a file at run time, starts a thread or reads the clock. The weights are embedded with `include_str!`.
- The design's choices, verbatim: "five merged areas showing activity only, with links kept between the sensors"; "Each area has its own weights, computed from the forward model for the merged region"; "Inverse method for the shipped weights: eLORETA, which does not depend on the data"; "the four-channel average reference for the brain view"; "The app ships only the resulting weight matrix and its provenance (versions, positions, date). MNE is not needed to run the app."
- The head model, verbatim from the prototype: fsaverage, three-layer boundary-element head (conductivities 0.3, 0.006, 0.3 S/m), source space `ico4` (5124 sources after `mindist=5.0`), sensors at the standard-montage sites C3, C4, TP9 (for A1) and TP10 (for A2), eLORETA with `lambda2 = 1/9`, `depth = 0.8`, fixed orientation, rank 3, equal independent sensor noise.
- Channel order in every file and array of this stage is the library's: A2, A1, C4, C3. The prototype's arrays are C3, C4, A1, A2; the script reorders once, on writing.
- Wording: text says what was computed, never that a mental state or a brain area's activity was measured. Areas are "estimated from four sensors through a standard head" (design section 8, "Wording"). The left and right channel labels have not been confirmed on a headset (design section 8, "Sides"); the documentation says so wherever a side is named.
- These keep passing: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`, `cargo build` (no features), `uv run pytest`, `uv run ruff check .`, `uv run ruff format --check .`, `uv run --group docs mkdocs build --strict`. If a fix changes anything, run all of them again. Quick loop while working: `cargo test --features analysis`.
- Documentation is updated when behaviour it describes changes. Pages under `docs/` (outside `docs/superpowers/`) use only `bash`, `python` or `text` code fences; this stage adds `text` and `bash` only. Markdown tables use the minimum separator `|-|-|`.
- Each Rust test file of this stage begins with `#![cfg(feature = "analysis")]`.

## Builder's calls

The design leaves these open (section 14) or is silent. Each was decided by the writer and may be changed by the owner.

|Choice|Decision|Reason|
|-|-|-|
|Where the file lives|`src/analysis/data/areas-v1.json`, embedded in the library with `include_str!`|The design's tree puts model weights in `app/ui/assets/`, but the backend computes the values and the library must reproduce them without the app (section 5, last paragraph)|
|What "area activity" is|Per area and band (theta, alpha, beta): `power`, the mean over the usable segments of the last 10 s of the band power of the area's weighted sum, and `share`, that power divided by the same sum's power from 1 to 45 Hz|"The chosen band's inferred power" (section 8); `share` is what the prototype's page showed and what `MODEL_REPORT.md` calls the "share" reading. Which of the two a view shows, or a reading against the session's baseline, is the screens plan's choice; both can be made from `metrics.jsonl`|
|When a second has area values|Exactly when it has band power (5 or more of the 9 segments usable)|One rule for "no reading"|
|Signals the weights are applied to|The four filtered channels minus their mean (the average reference), although each weight row already sums to zero|The design names the average reference; the subtraction makes the result independent of rounding in the rows|
|Units|Weight rows have unit length, so `power` is in µV² of a unit-length combination of the sensors; it is not a source strength|As the prototype; eLORETA's absolute scale means nothing with three signals|
|Rounding|Weights and lead fields written to 6 decimals|As the prototype's `model.json`; the tests' tolerances allow for it|
|Checksum|SHA-256 of the weights file, written in the provenance file and pinned in a Rust test|A changed file fails the build of the tests even if nothing else notices|
|Rebuild check|`--check` compares a fresh build with the shipped file within stated tolerances and writes nothing; only `--write` writes|A rebuild on another machine may differ in the last digits; it must be seen, not silently committed|
|Model checks in the test run|One pytest marked `model`, deselected by default like `hardware`|Design section 12: these checks "run when the weights are rebuilt, not in every test run"|
|Lead fields in the shipped file|Each area's own sensor pattern (µV per nAm) ships beside its weights|The planted-source test in Rust needs "the same lead field"; twenty numbers|

## Review Focus

1. The sensor order: the script works in C3, C4, A1, A2 and the library in A2, A1, C4, C3. A file written in the wrong order would load and give plausible numbers. The file names its channels, the loader refuses any other order, and a source planted under C3 must come out as `left_upper`. Tasks 1, 2 and 3.
2. A weights file edited by hand or rebuilt without a new checksum. Task 2.
3. A signal common to all four sensors (the hardware reference is unknown): no area value may change. Task 2.
4. A second with poor signal: `areas` is absent, never zeros that look like quiet areas. Task 3.
5. A rebuild that differs from the shipped file (another machine, a newer MNE): `--check` fails with the differences listed and writes nothing. Task 1.

---

### Task 1: The build script and the shipped weights file

**Files:**
- Create: `scripts/model/build_weights.py`, `scripts/model/requirements.in`, `scripts/model/requirements.txt`, `src/analysis/data/areas-v1.json`, `src/analysis/data/areas-v1.provenance.json`, `tests/fixtures/analysis/area_plants.json`
- Modify: `pyproject.toml` (`addopts = "-m 'not hardware and not model'"`; marker `model: rebuilds the head model; needs MNE and the fsaverage files (run with -m model)`), `tests/fixtures/README.md` (the new fixture and how it is made)
- Test: `tests/python/test_area_weights.py`

**Interfaces:**
- Produces: `python scripts/model/build_weights.py --cache <folder> (--check | --write)`, run in an environment made from `scripts/model/requirements.txt` (`uv run --no-project --python 3.12 --with-requirements scripts/model/requirements.txt python scripts/model/build_weights.py ...`). Exit status 0 when every check passed, 1 otherwise, after printing every check with its numbers. `--write` writes the three output files only if every check passed.
- Produces: `src/analysis/data/areas-v1.json`, exactly this shape, written with `json.dumps(obj, indent=2) + "\n"`:

```text
{
  "format": "open-eno-area-weights",
  "version": 1,
  "model": "fsaverage-eloreta-5areas-1",
  "channels": ["A2", "A1", "C4", "C3"],
  "leadfield_unit": "microvolts per nAm",
  "areas": [
    {"id": "left_upper", "name": "Left upper", "lobes": ["L frontal", "L parietal"],
     "sources": 1335, "weights": [4 numbers], "leadfield": [4 numbers]},
    ... right_upper, left_lower, right_lower, middle, in this order
  ]
}
```

- Produces: `src/analysis/data/areas-v1.provenance.json`: `{"file": "areas-v1.json", "sha256": "<hex>", "built": "<date>", "script": "scripts/model/build_weights.py", "packages": {"python", "mne", "numpy", "scipy", "nibabel"}, "head_model": {"subject": "fsaverage", "bem_conductivity": [0.3, 0.006, 0.3], "spacing": "ico4", "sources": 5124, "mindist_mm": 5.0}, "sensor_sites": {"C3": "C3", "C4": "C4", "A1": "TP9", "A2": "TP10"}, "sensor_positions_mm": {...}, "placement_uncertainty_mm": 15.0, "inverse": {"method": "eLORETA", "lambda2": 0.1111111111, "depth": 0.8, "orientation": "fixed", "rank": 3}, "checks": {...}}`. `checks` holds what Step 3's checks measured.
- Produces: `tests/fixtures/analysis/area_plants.json`: `{"unit": "microvolts per nAm", "channels": ["A2", "A1", "C4", "C3"], "under_c3": [4 numbers], "under_c4": [4 numbers]}`, each the mean lead field (not re-referenced, 6 decimals) of the sources within 15 mm of the source nearest that sensor, on its hemisphere.

- [ ] **Step 1: Write the failing test** in `tests/python/test_area_weights.py`. These run in every test run and need no MNE:

```python
ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "src" / "analysis" / "data"
# The prototype's model.json, columns reordered to A2, A1, C4, C3.
PROTOTYPE = {
    "left_upper": [-0.101656, -0.286709, -0.450818, 0.839183],
    "right_upper": [-0.281961, -0.075827, 0.831099, -0.473311],
    "left_lower": [-0.372080, 0.815638, -0.000510, -0.443048],
    "right_lower": [0.820926, -0.347529, -0.452629, -0.020767],
    "middle": [0.556385, -0.548839, 0.437352, -0.444898],
}
LEADFIELD = {
    "left_upper": [-0.032864, -0.003985, -0.031030, 0.067878],
    "right_upper": [-0.002424, -0.033364, 0.068520, -0.032733],
    "left_lower": [-0.015002, 0.082055, -0.037107, -0.029946],
    "right_lower": [0.078127, -0.013761, -0.028659, -0.035707],
    "middle": [0.034334, -0.035308, 0.041006, -0.040033],
}


def test_the_shipped_weights_are_the_prototypes():
    model = json.loads((DATA / "areas-v1.json").read_text())
    assert (model["format"], model["version"]) == ("open-eno-area-weights", 1)
    assert model["channels"] == ["A2", "A1", "C4", "C3"]
    assert [a["id"] for a in model["areas"]] == list(PROTOTYPE)
    assert [a["sources"] for a in model["areas"]] == [1335, 1340, 822, 833, 398]
    for area in model["areas"]:
        assert np.abs(np.array(area["weights"]) - PROTOTYPE[area["id"]]).max() < 5e-6
        assert np.abs(np.array(area["leadfield"]) - LEADFIELD[area["id"]]).max() < 5e-6
        assert abs(sum(area["weights"])) < 5e-6
        assert abs(np.linalg.norm(area["weights"]) - 1.0) < 5e-6


def test_each_area_answers_most_to_its_own_pattern():
    model = json.loads((DATA / "areas-v1.json").read_text())
    w = np.array([a["weights"] for a in model["areas"]])
    lead = np.array([a["leadfield"] for a in model["areas"]])
    answer = (
        w @ lead.T
    ) ** 2  # row: the area read; column: the area whose pattern is planted
    assert np.argmax(answer, axis=0).tolist() == [0, 1, 2, 3, 4]
    assert (
        abs(answer[4, 0] / answer[0, 0] - 0.6299) < 0.001
    )  # Middle answers 63 % as much


def test_the_checksum_and_the_provenance_match_the_file():
    prov = json.loads((DATA / "areas-v1.provenance.json").read_text())
    assert (
        hashlib.sha256((DATA / "areas-v1.json").read_bytes()).hexdigest()
        == prov["sha256"]
    )
    assert prov["packages"]["mne"] == "1.13.2"
    assert prov["sensor_sites"] == {"C3": "C3", "C4": "C4", "A1": "TP9", "A2": "TP10"}
    text = (DATA / "areas-v1.provenance.json").read_text()
    assert not re.search(r"/Users/|/home/|[A-Za-z]:\\|@", text)


def test_the_planted_patterns_are_the_prototypes():
    plants = json.loads((ROOT / "tests/fixtures/analysis/area_plants.json").read_text())
    assert plants["channels"] == ["A2", "A1", "C4", "C3"]
    assert (
        np.abs(
            np.array(plants["under_c3"]) - [-0.010601, 0.002747, -0.009995, 0.078691]
        ).max()
        < 5e-6
    )
    assert (
        np.abs(
            np.array(plants["under_c4"]) - [0.002862, -0.011835, 0.087915, -0.011052]
        ).max()
        < 5e-6
    )


@pytest.mark.model
def test_a_rebuild_matches_the_shipped_file():
    cache = os.environ[
        "OPEN_ENO_MODEL_CACHE"
    ]  # a folder; fsaverage is downloaded into it once
    run = subprocess.run(
        [
            "uv",
            "run",
            "--no-project",
            "--python",
            "3.12",
            "--with-requirements",
            str(ROOT / "scripts/model/requirements.txt"),
            "python",
            str(ROOT / "scripts/model/build_weights.py"),
            "--cache",
            cache,
            "--check",
        ],
        capture_output=True,
        text=True,
    )
    assert run.returncode == 0, run.stdout + run.stderr
```

- [ ] **Step 2: Run it.** `uv run pytest tests/python/test_area_weights.py`. Expected: FAIL (no such file), four tests; the `model` test is deselected.

- [ ] **Step 3: Write the script.** Port these functions from the prototype without changing their arithmetic, their seeds or the order of their random draws, and port nothing else (no beamformer, no node links, no data sets, no shading): from `srcmodel.py`: `U`, `fetch`, `montage_positions`, `make_info`, `source_space`, `forward`, `gain`, `fwd_vertices`, `candidate_parcellations` (the `PALS_B12_Lobes` part only), `region_index`, `region_leadfields`, `eloreta_kernel`, `region_weights_from_kernel`, `same_estimate_groups`, `segment_coefficients`, `pink`, `narrowband`; from `build_model.py`: `Geometry`, `background_mixer`, `simulate`, `band_cov`, `node_power`, `eloreta_region_weights`, `merge_areas`, `area_index`, `area_weights`, and the eLORETA half of `simulation_areas` with the "as modelled" geometry only. If the prototype folder is not on the machine, stop and ask; do not rewrite these from the description. The script then does, in order, printing each check as `ok` or `FAILED` with its numbers:
  1. Forward model. Checks: rank of the 4 × 5124 lead field is 4, and 3 with the channel mean removed; its three reference-free singular values are within 1 % of `5200, 4394, 2735`; the head model has three layers.
  2. eLORETA kernel. Checks: every row sums to zero over the sensors (largest row sum below 1e-9 of the largest entry); the mean-flip weights of the ten lobes reproduce `mne.extract_label_time_course(mode="mean_flip")` on 10 s of seeded Gaussian noise (`numpy.random.default_rng(1)`, 4 × 2500, 1e-6 V) through `mne.minimum_norm.apply_inverse_raw`, largest relative difference below 1e-6. This is the "agreement with MNE's own implementations" of design section 12.
  3. The five areas. The ten lobes' eLORETA weight rows are grouped at |correlation| above 0.9 (complete linkage). Checks: the groups are exactly Left upper = L frontal + L parietal, Right upper = R frontal + R parietal, Left lower = L occipital + L temporal, Right lower = R occipital + R temporal, Middle = L limbic + R limbic; source counts `1335, 1340, 822, 833, 398`; the largest |correlation| between two of the five areas' weight rows is `0.72` within 0.01 and below 0.9.
  4. Weights. Each area: lead field = first singular vector of its sources' reference-free lead fields scaled to their root-mean-square gain along it (`region_leadfields`); weights = the kernel averaged over its sources, each signed by agreement with that pattern, mean removed, scaled to unit length (`area_weights`). The lead field written to the file is `La3 @ U.T * 1e-3` (µV per nAm). Columns are reordered from C3, C4, A1, A2 to A2, A1, C4, C3 here and nowhere else.
  5. Planted sources (`simulation_areas`, 40 places per area drawn with `default_rng(314)`, one 60 s run each with `default_rng([2000, a, k])`, a 10 Hz patch of 30 nAm and 15 mm radius, 1/f background 5 µV, sensor noise 1 µV). Checks: the tally of correct answers per area is `20, 19, 13, 16, 17` of 40 for the "contrast" reading (85 of 200) and `19, 23, 13, 14, 20` for "share" (89 of 200), each area within 2 and each total within 6; every total above 80 (twice chance). With the pinned versions the tallies were reproduced exactly on 2026-12-17.
  6. Under the top sensors: the patch around the source nearest C3 (39 sources) and C4 (37 sources), 20 noisy runs each with `default_rng([3000, k])`: named Left upper and Right upper 20 times of 20.
  7. With `--check`: every weight and lead field within `1e-5` of the shipped file, the same ids, order and source counts, and the two patterns of `area_plants.json` within `1e-5`; print the largest difference. With `--write`: write the three files; `sha256` is computed from the bytes written; `built` is today's date; `checks` holds the numbers of 1 to 6.

- [ ] **Step 4: Pin the environment.** `requirements.in` holds the five pins of Tech Stack. `uv pip compile scripts/model/requirements.in -o scripts/model/requirements.txt --python-version 3.12` writes every transitive pin. Open the PyPI page of each of the five and confirm the version exists.

- [ ] **Step 5: Build.** Run the script with `--write` and a cache folder outside the repository. Read the printed checks. Expected: every line `ok`, exit status 0, about a minute after the download.

- [ ] **Step 6: Run the tests.** `uv run pytest tests/python/test_area_weights.py`: PASS, 4 tests. Then `OPEN_ENO_MODEL_CACHE=<the same folder> uv run pytest tests/python/test_area_weights.py -m model`: PASS, 1 test. Then `cargo package --list --allow-dirty`: `src/analysis/data/areas-v1.json` is listed and no path begins `scripts/`.

- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add scripts/model src/analysis/data tests/fixtures/analysis/area_plants.json tests/fixtures/README.md tests/python/test_area_weights.py pyproject.toml
git commit -m "model: eLORETA weights for the five merged areas, built from fsaverage and checked against the prototype"
```

### Task 2: Loading the weights and area power of one segment

**Files:**
- Create: `src/analysis/areas.rs`
- Modify: `src/analysis/mod.rs` (`pub mod areas;`), `Cargo.toml` and `Cargo.lock` (`[dev-dependencies] sha2 = "0.10"`), `tests/common/signals.rs`
- Test: `tests/analysis_areas.rs`

**Interfaces:**
- Consumes: `BandValues`, `SegmentFft`, `Complex`, `bin_power`, `band_bins`, `THETA`, `ALPHA`, `BETA`, `links::SegmentCoefficients` (`[Vec<Complex<f64>>; 4]`, channel order A2, A1, C4, C3), `tone`, `rows`.
- Produces: `pub const AREA_COUNT: usize = 5;` `pub const AREA_IDS: [&str; 5] = ["left_upper", "right_upper", "left_lower", "right_lower", "middle"];` `pub const SHIPPED_JSON: &str = include_str!("data/areas-v1.json");` `pub const BROAD_BINS: std::ops::Range<usize> = 2..91;` (1.0 to 45.0 Hz inclusive).
- Produces: `pub struct AreaWeights { pub model: String, pub weights: [[f64; 4]; 5], pub leadfield: [[f64; 4]; 5] }` (derives `Debug, Clone, PartialEq`) with `pub fn from_json(text: &str) -> Result<AreaWeights, WeightsError>` and `pub fn shipped() -> &'static AreaWeights` (parsed once, in a `std::sync::OnceLock`). `pub struct WeightsError(pub String)` (derives `Debug, Clone, PartialEq, Eq`; `Display` and `std::error::Error` by hand).
- Produces: `pub struct AreaSegment { pub band: BandValues<[f64; 5]>, pub broad: [f64; 5] }` (derives `Debug, Clone, Copy, PartialEq`); `pub fn area_segment(weights: &AreaWeights, coefficients: &SegmentCoefficients) -> AreaSegment`; `pub struct AreaActivity { pub power: BandValues<[f64; 5]>, pub share: BandValues<[f64; 5]> }` (derives `Debug, Clone, Copy, PartialEq, Serialize`); `pub fn area_activity(segments: &[AreaSegment]) -> Option<AreaActivity>`.
- Produces (`tests/common/signals.rs`): `pub fn planted(pattern: &[f64; 4], parts: &[(f64, f64)], n: usize) -> Vec<[f64; 4]>` (row `i` is `pattern[c] * tone(parts, 0.0, n)[i]` for each channel `c`) and `pub fn add(a: &[[f64; 4]], b: &[[f64; 4]]) -> Vec<[f64; 4]>` (sample by sample).

The arithmetic:

```text
area_segment, for area a and bin f:
    m(f)   = (X_0(f) + X_1(f) + X_2(f) + X_3(f)) / 4
    y_a(f) = sum over channels c of weights[a][c] * (X_c(f) - m(f))
    band value = sum of bin_power(y_a(f)) over band_bins(band); broad = the same over BROAD_BINS
area_activity: None for an empty slice. power = mean over the segments of band;
    share = that mean divided by the mean of broad, or 0.0 where the mean of broad is not above 0.
from_json refuses, each with a message that names what is wrong: text that is not JSON of the
    shape of Task 1; format or version other than "open-eno-area-weights", 1; channels other
    than ["A2","A1","C4","C3"]; areas whose ids are not AREA_IDS in order; a number that is not
    finite; a weight row whose sum is beyond 1e-5 of zero or whose length is beyond 1e-5 of 1.
```

- [ ] **Step 1: Write the failing tests.** Helper: `fn coefficients(x: &[[f64; 4]]) -> SegmentCoefficients` transforms the first 500 rows, channel by channel, with `SegmentFft` (no filter). `w` is `AreaWeights::shipped()`.
  - `the_shipped_file_is_the_one_that_was_built`: SHA-256 of `SHIPPED_JSON.as_bytes()` in hex equals the constant `SHIPPED_SHA256` in the test file, whose value the implementer copies from `areas-v1.provenance.json`; the test also parses that provenance file (`include_str!`) and asserts its `sha256` is the same string.
  - `the_shipped_weights_load`: `w.model == "fsaverage-eloreta-5areas-1"`; `w.weights[0]` is `[-0.101656, -0.286709, -0.450818, 0.839183]` and `w.leadfield[4]` is `[0.034334, -0.035308, 0.041006, -0.040033]` (each within 5e-6).
  - `a_pattern_at_10_hz_gives_each_area_its_known_power`: `planted(&w.leadfield[0], &[(10.0, 300.0)], 500)` (the Left upper pattern at 300 nAm): `band.alpha` is `[256.065, 105.188, 19.996, 7.557, 161.287]` (each within 0.01), `band.theta` and `band.beta` below 1e-9, `broad` equal to `band.alpha` within 1e-9. And for each of the five patterns the largest `band.alpha` is the planted area's: `[256.065, 257.553, 331.240, 307.264, 247.927]` (0.01).
  - `two_patterns_in_two_bands_give_known_shares`: the Left upper pattern at 10 Hz plus the Left lower pattern at 20 Hz, both 300 nAm (`add` of two `planted`); `area_activity(&[segment])`: `share.alpha` is `[0.860263, 0.870379, 0.056930, 0.234479, 0.530791]`, `share.beta` is one minus those, `share.theta` is 0 (each within 1e-5); `power.beta` is `[41.594, 15.665, 331.240, 24.671, 142.574]` (0.01).
  - `what_is_common_to_all_four_sensors_changes_nothing`: the first test's signal with a 10 Hz sine of amplitude 500 and a 20 Hz sine of amplitude 200 added to all four channels: every value of `band` and `broad` equals the first test's within 1e-6.
  - `the_mean_is_over_segments`: two segments whose alpha values for area 0 are 256.065 and 0 (the second all zeros) give `power.alpha[0]` of `128.0325` (0.01).
  - `silence_gives_zeros_not_nan`: one all-zero segment: every `power` and `share` is `0.0`; an empty slice gives `None`.
  - `a_wrong_file_is_refused`: `from_json` of `SHIPPED_JSON` with `"version": 1` replaced by `"version": 2`; with `["A2", "A1", "C4", "C3"]` replaced by `["C3", "C4", "A1", "A2"]`; with `"left_upper"` and `"right_upper"` swapped; with the first weight `-0.101656` replaced by `-0.201656` (row no longer sums to zero); and of `"{}"`: each is `Err`, and the message of the second contains `channels`.

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_areas`. Expected: FAIL (no `areas`).

- [ ] **Step 3: Implement** from the block above. Parse with `serde_json` into private `Deserialize` structs that mirror the file, then check and copy into `AreaWeights`. The module's doc comment says where the file comes from, that the values are estimates through a standard head from four sensors with three independent signals, and the measured rates (Task 4's wording).

- [ ] **Step 4: Run the tests.** Expected: PASS, 8 tests. Then `cargo build` with no features.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add Cargo.toml Cargo.lock src/analysis tests/common/signals.rs tests/analysis_areas.rs
git commit -m "analysis: load the area weights (checksum pinned) and compute area power per segment"
```

### Task 3: Area activity in the per-second line

**Files:**
- Modify: `src/analysis/pipeline.rs`, `tests/analysis_pipeline.rs` (only if a test there builds a `Metrics` by hand; no expected value changes)
- Test: `tests/analysis_areas_pipeline.rs`

**Interfaces:**
- Consumes: `Analyzer`, `Config`, `Metrics` (stage 2 Task 7); `AreaWeights::shipped`, `area_segment`, `area_activity`, `AreaActivity`; `planted`, `add`, `gaussian`, `SplitMix64`, `steady`, `worn`; `tests/fixtures/analysis/area_plants.json`.
- Produces: `Metrics` gains the field `pub areas: Option<AreaActivity>`, after `band_power`. It is serialised as `"areas": {"power": {"theta": [5], "alpha": [5], "beta": [5]}, "share": {...}}` or `null`, the five values in the order of `AREA_IDS`.

The rule, added to stage 2 Task 7's rules: a usable segment (rule 3) also keeps `area_segment(AreaWeights::shipped(), c)`, where `c` is the coefficients of its four filtered channels that the segment already keeps for the links. At second `n` (rule 4), `areas` is `area_activity` of the usable segments of the window when there are 5 or more, and `None` otherwise: `areas.is_some() == band_power.is_some()` in every line.

- [ ] **Step 1: Write the failing tests.** `noise(seed, n)` is `n` rows of four `gaussian` values (1 µV root mean square) drawn row by row from `SplitMix64::new(seed)`. `run(rows)` pushes 40 s through `Analyzer::new(Config::new(SessionKind::RecordOnly))` in one call. `G2` is `0.999852`, the square of the filters' gain at 10 Hz.
  - `each_planted_area_is_the_largest_and_has_its_known_power`: for each area `a`, `run(add(&planted(&w.leadfield[a], &[(10.0, 300.0)], 10000), &noise(11, 10000)))`: in every line from second 12, the index of the largest `areas.power.alpha` is `a` and its value is within 3 % of `[256.065, 257.553, 331.240, 307.264, 247.927][a] * G2`. (The noise adds about 0.04 µV² to each area's alpha power and moves a 9-segment mean by well under 1 %.)
  - `a_source_under_c3_is_left_upper_and_under_c4_right_upper`: the same with the patterns `under_c3` and `under_c4` of `area_plants.json`: from second 12 the largest is index 0 with a value within 3 % of `225.774 * G2`, and index 1 within 3 % of `276.507 * G2`. In the `under_c3` run the value of index 4 (Middle) is within 5 % of `98.505 * G2`: Middle answers to a source that is not in it, as `MODEL_REPORT.md` says.
  - `area_values_exist_exactly_when_band_power_does`: `run(steady(40))`: `areas` is `None` for seconds 1 to 5 and `Some` from 6, and in every line `areas.is_some() == band_power.is_some()`; every share lies in `0.0..=1.0` and theta + alpha + beta share is at most `1.0 + 1e-9` for every area.
  - `poor_signal_gives_no_area_values`: `steady(80)` with C3 set to 0.0 throughout, and `worn()` (`SessionKind::Focus`): `areas` is `None` in every line.
  - `the_line_serialises_five_values_per_band`: one line from second 12 of the first test through `serde_json::to_value`: `areas.power.alpha` and `areas.share.beta` are arrays of 5 finite numbers.

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_areas_pipeline`. Expected: FAIL (no field `areas`).

- [ ] **Step 3: Implement** the rule above in `pipeline.rs`.

- [ ] **Step 4: Run the tests.** `cargo test --features analysis`. Expected: the 5 new tests pass and every stage 2 test passes unchanged (they compare lines with `==` or by field, and a new field moves neither).

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/analysis_areas_pipeline.rs tests/analysis_pipeline.rs
git commit -m "analysis: five area activity values in each second's line"
```

### Task 4: Independent reference in Python, and the documentation

**Files:**
- Modify: `scripts/analysis/reference.py`, `tests/fixtures/analysis/worn_cues_40s.json`, `tests/fixtures/analysis/desk_6min.json`, `tests/analysis_reference.rs`, `docs/analysis.md`, `tests/fixtures/README.md`, `README.md` (one factual line)

**Interfaces:**
- Consumes: stage 2 Task 8's `reference.compute(folder: Path) -> dict` and its JSON shape; `src/analysis/data/areas-v1.json`.
- Produces: every `ungated` second of the JSON gains `"areas"`: `null`, or `{"power": {"theta": [5], "alpha": [5], "beta": [5]}, "share": {...}}`.

- [ ] **Step 1: Extend the reference script.** It reads `areas-v1.json` with `json` and computes the area values with numpy alone from the filtered channels' `numpy.fft.rfft` coefficients it already has: subtract the mean over channels, multiply by the weight matrix, `2 |y|² / (500 × 187.5)` per bin, sums over the band bins and over bins 2 to 90, the mean over the usable segments of the window, the quotient. It copies no value from the Rust.

- [ ] **Step 2: Regenerate the two JSON files** with the script, as stage 2 Task 8 Step 2 does. Read the output: the desk file has area values from second 6; every share is between 0 and 1.

- [ ] **Step 3: Extend the two tests** of `tests/analysis_reference.rs`: in the ungated run, `areas` is `null` exactly where the Rust has `None`, and otherwise every `power` and `share` agrees within 1e-6 relative (or 1e-12 absolute).

- [ ] **Step 4: Run them.** `cargo test --features analysis --test analysis_reference` and `uv run pytest tests/python/test_analysis_reference.py`. Expected: PASS, 2 and 2. If the Rust and the Python disagree, the JSON is never edited by hand: find the cause, fix the one that departs from this plan, regenerate.

- [ ] **Step 5: Write the section "Area activity" of `docs/analysis.md`.** What is computed: the formula of Task 2, the two readings, when a second has values. Where the weights come from: the head model and inverse of Global Constraints, the sensor sites and the 15 mm placement uncertainty (a judgement, not a measurement), the file's name, version and checksum, and the two commands that check and rebuild it. What the values can and cannot say, with the design's numbers (section 8) marked as simulated and not measured on a headset: four sensors with an unknown reference give three independent signals; a noisy planted source is named in the correct area 43 % of the time with these weights against 20 % by chance (85 of 200 runs; by area 20, 19, 13, 16 and 17 of 40) and 39 % with the sensors moved 15 mm (`MODEL_REPORT.md` section 4b, eLORETA; the design quotes the beamformer's 45 % and 42 %); a source under C3 or C4 was named correctly 20 times of 20; of the runs answered Middle with these weights 26 % had the source there, so Middle reads as "not clearly one of the other four"; no link between areas is computed. The left and right channel labels have not been confirmed on a headset. Under "What has and has not been checked": the known-answer tests, the comparison with numpy, the rebuild check, and that no area value from a worn headset has been looked at (the committed worn recording has no usable segment under the provisional thresholds). `text` and `bash` fences only. Say what is computed; do not say that activity of a brain area was measured.

- [ ] **Step 6: Run every check in Global Constraints (including `mkdocs build --strict` and the full `uv run pytest`), then commit.**

```bash
git add scripts/analysis tests/fixtures tests/analysis_reference.rs docs/analysis.md README.md
git commit -m "analysis: area values compared with an independent numpy reference; documented"
```

- [ ] **Step 7: Report.** List: every builder's call above; the checksum; the numbers the build's checks printed; `docs/analysis.md`'s new section as text for the owner to read before it is pushed; any expected value in this plan that turned out wrong, with what the code gives and why.
