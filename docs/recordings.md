# Recordings

`Headset.record(directory)` writes a recording folder with these files:

|File|Contents|
|-|-|
|`raw.bin`|The bytes exactly as received.|
|`meta.json`|Metadata.|
|`markers.jsonl`|One marker per line.|
|`clock.jsonl`|About one line a second, `{"sample", "unix_time"}`: the host time of a sample that arrived.|
|`recording.bdf`|A BDF+ file derived from the other files.|

`raw.bin` with `meta.json` is the source of truth; the other files are derived. A recording with no samples has no `recording.bdf`. `record` refuses a folder that already holds any of the five files.

`raw.bin`, `markers.jsonl` and `clock.jsonl` are written as bytes arrive. `meta.json` says `"finished": false` from the start and is rewritten when the recording is closed.

`meta.json` and `recording.bdf` are each written under a temporary name in the folder, `meta.json.tmp` and `recording.bdf.tmp`, and then renamed. A file or a symbolic link already at the temporary name is removed (a link's target is left alone) and the temporary file is created new, so nothing is written through a link. A directory at the temporary name is left as it is, and the next name is used instead: `meta.json.1.tmp`, up to `meta.json.7.tmp`. No temporary file is left when the recording is closed.

## Where a recording starts

The first recording opened on a connection before 300,000 bytes (about 60 seconds) have arrived starts at the first byte of the connection, so its sample numbers are the stream's. Any other recording starts when it is opened and numbers its samples from there.

## Sample numbers and lost samples

Sample 0 is the first sample decoded from `raw.bin`. Lost samples count in sample numbers: a marker's `sample` is the index the next sample had when the marker was placed. Lost samples are found from gaps in the packet counter (see [Protocol](protocol.md)).

A recording that starts in the middle of the stream has no start-up packets. The decoder holds back up to 250 packets (1 second) in case start-up packets follow, then makes them samples 0, 1, and so on. Packets held back count in a marker's `sample`, and a recording that ends within that second keeps them: they are read back, replayed and exported like any other samples.

## clock.jsonl

The first line is for sample 0 and the following lines are for samples 250, 500 and so on, with a last line for the sample position at the end. A line is written only for a sample that arrived: when the sample a line is due at was lost, the line is written for the next sample received instead. A stretch of lost samples longer than a second has no lines inside it.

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
|`bdf_not_written`|`null` when `recording.bdf` was written. Otherwise the reason the closed recording has none, as text: `the recording has no samples`, or the message of the error that closing gave. Also `null` in a recording that was never closed, and absent from recordings written before this field existed.|

## markers.jsonl

Each line is `{"label", "sample", "unix_time"}`: the text, the sample number, and the host time in seconds since the Unix epoch when the marker was placed.

## recording.bdf

A BDF+ file with four EEG signals, `EEG A2`, `EEG A1`, `EEG C4` and `EEG C3`, plus one `BDF Annotations` signal. The EEG signals are at 250 Hz, 24 bits a sample, unit uV. The header declares digital values of plus and minus 7864320 for physical values of plus and minus 46875 uV, which makes the scale exactly 5 / 2^23 / 100 x 10^6 microvolts per count. A count beyond that range is stored unchanged. Lost samples repeat the previous value and are marked by a `lost <n>` annotation at the first lost sample. When several runs of lost samples start in the same one-second record, they share one annotation, `lost <n> in <m> gaps`, at the first lost sample of the first run; `n` is the total. The exact position of every lost sample can be found from `raw.bin` (`read_recording` gives them as `lost`). When the sample count is not a whole number of seconds, the last one-second record is padded and marked by a `padding` annotation.

Each one-second record has 120 bytes for annotations. Annotations are written in order of sample number. An annotation that does not fit in its own record goes into the next record, with its own onset, and the annotations after it follow it; if annotations remain after the data, padded records are added at the end to hold them. A marker label longer than 80 bytes is cut to at most 80 bytes at a character boundary in the BDF file, and the bytes 0x00, 0x14 and 0x15 become spaces; other text, non-ASCII included, is stored as UTF-8. `markers.jsonl` keeps the label as given.

### When recording.bdf is not written

The file holds one value for every sample position, lost samples included, and the lost count comes from the packet counter: one packet with a wrong counter can add up to 65,535 positions (262 seconds). `recording.bdf` is therefore not written when the lost samples number more than 10 times the samples received plus 15,000 (60 seconds' worth). A recording of 1,000 samples is exported with up to 25,000 lost samples and not with 25,001.

A packet whose counter is the same as that of the packet before it is read like any other step of the counter: as 65,535 lost samples. One such packet is over the limit in a recording of fewer than 5,054 samples received (about 20 seconds), which then has no `recording.bdf`. Whether the headset ever sends the same counter twice is not known; the capture files kept with the tests have no such packet.

The number of one-second records is limited as well, to the samples received times 11 divided by 250 (rounded up), plus 60, plus one for each marker, plus 2. With at most one `lost` annotation in a record, the lost samples cannot add records for their annotations; markers can, one each at most.

When that happens, or when the file cannot be written for any other reason, the recording is closed all the same and the other four files are complete: `meta.json` says `"finished": true`, has the full `samples` and `lost` counts and gives the reason in `bdf_not_written`, and `read_recording` and `replay` read the recording as usual. `Recording.close()` raises `OSError`, whose message gives the numbers and the limit; the same message is the text in `bdf_not_written`. In Rust, `RecordingWriter::close` returns an `io::Error` of kind `InvalidData` that holds an `open_eno::bdf::TooManyLost` or an `open_eno::bdf::TooManyRecords` with the numbers.

The files were opened with MNE and pyedflib during development and gave the same microvolts as the raw data.

## Reading

`read_recording` returns the recording whole: `data` has one row per sample received, in microvolts. `replay` yields chunks of 25 samples; the last chunk can be shorter. Both are in [API](api.md).
