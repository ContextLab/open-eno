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
