# Recordings

`Headset.record(directory)` writes a recording folder with these files:

|File|Contents|
|-|-|
|`raw.bin`|The bytes exactly as received.|
|`meta.json`|Metadata.|
|`markers.jsonl`|One marker per line.|
|`clock.jsonl`|About one line a second, `{"sample", "unix_time"}`.|
|`recording.bdf`|A BDF+ file derived from the other files.|

`raw.bin` with `meta.json` is the source of truth; the other files are derived. A recording with no samples has no `recording.bdf`. `record` refuses a folder that already holds any of the five files.

`raw.bin`, `markers.jsonl` and `clock.jsonl` are written as bytes arrive. `meta.json` says `"finished": false` from the start and is rewritten when the recording is closed. The Rust library can also leave a recording without closing it (`RecordingHandle::abandon`): nothing more is written to the folder, which then holds a recording that was never closed.

Closing writes `meta.json` and `recording.bdf` by the folder's path. The library notes which folder that path named when the recording began (on macOS and Linux its device and file numbers) and looks again before it writes either file: if the path no longer names that folder (it was moved or removed, or another folder or a link has its name), nothing is written and closing fails (`OSError` in Python, an `io::Error` holding `record::FolderChanged` in Rust). The folder the recording began in then holds a recording that was never closed. This holds too when the library closes a recording itself because the link dropped; the error is then given by the recording's `close`. A path that is a link to a folder is refused as a recording folder. Both files are written under a temporary name (`meta.json.tmp`, `recording.bdf.tmp`), created new after anything left under that name is removed, and then renamed; a link under any of those names is replaced, not followed.

## Where a recording starts

The first recording opened on a connection before 300,000 bytes (about 60 seconds) have arrived starts at the first byte of the connection, so its sample numbers are the stream's. Any other recording starts when it is opened and numbers its samples from there.

## Sample numbers and lost samples

Sample 0 is the first sample decoded from `raw.bin`. Lost samples count in sample numbers: a marker's `sample` is the index the next sample had when the marker was placed. Lost samples are found from gaps in the packet counter (see [Protocol](protocol.md)).

A recording that starts in the middle of the stream has no start-up packets. The decoder holds back up to 250 packets (1 second) in case start-up packets follow, then makes them samples 0, 1, and so on. Packets held back count in a marker's `sample`, and a recording that ends within that second keeps them: they are read back, replayed and exported like any other samples.

## meta.json

|Field|Meaning|
|-|-|
|`format`|`open-eno-recording`|
|`version`|`1`|
|`device`|`enophone`|
|`sample_rate`|Samples a second.|
|`channels`|Channel names in column order.|
|`microvolts_per_count`|Scale from a raw count to microvolts.|
|`participant`|The `participant` given to `record`, or `null`.|
|`started_unix`|Seconds since the Unix epoch at the start of the recording.|
|`finished`|`false` until the recording is closed.|
|`samples`|Sample positions: samples received plus samples lost. Set when the recording is closed.|
|`lost`|Samples lost. Set when the recording is closed.|
|`library_version`|The version of the library that wrote it.|

## markers.jsonl

Each line is `{"label", "sample", "unix_time"}`: the text, the sample number, and the host time in seconds since the Unix epoch when the marker was placed. The Rust library can also place a marker at sample 0 after the recording has begun (`mark_at_start`), for something that held from the first sample on; such a line comes after the markers placed before it, so the file is not always in order of sample.

## recording.bdf

A BDF+ file with four EEG signals, `EEG A2`, `EEG A1`, `EEG C4` and `EEG C3`, plus one `BDF Annotations` signal. The EEG signals are at 250 Hz, 24 bits a sample, unit uV. The header declares digital values of plus and minus 7864320 for physical values of plus and minus 46875 uV, which makes the scale exactly 5 / 2^23 / 100 x 10^6 microvolts per count. A count beyond that range is stored unchanged. Lost samples repeat the previous value and are marked by a `lost <n>` annotation. When the sample count is not a whole number of seconds, the last one-second record is padded and marked by a `padding` annotation.

Each one-second record has 120 bytes for annotations. An annotation that does not fit in its own record goes into the next record with room, with its own onset; if annotations remain after the data, padded records are added at the end to hold them. A marker label longer than 80 bytes is cut to at most 80 bytes at a character boundary in the BDF file, and the bytes 0x00, 0x14 and 0x15 become spaces; other text, non-ASCII included, is stored as UTF-8. `markers.jsonl` keeps the label as given.

The files were opened with MNE and pyedflib during development and gave the same microvolts as the raw data.

## Reading

`read_recording` returns the recording whole: `data` has one row per sample received, in microvolts. `replay` yields chunks of 25 samples; the last chunk can be shorter. Both are in [API](api.md).
