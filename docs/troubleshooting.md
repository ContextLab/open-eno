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

One observation, on one Mac (macOS on Apple silicon, December 2026): after the first connection to the headset was closed, later connections returned no data. Disconnecting and reconnecting the headset, turning the Mac's Bluetooth off and on, and switching the headset off and on did not bring data back; restarting the Mac's Bluetooth service process (`bluetoothd`) did. The cause is not known. The investigation is not finished.
