# Protocol

The headset sends a stream of 20-byte packets after the byte `0xAA` is written to the data channel. Each fact says how it is known: **live** (observed on one headset on 2026-12-16), **BrainFlow** (the MIT-licensed enophone driver in the BrainFlow repository) or **app** (read in the vendor's Android app).

## Packet

|Bytes|Contents|
|-|-|
|0-1|`b` `S` (0x62 0x53).|
|2-3|A big-endian 16-bit counter that goes up by 1 per packet.|
|4-7, 8-11, 12-15, 16-19|A big-endian signed 24-bit sample, then a tag byte, for each of the four channels.|

The tags are 0x10, 0x11, 0x12, 0x13 in that order: 9,996 of 9,996 packets live; app. The app accepts a packet when each tag byte has its high six bits equal to 000100.

The counter wraps at 65,536.

## Start of a stream

One capture read from the very first byte (live) holds, in order:

1. the byte `0xAA`;
2. 7 bytes that look like the tail of a packet;
3. 2 whole packets with ordinary tags and counters 40081 and 40082;
4. 5 packets with tags 0x50 to 0x53 and counters 0 to 4;
5. ordinary packets from counter 5 on.

So the counter restarts at 0 at the start of a stream and the first 5 packets of the new count are marked. The app discards packets with those tags. What the tags mean is not known. That the two packets before them are leftovers from before the start byte is a guess.

## What the decoder does

- If packets with tags 0x50 to 0x53 are seen in the first second of a connection, every packet before the last of them is left out of the decoded stream (it stays in `raw.bin`), and sample 0 is the first packet after them. If none is seen, as when a stream is joined part-way, sample 0 is the first whole packet.
- After sample 0 a packet is accepted only with tags exactly 0x10, 0x11, 0x12, 0x13. This is stricter than the app's rule; all 11,407 ordinary packets seen live have those tags.
- A packet with any other tag pattern counts as a framing error. The decoder searches for the next `bS`, and the samples it skipped are reported as lost by the counter.
- Lost samples are counted from counter gaps after sample 0 only, so the restart of the counter at the start of a stream is not reported as a loss.
- The gap is the step of the counter less 1, modulo 65,536. A counter equal to the one before it is therefore counted as 65,535 lost samples, and a counter that goes back by `k` as 65,535 - `k`. With a 16-bit counter these cannot be told from a real loss of that length. What the headset does in such a case has not been observed.
- A sample is converted to microvolts as count x 5 / 2^23 / 100 x 10^6.

## Not ready

On the pairing-mode channel the headset answers with the 10 bytes `FF 01 00 02 00 0A 10 05 01 00` (live, app). See [Troubleshooting](troubleshooting.md).
