# App: saved sessions

This page is for someone who wants to read the sessions the Mac app saves from their own code. It describes the files as the app writes them.

This stage of the app was tested on replayed recordings only. No session has been run with a headset.

## Where sessions are saved

Each session is one folder inside the sessions folder. The sessions folder is `open-eno` in Documents unless the settings name another folder.

Nothing is saved when a session is started with saving off, or when it runs on a recording that was opened for viewing.

## The session folder

A session folder is named after the session's start time in UTC and its kind, for example `2026-12-17T19-02-21Z-focus`.

|File|Contents|
|-|-|
|`session.json`|what the session was: kind, times, tasks, parts, counts|
|`metrics.jsonl`|one line of JSON for each second of analysis|
|`part-01`, `part-02`, ...|one recording folder for each link, as described in [Recordings](../recordings.md)|

There is always a `part-01`. A session whose link was never lost has only that part. Each part is a whole recording by itself and can be read alone.

## `session.json`

|Field|Contents|
|-|-|
|`format`|`open-eno-session`|
|`version`|1|
|`id`|the session's id; the folder is named after it|
|`kind`|`focus`, `meditation` or `record_only`|
|`started_unix`|host time of the start, in seconds since 1970|
|`planned_s`|the planned length in seconds, if one was set|
|`actual_s`|the length in seconds on the session timeline, gaps included; `null` until the session has ended|
|`finished`|`true` once the session has ended and its files are closed|
|`ended_by`|`user`, `planned_length`, `source_ended`, `limit` (the session reached the most the app keeps of one session) or `quit` (the app was quit or its window closed); `null` until the session has ended|
|`app_version`, `library_version`|the versions that wrote the session|
|`model`|the name of the head model of the area values|
|`measure`|which measure the screens showed first: `app` or `own`|
|`analysis`|the configuration of the analysis, with the numbers of the state rule|
|`sound`|the sound settings in use, as the page gave them|
|`source`|`replay` or `headset`|
|`baseline_end_s`|the session second at which the first baseline closed, if it did|
|`seconds`|seconds under each label, for both measures (below); `null` until the session has ended|
|`scores`|the app-style scores (below); `null` until the session has ended|
|`parts`|one entry for each part (below)|
|`tasks`|one entry for each task stretch (below)|
|`save_error`|the first thing that went wrong while saving, as a sentence; `null` when nothing did|
|`note`|something else to know, as a sentence (the session ended at a limit, the analysis stopped for a stretch); `null` when there is nothing|

No path appears in `session.json`: parts are named by their folder inside the session folder.

### Parts

|Field|Contents|
|-|-|
|`dir`|the part's folder: `part-01`, `part-02`, ...|
|`began_unix`|host time at which the part's link began|
|`first_session_sample`|the position on the session timeline of the part's sample 0|
|`gap_before_s`|seconds between the end of the part before and the start of this one; 0 for the first part|
|`new_baseline`|whether a new baseline began with this part|
|`baseline_end_s`|the session second at which the baseline begun in this part closed, if it did|
|`samples`|sample positions in the part, lost ones counted; `null` while the part is open|
|`lost`|samples lost in the part; `null` while the part is open|
|`unused_rows_at_end`|rows at the end of the part that the analysis held back and did not use|
|`recorded`|false when the part's recording could not be started: the part then has no folder, and its lines are in `metrics.jsonl` all the same|
|`jumps`|places inside the part from which its samples lie further on on the session timeline (below); empty in most parts|

### Tasks

A task stretch is a stretch of the session with one label. A session always has at least one stretch; its label is `null` when no task was named.

