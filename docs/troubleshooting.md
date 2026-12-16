# Troubleshooting

## Pairing mode and normal mode

The Bluetooth services the headset offers depend on its state (live, 2026-12-16).

- Switched on normally, it offers a serial port service named `SPP Dev` on RFCOMM channel 1. This is the data service.
- In pairing mode it lists a service named `CSR GAIA` on channel 2 and no channel 1.

Channel 2 answers with 10 bytes, `FF 01 00 02 00 0A 10 05 01 00`. The vendor's Android app calls this "device not ready". `connect` raises `NotReady` when the bytes it receives are exactly these 10 bytes and nothing more; the message says to switch the headset on normally.

On a Mac, if the serial port was saved while the headset was in pairing mode, the port can be mapped to channel 2. That was observed once on one Mac.

## No data

`connect` writes the start byte and waits up to 5 seconds for the first sample. It raises `NoData` if none arrives, and `OpenError` if the port cannot be opened.

After a connection has started, no byte for 5 seconds ends every stream with `Disconnected` and closes an open recording.

## macOS

On one Mac (macOS on Apple silicon, 2026-12-16), connections through the serial port returned data for one session per start of the Bluetooth service, while opening the RFCOMM channel directly through Apple's IOBluetooth framework worked repeatedly (10 of 10 rounds in a row) as long as no serial session had returned data on that Bluetooth service process. After a serial session that returned data, the channel could not be opened again by either route on the same Bluetooth service process. The account of what was tried and observed is on the [macOS connection](macos-connection.md) page.
