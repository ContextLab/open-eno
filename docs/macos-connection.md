# macOS connection

This page is a dated account of connecting to the headset from one Mac (macOS on Apple silicon) on 2026-12-16. It records what was tried, what was observed, and the outcome. It describes one machine on one day.

## Serial port

- A connection through the serial port returned data for one session per start of the Bluetooth service. After that session was closed, later connections opened but returned no data.
- Disconnecting and reconnecting the headset, turning the Mac's Bluetooth off and on, and switching the headset off and on did not bring data back. Restarting the Bluetooth service (`bluetoothd`) did.
- After the direct sessions described below, three serial attempts (`hardware_check`, 3 rounds of 4 seconds) each opened the port and returned no data within 5 seconds. A direct session right after still worked (356 samples in 2 seconds).

## Saved service list

- The Mac reported a service list without the `SPP Dev` record while the headset was switched on normally. The same list was reported after the Bluetooth service restart. Earlier the same day the list had included `SPP Dev` on channel 1.
- Throughout the direct sessions the list held one channel, the one used for GAIA (channel 2). The `--channel 1` option of the probe was used to open channel 1.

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

In 3 of the 10 rounds (3, 5 and 10) the decoder counted 1 framing error. In the rounds examined, it was a stale packet cut short right before the counter restart at the start of the stream.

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
|Rate by host clock|249.67 samples/s|

The stream began with the byte `AA` (the echo of the start byte), as in every capture of the day. The first packet counter was 1114 at byte offset 8 (stale packets), then the counter restarted at 0. All later counter steps were 1. The counter wrapped from 65535 to 0 once, with no loss. This capture is the test fixture `tests/fixtures/desk_6min.bin`.

## Outcome

(a) the native open works repeatedly.

The library in this version still connects through the serial port path given to `connect(port)`. A native macOS transport is not implemented in this version.

## Not known

- Why the serial port serves one session per start of the Bluetooth service.
- Why the saved service list lacks the data service.
- The shortest reliable wait before the open, and the proper readiness signal.

## Not run

- Two serial-first experiments, planned for after a second restart of the Bluetooth service.
