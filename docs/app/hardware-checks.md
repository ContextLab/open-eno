# Checks that need a person or a headset

The app's tests run it on saved recordings and read what the screens show. Some things
they cannot do: answer a panel of the system, look at the Finder, or wear a headset. This
page lists those checks, each with what to do and what the screen must show.

Nothing on this page has been run with a headset: this build of the app does not connect
to one. The second list is for the build that does.

## Without a headset

Build and start the app as `app/README.md` says, then:

|What to do|What must be seen|
|-|-|
|On Start, press "Open a recording"|The system's folder chooser opens|
|Choose a recording folder (one that holds `raw.bin` and `meta.json`)|Start names the recording with its length and the samples lost, and "Start the session" can be pressed|
|Press "Open a recording" and choose a folder that is not a recording, or a raw capture file's folder without `meta.json`|One sentence in the head of the screen, beside its title, says why it was not opened (one too long for that place is behind the button "Read it" there); Start is as it was before|
|Press "Open a recording" and press Cancel in the chooser|Start is as it was before, with no sentence|
|Start a Focus session on a recording, let it run to its end|The Summary opens by itself with the scores and the time under each label; the whole session's trace is on its tab "Over time"|
|On the Summary of a saved session, press "Show in Finder"|The Finder shows the session's folder inside the sessions folder|
|In Settings, press "Choose another folder", pick one, then save a session|The session's folder is inside the chosen folder; Settings shows the folder's name only|
|In the Log, press "Export as CSV" and choose a place|The Log names the file and its number of rows; the file opens in a spreadsheet with one row for each task stretch|
|Open About|The credits are shown, with the head scan's line: "Infinite, 3D Head Scan" by Lee Perry-Smith, licensed under CC BY 3.0|
|Cover the app's window with another window during a session for a minute, then bring it back|Within a second the clock, the label and the task timer are right again; if seconds were missed the screen says which|
|Turn on "Reduce motion" in the system's Accessibility settings, start the app|The head does not turn by itself, nothing fades, and on the Network screen the play button reads "Step one second"|
|Start a session with music, hide the app (Command-H), and run a program that keeps every processor core busy for five minutes|The music goes on without gaps. Not yet known: the automated check of sound with the window hidden recorded nothing once, on a Mac whose load average was above 20, and it cannot tell a starved check from a real drop-out|

## With a headset

These are for the build that connects to a headset. They are written down now so that the
screens are checked against them when that build exists.

|What to do|What must be seen|
|-|-|
|Start the app with no headset paired|Start says that no headset is paired and what to do|
|Start the app with several headsets paired|Start asks which one|
|Turn Bluetooth off, then start a session|A sentence says Bluetooth is off; no session starts|
|Refuse the Bluetooth permission when the system asks|A sentence says the permission is needed and where it is granted|
|Connect|Start names the headset; the Fit screen can be opened|
|On the Fit screen, lift each contact off the skin in turn|The card of that sensor, and only that one, changes to "Off", and the mark on the head changes with it|
|Run a ten-minute session|The clock reaches 10:00; the Summary's time under each label adds up to the session's length|
|Switch the headset off during a session, and on again within four minutes|The session pauses and says the link was lost and that the app is trying again; the music fades; when the link is back the session goes on and the gap is shown as no reading|
|Switch the headset off for more than 262 seconds, then on again|The session goes on in a new part with a new baseline; the screen says the baseline is collecting again; the Summary says the session was recorded in two parts|
|Quit the app during a session|On the next start the session is on Start and in the Log, marked "Unfinished", and its Summary opens|

Lifting each contact in turn is also the check that settles which sensor sits on which side
of the head. The screens say that this has not been confirmed (`SIDES_CONFIRMED` in
`app/ui/js/wording.js` is `false`) until that check has been made with a headset.
