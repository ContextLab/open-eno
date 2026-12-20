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

## Finding your way

Every screen has the same buttons at the top right, in the same order: "Back" where there is
a screen to go back to, "New session", "Work log", "Settings" and "About". While a session
runs only "Settings" and "About" are there; the session's own screen is left with "End
session". A message from the app (a lost link, something that could not be saved) appears
beside the screen's title. One too long for that place is not cut: the place then says that
there is a message, and the button "Read it" shows it whole.

No screen and no dialog scrolls. Where there is more than fits, the screen has tabs (the
arrow keys move between them), and a list that can grow is shown a page at a time with
"Previous" and "Next" and a count such as "1–7 of 23". Only a name you typed or chose (a task
label, a preset, a folder, a recording) may be cut with an ellipsis where it is too long, and
it shows whole when the pointer rests on it; the app's own sentences are always shown whole. The smallest window is 1024
by 700 points.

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
sensor has a card with its contact class (Good, Weak or Off, computed once a second from the
signal; see [Analysis](../analysis.md)) and where the contact sits on the headset. Under the
cards are the last ten seconds of the four filtered signals. The head turns the way it is
dragged: dragging to the right brings its near side to the right, and dragging up moves its near side up, so its top tips away from you. Only the main mouse button (or one finger) turns it.
The arrow keys do the same when the head has the focus, and "Reset the view" puts it back.

The app does not know which sensor sits on which side of the head: that has not been
confirmed for this headset. The fit check and the brain view both say so under the head.

## A session

