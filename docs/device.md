# Device

Each fact says how it is known.

- **Live**: observed on one enophone headset on 2026-12-16.
- **BrainFlow**: from the MIT-licensed enophone driver in the BrainFlow repository (`brainflow-dev/brainflow`).
- **App**: read in the vendor's Android app (version 3.2).

No code or assets from the app are in this repository.

## Connection

|Fact|How known|
|-|-|
|The headset uses classic Bluetooth (BR/EDR), not Bluetooth LE.|Live (the Android device record).|
|Android shows the name `enophone`, and the app accepts only that name, case-insensitive. A Mac showed the same headset as `enophone (work)`.|Live, app.|
|The data service is the Serial Port Profile (class 0x1101), service name `SPP Dev`, RFCOMM channel 1.|Live on macOS and Android; BrainFlow.|
|The service list depends on the headset's state. In pairing mode it lists `CSR GAIA` on channel 2 and no channel 1.|Live.|
|Channel 2 answers with the 10 bytes `FF 01 00 02 00 0A 10 05 01 00`, which the app calls "device not ready".|Live, app.|
|After the channel opens, the app writes one byte, `0xAA`, and reads.|App.|
|On a Mac the first bytes arrived about 10 ms after that write.|Live, one capture.|

Whether the stream would start without the byte `0xAA` is not known.

The library opens the serial port that the operating system makes for the paired headset. It writes the single byte `0xAA` and nothing else. It does not open the `CSR GAIA` control channel.

## Signal

|Fact|How known|
|-|-|
|Four channels, in the order A2, A1, C4, C3.|BrainFlow, app. Not checked against the hardware; a blink and jaw-clench recording is consistent with two ear and two scalp sensors but does not show left from right.|
|250 samples a second.|BrainFlow, app. Live: 249.3 over 40 s by host clock.|
|Microvolts = sample x 5 / 2^23 / 100 x 10^6.|BrainFlow, app. Not independently calibrated.|
|The stream has no battery, motion or heart fields.|App.|

The library delivers the data as recorded, in microvolts, with no filtering and no re-referencing. On one recording the A2 sensor carried about 170 microvolts of mains hum; that is an observation from one recording.

## Unknown

- Whether the stream starts without the byte `0xAA`.
- What the five start-up packets with tags 0x50 to 0x53 mean (see [Protocol](protocol.md)).
- Which of the left and right sensors each channel is.
