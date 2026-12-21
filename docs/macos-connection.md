# macOS connection

This page is a dated account of connecting to the headset from one Mac (macOS on Apple silicon) on 2026-12-16. It records what was tried, what was observed, and the outcome. It describes one machine on one day.

## Serial port

- A connection through the serial port returned data for one session per start of the Bluetooth service. After that session was closed, later connections opened but returned no data.
- Disconnecting and reconnecting the headset, turning the Mac's Bluetooth off and on, and switching the headset off and on did not bring data back. Restarting the Bluetooth service (`bluetoothd`) did.
- After the direct sessions described below, three serial attempts (`hardware_check`, 3 rounds of 4 seconds) each opened the port and returned no data within 5 seconds. A direct session right after still worked (356 samples in 2 seconds).

## Serial port first

After a further restart of the Bluetooth service (14:48 that day), the library's serial path was run as the first session: `hardware_check` on the serial port, 3 rounds of 6 seconds. Round 1 gave 1500 samples, 0 lost, and a rate of 247.7 a second. Rounds 2 and 3 opened the port and returned no data within 5 seconds. Before that restart, a plain read of the serial port that used none of the library's code also returned 0 bytes in 4 seconds.

## Direct open after a serial session

A direct open tried after those serial rounds, on the same Bluetooth service process, failed twice (waits of 1 s and 3 s before the open) with the returned code `0xe00002bc`. This time the Bluetooth service logged the request and refused it:

```text
OI_RFCOMM_Connect failed (status=911)
```

Earlier that day, on a service process on which no serial session had returned data, 15 direct sessions in a row had worked, including one right after three serial attempts that returned no data. After the serial session that returned data, the data channel could not be connected again by either route; the next step taken was a restart of the Bluetooth service.

## Saved service list

- The Mac reported a service list without the `SPP Dev` record while the headset was switched on normally. The same list was reported after the Bluetooth service restart. Earlier the same day the list had included `SPP Dev` on channel 1.
- Throughout the direct sessions the list held 11 records. One was of the serial port class (0x1101): `CSR GAIA`, on channel 2. The others were three `Headset` records on channel 11, one `Hands-Free unit` record on channel 10, and six unnamed records with no RFCOMM channel. The `--channel 1` option of the probe was used to open channel 1.

## Direct open

`examples/rfcomm_probe.rs` is the tool that was used. It opens the RFCOMM channel through Apple's IOBluetooth framework, writes the start byte `0xAA` once, reads, closes the channel and decodes what arrived. The two commands:

```text
cargo run --example rfcomm_probe -- list
cargo run --example rfcomm_probe -- read --seconds N --channel 1 --settle S
```

### Failed open

The first direct open, as the first session after the Bluetooth service restart, was issued about 0.1 seconds after the program started. It failed with the returned code `0xe00002bc` after 3.1 seconds. The service logged no open request. The framework's own log line was:

```text
API MISUSE: <private> can only accept this command while in the powered on state
```

followed by a line that the channel timed out waiting to open. On this macOS, IOBluetooth loads a shim over CoreBluetooth (the log shows "Loading Shim Coordinator"); the open was issued before that manager had reached its powered-on state.

### Working opens

After pumping the run loop for 3 seconds before the open (`--settle 3`), the open worked: the first byte arrived 8.9 ms after the write, and 22,141 bytes arrived in 5 seconds (1,102 samples, 0 lost). Single tries with 0.3, 0.6, 1.0 and 1.5 seconds of pumping all worked as well. Three more direct sessions back to back, without a restart, all worked (1,099, 1,102 and 1,121 samples, 0 lost).

### Ten rounds

Ten rounds of connect, read for 5 seconds, close, in a row on the same Bluetooth service process. All ten returned data and none lost a sample.

|Round|Samples|Lost|
|-|-|-|
|1|1099|0|
|2|1102|0|
|3|1099|0|
|4|1102|0|
|5|1099|0|
|6|1102|0|
|7|1114|0|
|8|1111|0|
|9|1102|0|
|10|1108|0|

In 3 of the 10 rounds (3, 5 and 10) the probe's decoder counted 1 framing error. In the rounds examined, it was a stale packet cut short right before the counter restart at the start of the stream. The decoder in this version does not count damage before sample 0, so it reports 0 framing errors for these captures. The capture of round 3 is the test fixture `tests/fixtures/restart_cut_packet_5s.bin`.

By the same arithmetic as the rate in the table below, these rounds give 1,099 to 1,114 samples in 5 seconds of read time, 220 to 223 a second.

### 375-second capture

The headset lay on a desk, not worn.

|Quantity|Value|
|-|-|
|Duration|375 s|
|Bytes|1,872,561|
|Whole packets|93,627|
|Samples decoded|93,620|
|Lost|0|
|Framing errors|0|
|Whole packets per second of read time|249.67 (93,627 / 375)|

The rate in the table is whole packets divided by the 375-second read time on the host clock, not a measurement of the headset's clock. At 250 a second, 375 seconds would hold 93,750 packets; 93,627 arrived, 123 fewer.

The stream began with the byte `AA` (the echo of the start byte), as did every capture of the day that was saved from its first byte. The first packet counter was 1114 at byte offset 8 (stale packets), then the counter restarted at 0. All later counter steps were 1. The counter wrapped from 65535 to 0 once, with no loss. This capture is the test fixture `tests/fixtures/desk_6min.bin`.

## Outcome

(a) the native open works repeatedly.

After a serial session that returned data, the data channel could not be connected again by either route on the same Bluetooth service process.

The library in this version still connects through the serial port path given to `connect(port)`. A native macOS transport is not implemented in this version.

## Not known

- Why the serial port serves one session per start of the Bluetooth service.
- Why the saved service list lacks the data service.
- The shortest reliable wait before the open, and the proper readiness signal.
- Why a serial session that returned data leaves the data channel unavailable.

## Not run

- An experiment with the serial port held open by one process while a second process opens it. (The serial-first experiment was run; see [Serial port first](#serial-port-first).)