![A Focus session a little over two minutes in: the clock, the label Focused, the task Email, and, on the tab "Brain view", a brain with five areas coloured and two links drawn inside it, the areas' shares and the six links. A second tab holds the focus index over time.](screens/session.png)

The desk on the left holds the clock, the label of the current second (Focused, Calm,
Neither, or "No reading"), and how long the session has been under the label of its kind.
The baseline runs from the start of the session to the second set in Settings (60 unless it
was changed) and closes then if it has 45 seconds with a usable value; if not, it stays open
until it has them. While it is open the desk says how far it is; afterwards it says when it
closed.

Beside the desk are two tabs: "Brain view", and the index of the session's kind over time.

- **Tasks.** A task is a label on a stretch of the session. Pressing a label, or typing a
  new one and pressing "Switch", starts a stretch under it from that second; "No task" ends
  it. The current task is on a line of its own. Two labels are offered at a time; "Previous"
  and "Next" show the others, and a label just typed is shown at once. The strip
  under the trace shows the stretches.
- **Markers.** "Add a marker" saves a marker with the typed text at that moment of the
  session.
- **Sound.** Volume and mute are on the desk; "Sound settings" opens the whole panel
  (see [Sound](sound.md)).
- **Contacts.** One line says whether all four contacts are good; "Check the fit" opens the
  fit view over the session.
- **The trace**, on the second tab, is the index of the session's kind, one value a second.
  The dashed line is the level a second is counted against: under the app-style measure the
  fixed level (0.4 for the focus ratio, 1.3 for the calm ratio), under the baseline-relative
  measure the distance above this session's baseline at which a second begins to count. A
  second without a value leaves a gap.

When a second has no usable signal, the label reads "No reading" and the areas are empty:

![A session at a second with no reading: the label reads No reading, the areas have no values, and no link is shown.](screens/session-no-reading.png)

If the link to the source is lost, the screen says so and that the app is trying again; the
clock stops and the sound fades. When the link is back within 262 seconds the session goes
on and the gap counts as no reading. After a longer gap the session goes on in a new part
with a new baseline ([Saved sessions](sessions.md)); the desk then reads "New baseline after
the gap" with how far that baseline is, and the clock includes the gap. This has been tested
with recordings that have a gap in them, not with a headset.

The clock and the time under the label are the app's own count of the session, not a count
of what the window happened to receive. If the window was covered or hidden for a while and
missed some seconds of an unsaved session, the trace says which seconds it does not show.
If the window's page is loaded anew while a session runs, it shows that session again: the
clock, the task and the lines read back from a saved session. Where the sound does not go on
by itself, the Sound row says "The sound is not playing." and offers "Bring the sound back".
(In this app's window audio needs no press, because the library that makes the window sets
it up so; in the test that reloads the page, on macOS 27.2, the sound played again by
itself.)

"End session" ends it and opens the Summary. Quitting the app or closing the window also
ends the session and writes its files; a session cut short without that (a crash, a power
loss) is shown later as "Unfinished" with what was written up to then.

## The Summary

![The Summary: Focus score 69 and Calm score 60, and, on the tab "Overview", the time under each label as a bar and four numbers and the same by the other measure. Four more tabs: Over time, Tasks, Brain view, Recording.](screens/summary.png)

The app computes two measures for every session and saves both; Settings chooses which one
the screens show first.

- **The app-style measure.** The Focus score is the share, in per cent, of the seconds with
  a value in which the beta-to-theta ratio was at or above 0.4. The Calm score is the same
  for the alpha-to-beta ratio and 1.3. "what is this?" next to a score opens this sentence
  with the session's own numbers, in a dialog like the app's others (the two explanations in
  Settings open the same way). The score counts every second that has a value. A second in
  which a contact was off or the signal was not usable has a value too, but its label is "No
  reading". So a recording made with the headset on a desk can show "Calm score 99" beside
  "No reading 100 %": both are as defined, the line under the scores says how many of the
  counted seconds were not usable, and the explanation says it again.

  ![The Summary with the explanation of the Focus score opened over it.](screens/summary-what-is-this.png)

  The line under the scores says how many of the counted seconds came from a window in which
  a contact was off or the signal was not usable.
- **The baseline-relative measure.** A second is Focused when the focus index stayed well
  above this session's baseline, and Calm when the share of alpha did
  ([Analysis](../analysis.md) has the rule). Seconds of the baseline itself are counted as
  "Baseline".

The Summary has five tabs.

- **Overview**: the two scores, when the session was and how it ended, the time under each
  label (it adds up to the session's length), the longest stretch under the label of the
  session's kind, when the baseline closed (or how many seconds it still needed), and the
  same times by the other measure.
- **Over time**: the index over the whole session with the tasks under it.
- **Tasks**: a table by task, nine tasks at a time.
- **Brain view**: the areas and links averaged over the session, and "Explore the network".
- **Recording** (saved sessions only): the folder's name, samples, lost samples, markers and
  parts; a part that has no recording is named. "Show in Finder" shows the session's folder.

## The brain view and the Network screen

![The Network screen: a position slider at minute 2, second 10, and, on the tab "Brain view", the brain with areas and links at that second. Three more tabs: Links over the session, Mean by task, Session average.](screens/network.png)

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

On the Network screen the slider and "Play the session" stay at the top ("Play the session"
moves through the session; with reduced motion on, it steps one second a press). Under them
are four tabs: "Brain view" at the chosen second; "Links over the session", every window as
it was computed, without the 10-second hold, with the strongest links at the chosen second;
"Mean by task", the mean of a chosen link under each task; and "Session average", the
average over the whole session.

## The work log and the CSV

![The work log: the week with "Earlier" and "Later", and, on the tab "By day", one bar for each day and a table by day. Three more tabs: By task, Sessions, Labels.](screens/log.png)

The Log is built from the session folders each time it opens. It shows one week; "Earlier"
and "Later" change the week. Its tabs:

- **By day**: the time under each label for each day, as bars and as a table.
- **By task**: the time by task.
- **Sessions**: the stretches of the week's sessions, newest first, seven at a time; choosing
  a task shows only its stretches, and pressing a row's date opens that session's Summary. A
  session that did not end properly is marked "Unfinished". One with a part that has no
  recording is marked "Part not recorded". "Note" opens, in full, what the session's
  file says about it (that it ended at a limit, or what could not be saved).
- **Labels**: the labels offered on the Session screen (up to 12).
- **Folders left out** (only when there are any): a table of each folder in the sessions
  folder that could not be read as a session, with the reason beside it, five to a page.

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

![The sound settings: a preset, volume and mute, and six tabs: Tone (shown, with palette, tone and reverb), Melody, Pulse, Beat between the ears, Background, Following the signal.](screens/sound-settings.png)

The sound is generated in the app; nothing is recorded or loaded. What each control does,
what was measured, and what the sound's following of the index does and does not say are in
[Sound](sound.md).

## Settings and About

![Settings: three tabs, Measure (shown), Signal and Saving.](screens/settings.png)

Settings has three tabs: "Measure" (the measure the screens show first), "Signal" (the mains
frequency, 50 or 60 Hz, for the filter, and the baseline's length, 10 to 600 seconds) and
"Saving" (whether sessions are saved, and the sessions folder). The screen shows the folder's
name only.

![About: the version and the credits.](screens/about.png)

## Where sessions are saved

Each session is a folder in the sessions folder (by default `open-eno` in Documents). What
the folder holds, what is on the disk after a crash, and the limits a session is kept within
are in [Saved sessions](sessions.md). Recordings stay on the computer; the app makes no
network connection.
