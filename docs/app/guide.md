# Using the app

The app runs a session from a saved recording, shows what it computes while the session
runs, and keeps each session as a folder. This version does not connect to a headset, and
nothing on this page has been run with one.

These are numbers computed from four sensors. They are not a measurement of how calm or
focused you were.

Every number on a screen is computed from the signal of the four sensors. How each one is
computed (the band powers, the two indices, the contact classes, the links between sensors
and the estimates for five areas) is in [Analysis](../analysis.md). The pictures on this
page were taken by the app's tests from a replayed recording that the tests synthesize; it
was not recorded from a person.

## Starting

![The Start screen before a recording is opened: the button "Open a recording", the playback speeds, the three session kinds, four lengths, and switches for music, the brain view and saving.](screens/start.png)

Until a recording is open, Start says that this version has no headset connection, and
"Start the session" cannot be pressed. "Open a recording" opens the system's folder chooser.
A recording is a folder as the `open-eno` library writes it
([Recordings](../recordings.md)). Once one is open, Start names it with its length and the
number of samples lost in it:

![Start with a recording open: its name, its length of 5 minutes, 7500 samples lost, and the button "Start the session".](screens/start-recording-open.png)

The playback speed (1 ×, 4 × or
16 ×) is how fast the recording is played; the session's own clock counts the recording's
seconds at any speed.

The three kinds are Focus (sound that follows the focus index), Meditation (slower sound
that follows the calm index) and Record only (no sound and no brain view). The length is 15,
25 or 45 minutes, or "Until I stop"; a session on a recording also ends when the recording
ends. The three switches turn the sound, the brain view and the saving of the session on or
off. "Recent sessions" lists the saved sessions, newest first; pressing one opens its
Summary.

## The fit check

![The fit check: a head with the headset on it, four contact marks, a card for each sensor reading Good, and the four filtered signals.](screens/fit.png)

The head carries a drawing of the headset and a mark at each of the four contacts. Each
sensor has a card with its contact class (good, poor or off, computed once a second from the
signal; see [Analysis](../analysis.md)) and where the contact sits on the headset. Below are
the last ten seconds of the four filtered signals. The head can be turned by dragging, or
with the arrow keys when it has the focus; "Reset the view" puts it back.

The app does not know which sensor sits on which side of the head: that has not been
confirmed for this headset, and the screens say so.

## A session

![A Focus session a little over two minutes in: the clock, the label Focused, the task Email, a brain with five areas coloured and two links drawn inside it, the areas' shares, the six links, and the focus index over time.](screens/session.png)

The desk on the left holds the clock, the label of the current second (Focused, Calm,
Neither, or "No reading"), and how long the session has been under the label of its kind.
During the baseline (the first 60 seconds with a reading, unless Settings says otherwise) the
screen says how far the baseline is; afterwards it says when the baseline closed.

- **Tasks.** A task is a label on a stretch of the session. Pressing a label, or typing a
  new one and pressing "Switch", starts a stretch under it from that second; "No task" ends
  it. The strip under the trace shows the stretches.
- **Markers.** "Add a marker" saves a marker with the typed text at that moment of the
  session.
- **Sound.** Volume and mute are on the desk; "Sound settings" opens the whole panel
  (see [Sound](sound.md)).
- **Contacts.** One line says whether all four contacts are good; "Check the fit" opens the
  fit view over the session.
- **The trace** at the bottom is the index of the session's kind, one value a second, with
  the baseline's level as a dashed line. A second without a value leaves a gap.

When a second has no usable signal, the label reads "No reading" and the areas are empty:

![A session at a second with no reading: the label reads No reading, the areas have no values, and no link is shown.](screens/session-no-reading.png)

If the link to the source is lost, the screen says so and that the app is trying again; the
clock stops and the sound fades. When the link is back within 262 seconds the session goes
on and the gap counts as no reading. After a longer gap the session goes on in a new part
with a new baseline ([Saved sessions](sessions.md)). This has been tested with recordings
that have a gap in them, not with a headset.

"End session" ends it and opens the Summary. Quitting the app or closing the window also
ends the session and writes its files; a session cut short without that (a crash, a power
loss) is shown later as "Unfinished" with what was written up to then.

## The Summary

![The Summary: Focus score 69 and Calm score 60, the time under each label as a bar and four numbers, the same by the other measure, and the index over the whole session.](screens/summary.png)

The app computes two measures for every session and saves both; Settings chooses which one
the screens show first.

- **The app-style measure.** The Focus score is the share, in per cent, of the seconds with
  a value in which the beta-to-theta ratio was at or above 0.4. The Calm score is the same
  for the alpha-to-beta ratio and 1.3. "what is this?" next to a score shows this sentence
  with the session's own numbers:

  ![The Summary with the explanation of the Focus score opened under it.](screens/summary-what-is-this.png)

  The line under the scores says how many of the counted seconds came from a window in which
  a contact was off or the signal was not usable.
- **The baseline-relative measure.** A second is Focused when the focus index stayed well
  above this session's baseline, and Calm when the share of alpha did
  ([Analysis](../analysis.md) has the rule). Seconds of the baseline itself are counted as
  "Baseline".

"Time under each label" adds up to the session's length. The Summary also shows the longest
stretch under the label of the session's kind, when the baseline closed (or how many seconds
it still needed), the index over the whole session with the tasks under it, a table by task,
and what the recording holds (its folder's name, samples, lost samples, markers and parts).
"Show in Finder" shows the session's folder.

## The brain view and the Network screen

![The Network screen: a position slider at minute 2, second 10, the brain with areas and links at that second, and a strip of each link over the session.](screens/network.png)

The brain view is on the Session screen while a session runs, and on the Network screen
afterwards, where a slider moves through the saved session. It shows two things:

- **Areas.** Five areas of a standard head, each estimated from the four sensors with fixed
  weights. An area's colour and its bar show the share of the chosen band (theta, alpha or
  beta) in that area's estimate. The colour scale is fixed: it ends at a share of 0.6, so the
  same colour means the same share in every session.
