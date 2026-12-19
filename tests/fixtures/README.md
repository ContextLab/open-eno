# Test fixtures

The first two files were recorded on 2026-12-16 from an enophone read over a
macOS serial port after the start byte was written. They hold the raw bytes as
received. `desk_6min.bin` was recorded the same day by a different route,
described in its entry.

| File | Size | Contents |
|-|-|-|
| `start_6s.bin` | 28,328 bytes | Begins at the first byte after connect. Whether the headset was on or off the head was not recorded. |
| `worn_cues_40s.bin` | 199,936 bytes | Begins 2 seconds after connect. Recorded on the project owner's head during 8-second segments of relax, blink, relax, jaw clench, relax. Published with the owner's permission. |
| `desk_6min.bin` | 1,872,561 bytes | Recorded on 2026-12-16 over the direct RFCOMM route on macOS (`examples/rfcomm_probe.rs`), with the headset lying on a desk, not worn. 375 seconds, 93,627 packets. Begins with the echoed byte `AA` and stale packets before the packet counter restarts at 0. The counter wraps from 65535 to 0 once. No samples were lost. |
| `restart_cut_packet_5s.bin` | 22,112 bytes | Recorded 2026-12-16 over the direct RFCOMM route on macOS, headset on a desk, 5 seconds; the stale packet before the counter restart is cut short. |

## Analysis fixtures

| File | Contents |
|-|-|
| `analysis/worn_cues_40s.json`, `analysis/desk_6min.json` | Reference values for the analysis of the two captures of the same names, computed with numpy and scipy (below). |
| `analysis/area_plants.json` | Two sensor patterns, in microvolts per nAm and in the channel order A2, A1, C4, C3, for the area tests. `under_c3` is the mean lead field of the 39 sources of the head model within 15 mm of the source nearest sensor C3, on the same hemisphere; `under_c4` is the same for the 37 sources around the one nearest C4. The lead fields are as the forward model gives them, not re-referenced, rounded to 6 decimals. They are computed values from a standard head (fsaverage), not recordings. |

`analysis/worn_cues_40s.json` and `analysis/desk_6min.json` hold what `scripts/analysis/reference.py` computes from `worn_cues_40s.bin` and `desk_6min.bin`: the analysis of each capture in numpy and scipy, written from the description in `docs/analysis.md` and sharing no code with the Rust. Each file has the number of samples, the two app-style scores, and two runs of the capture, one line a second: `gated` with the provisional contact and amplitude limits (usable segments, contact classes, app-style values) and `ungated` with no limits (indices, muscle level, z values, the baseline, the links, and the area values as five rows of theta, alpha, beta and 1 to 45 Hz power, not rounded; in the worn file also the band powers). They are computed values, not recordings. `tests/analysis_reference.rs` compares the crate with them.

They are made from the captures in two steps, and are never edited by hand:

```bash
cargo run --example bin_to_recording -- tests/fixtures/worn_cues_40s.bin <folder 1 outside the repository>
uv run python scripts/analysis/reference.py <folder 1> tests/fixtures/analysis/worn_cues_40s.json --band-powers
cargo run --example bin_to_recording -- tests/fixtures/desk_6min.bin <folder 2 outside the repository>
uv run python scripts/analysis/reference.py <folder 2> tests/fixtures/analysis/desk_6min.json
```

`tests/python/test_analysis_reference.py` repeats both steps in a scratch folder and checks that the committed files are what the script computes.

`area_plants.json` is written by `scripts/model/build_weights.py --write`
together with the weights file `src/analysis/data/areas-v1.json`, and compared
with a fresh build by `--check`:

```bash
uv run --no-project --python 3.12 \
    --with-requirements scripts/model/requirements.txt \
    python scripts/model/build_weights.py --cache <folder outside the repository> --check
```

The script needs MNE-Python and downloads MNE's fsaverage files into the cache
folder once. Neither is needed to run the tests that read the fixture.