|Field|Contents|
|-|-|
|`label`|the task's label, or `null`|
|`start`|where the stretch begins: `part` (from 1) and `sample` (in that part's own recording)|
|`start_s`|the same place in seconds on the session timeline|
|`end`, `end_s`|where the stretch ends; `null` while it is open|

### Positions

The session timeline counts sample positions from the session's first sample, at 250 a second. Sample `s` of a part lies at position `first_session_sample + s`, unless the part has jumps: then, from the last jump whose `sample` is at most `s`, it lies at that jump's `session_sample + (s − sample)`. A position between two parts, or skipped by a jump, lies in a gap and has no sample.

A jump is written when a link went silent for longer than the packet counter can express and then carried on: the recording's sample numbers run on, and the session's time moved by what the clock measured. Each jump has `sample`, `session_sample` and `baseline_end_s` (the second at which the baseline begun at the jump closed, if it did).

Line `n` of the analysis covers the positions `(n − 1) × 250` to `n × 250 − 1`.

## `metrics.jsonl`

Each line is the line the analysis makes for one second. How each field is computed is in [Analysis](../analysis.md#the-line-of-each-second). The fields are `second`, `usable_fraction`, `contact`, `band_power`, `areas`, `app`, `app_clean`, `app_state`, `focus`, `calm`, `muscle`, `in_baseline`, `baseline`, `focus_z`, `calm_z`, `state` and `links`.

- `baseline` and `links` are in the line that produced them and in no other. A reader keeps the last one seen.
- `areas` is five bare rows `[theta, alpha, beta, total]` in the order of the weights file, rounded to 4 significant figures.
- The thresholds of the state rule are provisional.
- A line without an index is a second with no reading. It is never filled in.
- An app-style value with `app_clean` false came from a window in which a contact was off or samples were unusable.
- The states say what the rule computed. They are not a measurement of a mental state.

These are numbers computed from four sensors. They are not a measurement of how calm or focused you were.

The file grows by about 1.2 kB a second. A session of 160 seconds measured 193,452 bytes, which is about 4.4 MB an hour.

## The two measures

Every line carries both measures.

- The app-style measure (`app`, `app_clean`, `app_state`) compares two ratios against fixed levels. It needs no baseline.
- The baseline-relative measure (`focus`, `calm`, `focus_z`, `calm_z`, `state`) compares two indices against the session's own baseline.

The `measure` setting chooses which one the screens show first. Both are always saved.

## Seconds and scores

`seconds` holds, for each measure (`app` and `own`), the number of seconds under each label: `baseline`, `focused`, `calm`, `neither`, `no_reading`, `unassigned`. `no_index` counts the seconds without a value of the measure, whatever label they carry. `gap_without_lines` counts the whole seconds that have no line; they are counted as `no_reading` in both measures.

`scores` holds the app-style scores: of the seconds with a ratio, the percentage at or above its level (calm 1.3, focus 0.4), rounded to a whole number. `counted_s` is the number of lines with app-style values and `not_clean_s` the number of those whose `app_clean` is false.

## Markers

The app places these markers in a part's `markers.jsonl`:

|Marker|When|
|-|-|
|`session start`|at sample 0 of `part-01`|
|`task: <label>`|at the start of each task stretch, and at sample 0 of each later part for the task then running; `task: (none)` when there is no label|
|`baseline end`|when the app learnt that the baseline had closed|
|`marker: <text>`|when a marker was added by hand|
|`session end`|at the end, if the link was still up|

`baseline end` is placed when the app learnt of it, which is a little after the second itself. The exact second is the part's `baseline_end_s`.

## The baseline

From the second the settings give (60 by default) the baseline is tried at each second, and it closes when it has enough usable values: at least 45 kept seconds, as [Analysis](../analysis.md#baseline) describes. Until then it stays open, so it may close later than its setting. In a session with too little usable signal it never closes: `baseline_end_s` stays `null`, every line has `in_baseline` true, and no line has a z value.

## A lost link

When the link is lost the session waits. When the link comes back a new part begins.

- A gap of at most 65,535 samples (262.14 seconds) keeps the baseline. The seconds of the gap have lines without a reading.
- A longer gap, or one of unknown length, starts a new part with a new baseline (`new_baseline` true). The part begins at the next whole second of the timeline. The seconds of the gap have no lines and are counted in `gap_without_lines`.
- The headset numbers its packets with a counter that repeats after 65,536 samples. A gap inside one link that is longer than the counter can express is caught by the clock: when the clock says at least 131.072 seconds more than the counter and the samples that arrived with it account for, the gap is treated as a long gap. No new part begins, since the link was not lost; the part gets a jump (see Positions) and a new baseline begins.

The analysis works on whole seconds and holds back rows until it has a whole chunk in place. Rows it still held when a part ended are not used; their number is `unused_rows_at_end`.

If a part's recording cannot be started or closed, the session goes on and says so; the session is then not saved whole. A part whose recording could not be started has `recorded` false and no folder, and the Log lists the session with what it has.

A planned length also ends a session that is waiting for its link.

## What a session can hold

The app ends a session, with `ended_by` `limit` and a sentence in `note`, when it has 86,400 lines (the seconds of 24 hours of signal) or its timeline reaches 7 days less one hour. A session holds at most 1000 parts (the link that would begin part 1001 ends the session) and at most 1000 task stretches and 100,000 markers, counting every marker of every part and the app's own among them (one more is refused with a sentence; the last place is kept for `session end`). A silence inside a link that would take the timeline past its limit ends the session too. These are the limits within which the Log reads a session, so the app writes no session its own Log refuses.

## Quitting, crashes and power loss

Quitting the app or closing its window ends a running session as ending it by hand does, with `ended_by` `quit`. The app waits at most 10 seconds for the session's files; if they are not written by then, the folder is left as an unfinished session.

If the app crashes or is killed during a session, the folder stays as it was at that moment:

- `session.json` has `finished` false, and `actual_s`, `ended_by`, `seconds` and `scores` are `null`. The last task stretch has no `end`.
- `metrics.jsonl` holds the lines written so far. Its last line may be cut short.
- The open part is a recording that was not closed. It still reads, with `finished` false in its `meta.json`.

The Log lists such a session as unfinished, with its length and counts taken from the lines that are there.

What the app asks the system to put on the disk, and so what is there after the power fails (this was not tested by cutting the power):

- `session.json` is written under another name, put on the disk, and renamed over the old file; then the rename is put on the disk. After a power loss it is the version of the last change that was written (the start, a task switch, the close of a baseline, a lost or a new link, a jump, the first save error, the end), never a part of one.
- `metrics.jsonl` is put on the disk every 10 lines and at the end of the session. Up to the last 10 lines can be missing, and the last line there may be cut short.
- The files of a part's recording are written by the library, which does not ask for them to be put on the disk; the app asks once the part is closed (the link was lost or the session ended). Of a part that was open, what is on the disk is whatever the system had written by itself.

## When saving fails

The first thing that goes wrong while saving is said in the `session` event at once (`save_error`), written into `session.json`, and shown in the Log. The session itself goes on.

- A line that cannot be written whole (a full disk) is taken off the file again, and no more lines are written: `metrics.jsonl` ends with its last whole line.
- If the session folder is removed, moved away or replaced by another folder during the session, this is said once it was found so before two lines one after the other (within about two seconds). A folder that cannot be looked at for a while (a drive that answers with an error) is not taken for gone: saving goes on and nothing is said. A folder that is back under another identity, as after a drive was mounted again, is the session's own if its `session.json` holds the session's id: the lines then go on at the end of the `metrics.jsonl` that is there. The recording of the part that was open cannot be carried over like this, and that is said when the part closes.

### What the checks assume

The app notes which folder it made for a session (the folder's device and file numbers) and looks at it again right before each thing it writes into it: `session.json`, a new part, a marker, and the files a recording gets when it is closed. A new part's folder is made by the app itself and must not exist before; a recording is closed only into the folder it was begun in, and is otherwise left unclosed (`"finished": false` in its `meta.json`); the library makes the same check itself where it writes those files, also when it closes a recording because the link ended. If the folder under the session's path is no longer that folder, and does not hold this session's `session.json` either (as a drive that was taken out and put back does), the app writes nothing more under that path and says so.

These checks protect against a session folder or a recording that was prepared by someone else, and against a folder that changes or disappears during a session. They do not protect against another program running as the same user that races the app between a check and a write, which the operating system does not let an app rule out.

## The Log and the CSV

The Log is built from the session folders each time. There is no database.

The CSV has one row for each task stretch of every session, oldest session first. Lines end with CR LF. The app asks where to save it with the system's save panel and offers the name `open-eno-work-log.csv`.

|Column|Contents|
|-|-|
|`session_id`|the session folder's name|
|`kind`|`focus`, `meditation` or `record_only`|
|`finished`|`true` or `false`|
|`session_start_utc`|for example `2026-12-17T19:02:21Z`|
|`task`|the stretch's label; empty when there is none|
|`stretch_start_utc`|when the stretch began|
|`start_s`, `end_s`, `duration_s`|seconds on the session timeline, with at most 3 decimals|
|`focused_s`, `calm_s`, `neither_s`, `no_reading_s`, `unassigned_s`|seconds under each label of the app-style measure|
|`own_baseline_s`, `own_focused_s`, `own_calm_s`, `own_neither_s`, `own_no_reading_s`, `own_unassigned_s`, `own_no_index_s`|the same for the baseline-relative measure|
|`start_part`, `start_sample`, `end_part`, `end_sample`|where the stretch begins and ends in the recording; the end is empty for an open stretch|

### Text in the CSV

A spreadsheet may run a cell that looks like a formula. The two text columns, `session_id` and `task`, are therefore written by one rule:

Every control character (tab, carriage return and line feed among them) becomes a space; then a single quote is put before any of `=`, `+`, `-`, `@` and their full-width forms that is the first character of the field or of a piece after a comma or a semicolon, not counting white space and double quotes in front of it; then the field is put in quotes with the quotes inside it doubled.

A spreadsheet shows a cell that begins with a single quote as text.

|Label|Written as|
|-|-|
|`deep-work`|`deep-work` (unchanged: the hyphen is inside a word)|
|`-x`|`'-x`|
|`a, -b`|`a, '-b` (the piece after the comma gets the quote)|
|`x;=1+1`|`x;'=1+1`|

The number columns are numbers the app formats itself and are written plain, so a negative number stays a number.

### What the Log reads

Session folders are passed from person to person, so the Log treats a session folder as input it cannot trust. A folder that breaks one of these limits is left out of the Log and named with the reason:

- a session is at most 7 days long on its timeline, gaps included, and every time and sample count in its files must fit in that;
- `metrics.jsonl` is read one line at a time. A line is at most 8 kB (the longest line the app wrote in its tests is 1860 bytes), there are at most 86,400 lines (the seconds of 24 hours of signal), and the file is at most 256 MB;
- each line must be exactly a line of the analysis: a line with a key the analysis does not write, at any depth, is refused. Only a last line that was cut short is forgiven;
- the seconds of the lines must rise from line to line;
- `session.json`, a part's `meta.json` and its `markers.jsonl` are at most 4 MB each;
- at most 1000 tasks and 1000 parts, at most 1000 jumps in a part, and every jump in order and within 7 days;
- of the recordings of one session, all parts together, at most 16 MB of `meta.json` and `markers.jsonl` files and at most 100,000 markers are read; when a session holds more markers, reading it says so;
- a part's folder must be named as the app names it (`part-01` for the first, and so on); for a part with `recorded` false nothing is looked for under that name;
- the session folder, its part folders and the files read in them must be real folders and files, not links.

The CSV is never written through a link: if something that is not a plain file has the name chosen for it, nothing is written.

## Opening a recording to view

A recording folder, or a session folder (its `part-01` is played), can be opened for viewing. The folder is chosen with the system's folder chooser and is checked before anything in it is played:

- it must be a real folder, and `raw.bin`, `meta.json`, `markers.jsonl` and `clock.jsonl` in it must be plain files, not links;
- a recording that is played is at most 24 hours long: `raw.bin` at most 432 MB and at most 21,600,000 sample positions, lost samples counted. The positions are counted from the bytes of `raw.bin` themselves, not taken from `meta.json`, and the count is held while playing too. `raw.bin` is read once, whole, and what is played is the bytes that were checked: nothing is read from the folder afterwards. `clock.jsonl` is not read;
- the counts in the `meta.json` of a closed recording must be exactly those its `raw.bin` decodes to. A recording that was never closed has no counts in its `meta.json`, and the decoded ones are used;
- `meta.json` and `markers.jsonl` are at most 4 MB each, `clock.jsonl` at most 16 MB.

A session that runs on a recording opened for viewing saves nothing.

## What the page can ask for

The app's window is a web page that asks the Rust side for things by command. The page never names a place on the disk.

|Command|Takes from the page|Confined by|
|-|-|-|
|`load_settings`|nothing|reads the app's own settings file|
|`save_settings`|the settings|the sessions folder in them must be the stored one; the numbers are checked|
|`choose_sessions_folder`|nothing|the folder comes from the system's folder chooser|
|`use_default_sessions_folder`|nothing|sets the folder back to the default|
|`open_replay`|a speed|the folder comes from the folder chooser and is checked as above|
|`set_replay_speed`|a speed|plays the recording that is already open, from its beginning; nothing is read again and no folder is named|
|`current_state`|nothing|answers the open recording's description, whether a session on it may be saved, and the newest `link`, `contact`, `metrics` and `session` payloads, whether a session is running (`running`), and what `start_session` answered for it together with its kind, planned length and whether it has sound (`started`); no path is in the answer|
|`start_session`|kind, planned length, task label, whether to save, sound settings|a label is at most 60 characters with no control characters; the sound settings are stored as data|
|`switch_task`|a label|as the task label; at most 1000 task stretches|
|`add_marker`|a text|as the task label; at most 100,000 markers|
|`end_session`|nothing||
|`list_sessions`|nothing|reads the sessions folder by the limits above|
|`read_session`|an id|the id must be the plain name of one folder in the sessions folder; that folder is read by the limits above|
|`export_csv`|nothing|the file's place comes from the system's save panel|
|`reveal`|an id, or nothing for the sessions folder|as `read_session`'s id; only a real folder inside the sessions folder is shown in the Finder|

What the Rust side writes, and how each write is kept from going through a link to another place:

|Written|Confined by|
|-|-|
|the session folder|made new in the sessions folder; a name that exists, a link included, is not used (`-2`, `-3`, ... is tried)|
|`metrics.jsonl`|made new in a session folder that is a folder itself; never opened if anything has the name. After the folder was away and is back, it is opened again only without following a link, and only if it is one plain file with no second name, in a folder that is a folder itself whose `session.json` (read by the Log's limits) holds the session's id; otherwise the folder counts as gone|
|`session.json`|written to a new file `session.json.tmp` (what has that name is removed first, not opened) and renamed over `session.json`, which replaces a link and does not follow it; the session folder must be a folder itself; nothing is written once the folder was found gone|
|a part's folder and recording files|the library makes them by the path the app gives: the app gives only a name that nothing has yet, in a session folder that is a folder itself. The library writes the closing files (`meta.json`, the BDF file) by that same path when the part closes; the app does not look again then|
|the settings file|as `session.json`, in the app's own settings folder|
|the CSV|as `session.json` beside the place the save panel gave; a place that is a link or a folder is refused. In a self-test run: a plain `.csv` name inside the run's folder|

The commands as the page calls them, with their arguments:

```text
load_settings()
save_settings({ settings })
choose_sessions_folder()
use_default_sessions_folder()
open_replay({ speed })                 speed may be left out (1)
set_replay_speed({ speed })            1 to 100; the open recording again at that speed
current_state()                        asked on load and whenever the window is shown again
start_session({ args })                args: kind, planned_s, task, save, sound
switch_task({ label })
add_marker({ text })
end_session()
list_sessions()
read_session({ id })
export_csv()
reveal({ id })                         id null: the sessions folder
```

A self-test run of the app (started by the tests with a folder of its own) has ten more commands, which a normal run does not register. They take no path from the page either: the recordings to play are named in the run's scenario file, and the page can only pick one of them by the name the scenario gives it.

```text
selftest_scenario()
selftest_source({ which })              which: a name in the scenario's "sources"; may be left out
selftest_open_replay({ which, speed })  which: a name in the scenario's "recordings"; may be left out
selftest_export_csv({ name })          a plain .csv name, written into the run's folder
selftest_switch_task_at({ label, second })
selftest_quit({ how })                 how: "exit" or "close"
selftest_broken_folder({ present })    a folder named broken-session with an unreadable session file, made or removed
selftest_remove_session_folder({ id })  removes the folder of that saved session
selftest_session_limit({ seconds })    the next session ends itself after that many seconds (10 to 3600), as at its longest length
selftest_block_next_part({ id })       puts a plain file where the session's next part (part-02) would make its folder
```

Two things in the page's own script exist for the checks: `setHeld` in `js/backend.js` drops
the events that arrive while it is set (a page that was frozen), and `liveStages` in
`js/scene3d/stage.js` lists the 3D views. Both do something only in a page whose `<html>`
element has the attribute `data-selftest`, which `selftest-screens.html` has and the app's
own page (`index.html`) has not: there `setHeld` sets nothing and the list stays empty.
Neither is put on `window`.

In the scenario file a source may carry `began_unix`: its links then begin at that time plus the source's own clock, so that test sessions fall on known days whatever the computer's clock says.

A hidden or covered window may get no events for a long time (see the web view notes). The page therefore asks `current_state()` when it loads and each time it becomes visible, and shows what that answers.

The events the page receives are `link`, `contact`, `trace`, `metrics` and `session`. The `session` event and the summary a session ends with carry `save_error` and `note` as `session.json` does. The `session` event also says at which session second the open baseline began (`baseline_from_s`: 0, or the start of the part that began after a long gap).

## Reading a session folder

Each part reads with the Python package, and the other two files are JSON. A part with `recorded` false has no folder, and a part with jumps places its samples by them:

```text
import json
from pathlib import Path

import open_eno

folder = Path("2026-12-17T19-02-21Z-focus")
session = json.loads((folder / "session.json").read_text())
lines = [json.loads(line) for line in (folder / "metrics.jsonl").read_text().splitlines()]


def session_sample(part, sample):
    """Where a part's sample lies on the session timeline."""
    for jump in reversed(part.get("jumps", [])):
        if jump["sample"] <= sample:
            return jump["session_sample"] + sample - jump["sample"]
    return part["first_session_sample"] + sample


for part in session["parts"]:
    if not part.get("recorded", True):
        print(part["dir"], "has no recording")
        continue
    recording = open_eno.read_recording(folder / part["dir"])
    print(part["dir"], recording.data.shape, session_sample(part, 0))
```

A session file written before `recorded` and `jumps` existed has neither; it reads as recorded and without jumps.