- **Links.** A link is the value computed between two sensors over a window; there are six
  pairs. The table shows each pair's value and whether it is shown. A link is measured
  between two sensors; it is drawn as curves inside the brain between the two areas of those
  sensors. Values are
  computed every five seconds; a pair stays shown for 10 seconds after the last window that
  drew it, so that it does not flicker.

The caption under the view is always there: areas are estimated from four sensors through a
standard head, links are measured between sensors, and "Middle" is the least reliable area.
The notice that the sides of the head have not been confirmed is under it.

On the Network screen, "Play the session" moves through the session (with reduced motion on, it steps
one second a press), "Compare with the session average" shows the average over the session
next to the current second, and "Links over the session" shows every window as it was
computed, without the 10-second hold. Below are the strongest links and the mean of each
link by task.

## The work log and the CSV

![The work log: one bar for each day of a week, a table by day, and a table of time by task.](screens/log.png)

The Log is built from the session folders each time it opens. It shows one week: the time
under each label by day, the time by task, and the sessions of the week. "Earlier" and
"Later" change the week; choosing a task shows only its stretches. "Edit labels" changes the
labels offered on the Session screen (up to 12). A session folder that cannot be read is
named with the reason.

"Export as CSV" asks where to save a file with one row for each task stretch of every
session. Its columns:

|Column|Contents|
|-|-|
|`session_id`|the session folder's name|
|`kind`|`focus`, `meditation` or `record_only`|
|`finished`|`true` or `false`|
|`session_start_utc`|when the session began|
|`task`|the stretch's label; empty when there is none|
|`stretch_start_utc`|when the stretch began|
|`start_s`, `end_s`, `duration_s`|seconds on the session timeline|
|`focused_s`, `calm_s`, `neither_s`, `no_reading_s`, `unassigned_s`|seconds under each label of the app-style measure|
|`own_baseline_s`, `own_focused_s`, `own_calm_s`, `own_neither_s`, `own_no_reading_s`, `own_unassigned_s`, `own_no_index_s`|the same for the baseline-relative measure|
|`start_part`, `start_sample`, `end_part`, `end_sample`|where the stretch begins and ends in the recording|

How text is written so that a spreadsheet does not run it as a formula is in
[Saved sessions](sessions.md).

## Sound

![The sound settings: a preset, volume and mute, and groups for tone, melody, pulse, the beat between the ears, the background, and how strongly the sound follows the signal.](screens/sound-settings.png)

The sound is generated in the app; nothing is recorded or loaded. What each control does,
what was measured, and what the sound's following of the index does and does not say are in
[Sound](sound.md).

## Settings and About

![Settings: the measure shown first, the mains frequency, the baseline length, whether sessions are saved, and the sessions folder.](screens/settings.png)

Settings holds the measure the screens show first, the mains frequency (50 or 60 Hz, for
the filter), the baseline's length (10 to 600 seconds), whether sessions are saved, and the
sessions folder. The screen shows the folder's name only.

![About: the version and the credits.](screens/about.png)

## Where sessions are saved

Each session is a folder in the sessions folder (by default `open-eno` in Documents). What
the folder holds, what is on the disk after a crash, and the limits a session is kept within
are in [Saved sessions](sessions.md). Recordings stay on the computer; the app makes no
network connection.
