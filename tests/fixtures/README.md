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
| `analysis/area_plants.json` | Two sensor patterns, in microvolts per nAm and in the channel order A2, A1, C4, C3, for the area tests. `under_c3` is the mean lead field of the 39 sources of the head model within 15 mm of the source nearest sensor C3, on the same hemisphere; `under_c4` is the same for the 37 sources around the one nearest C4. The lead fields are as the forward model gives them, not re-referenced, rounded to 6 decimals. They are computed values from a standard head (fsaverage), not recordings. |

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
