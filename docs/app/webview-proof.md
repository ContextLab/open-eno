# Web-view proof

The Mac app (`app/`) draws its screens and makes its sound in the system web view. Before
anything was built on that, a self-test checked inside the app (the debug build that `cargo
test` makes, not a packaged bundle) that the pieces the later stages rely on work there. This page records what was tested and what was measured.

## How to run it

From `app/src-tauri/`:

```bash
cargo test --test webview -- --test-threads=1
```

Each test starts the app with `OPEN_ENO_APP_SELFTEST` set to a folder. The app then loads
`app/ui/selftest.html` in place of its normal page; the page runs its checks and hands the
results to the backend, which writes `results.json` (and `scene.png`) to the folder and exits
with 0 when every check passed, 1 when one failed and 2 when no report arrived in time. After
every check the page also writes `progress.json`, so a run that never reports still shows which
check was running. The app opens a window, so the tests need a desktop session. In a normal run
the window is kept above other windows, because a covered window is given no animation frames.

## Where it was run

One Mac with an Apple silicon chip, macOS 27.2.1, on 2026-12-17, three runs. The web view
reported the user agent `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15
(KHTML, like Gecko)`. All three runs passed and gave the same values except where a range is
shown.

## What was measured

**Commands and events between page and backend**

- A picture drawn by the page was saved by the backend (169 bytes); a file name with a path in
  it was refused.
- 100 events of 52 numbers each, sent by a backend thread at a nominal 20 a second: 100
  received, in order. Median gap between arrivals 53 ms; largest gap 56 to 63 ms.

**No-network policy**

- A request from the page to `https://example.invalid/` was rejected, and the page received a
  `securitypolicyviolation` event naming `connect-src`. The block was observed, not assumed.
- Both fonts (Inter, Bricolage Grotesque) loaded from the app's own files.

**Generated audio**

- An AudioWorklet rendered offline for 4 s at 48000 Hz, asked for 220 Hz in the left channel and
  230 Hz in the right at amplitude 0.25: measured 220 Hz and 230 Hz, peak 0.25, RMS 0.17678 in
  each channel (a sine of that amplitude has RMS 0.17678).
- The same worklet loaded from a Blob URL rendered the same left channel.
- A live audio context created with no click: state `suspended` before `resume()`, `running`
  after it, sample rate 48000 Hz, base latency 2.7 ms. So on this Mac sound could start without
  a click; the app still starts it from the user's click on Start.

**3D**

- three.js r128 drew a lit sphere inside a see-through one at 640 by 480: WebGL 2.0, renderer
  reported as `Apple GPU`, largest texture size 16384.
- 121 to 123 frames in 2 s.
- 16.5 % of the pixels lit, 52.9 % background, 2625 distinct colours. The saved picture was
  looked at: a shaded sphere inside a fainter one on a navy ground.

## With the window hidden

One test hides the window a second after the start (`OPEN_ENO_APP_SELFTEST_WINDOW=hidden`), as
when the user works in another app. On the same Mac:

- The page reported `visibilityState` `hidden`.
- Events still arrived: 100 of 100, in order, median gap 54 ms.
- A 7 s timer in the page took 7.1 s.
- The offline audio render gave the same values, and a live audio context still reached
  `running`.
- No animation frames were delivered. A picture asked for directly, outside an animation frame,
  was still drawn and passed the pixel checks.

An earlier version of the 3D check waited for animation frames with no time limit and so never
ended when the window was covered by another app's window. It now stops waiting after 2.5 s.

## On the CI runners

The same tests run on GitHub's `macos-15` (Apple silicon) and `macos-15-intel` runners, which
are virtual machines.

- With a fixed 7 s wait, only 53 to 70 of the 100 events had arrived there: the sender sleeps
  between events and the burst takes longer than its nominal 5 s on those machines. The check
  now waits until all 100 are in (15 s at most) and reports how long the burst took; it still
  requires at least 99, in order.
- The Intel runner hands the web view a WebGL context that is already lost (its calls return
  null), so three.js cannot start there. On that
  runner only (`OPEN_ENO_TEST_EXPECT_NO_WEBGL=1`) the 3D tests require the self-test to report
  exactly that.

## As an Intel build under Rosetta

The app was also built for Intel (`cargo test --target x86_64-apple-darwin -- --test-threads=1`)
and run on the Apple silicon Mac through Rosetta. All eight tests passed, with a real 3D picture
required. On 2026-12-19, from an empty build folder and with the fix described below, it was run
again with the sound tests: 2, 25 and 9 tests passed (build, sound, web view), the real key
presses, the web view's pictures and the 3D picture among them. This shows the Intel build of the app works. It does not show an Intel Mac's graphics
or web view: the drawing is still done by this Mac's GPU, and whether the web view's own
processes ran as Intel code was not checked.

## A file embedded half-written

On 2026-12-19 an Intel build failed three of the web-view tests: the 3D check's module did not
load (`Unexpected token '<'`), every time, in that build only. The cause was in how the build
was made, not in the Intel code.

- Tauri's `generate_context!` compresses each file under `ui/` into the build's output folder
  and embeds it. It skips a file whose compressed copy is already there.
- `cargo test` compiled `src/main.rs` twice at the same time: once as the program and once as
  its (empty) unit-test build. Both ran `generate_context!` into the same folder. One created
  the compressed copy of `vendor/three/build/three.module.js` (1.1 MB, the slowest to compress)
  and was still writing it when the other saw that it existed, skipped it, and embedded what
  was there.
- At run time the program cannot decompress the cut-off copy, treats the file as missing, and
  answers with the start page. The web view asked for a script and was given HTML.

It was reproduced in Intel builds of two commits, the one the sound work started from
(`ce09ac6`) and a later one: with the compressed copy removed and `main.rs` touched, every
rebuild (six of six, and eight of eight) gave a program holding 106 496 or 126 976 of the
module's 248 040 compressed bytes, and such a program failed the 3D check in the same way. Which compile loses depends on timing, so a build from nothing can pass (two did) and the
next one fail. Any large file can be the one.

The fix is in `Cargo.toml`: the program has no unit-test build (`test = false`), so `main.rs` is
compiled once in a `cargo test` and nothing reads a file while another compile writes it. With
it, six forced rebuilds of six held the whole module. A test now guards it
(`the_program_holds_every_ui_file_whole`): the backend reads every embedded file back the way
the web view is given it, and the test requires none damaged, the same names as on disk, and
for every file that is not a page the same length as on disk. On a program with the cut-off
module that test fails and names the file.

A change to a file under `ui/` does make Cargo rebuild the program (seen on both targets), so a
stale copy was not the cause.

An earlier failure on GitHub's Intel runner, where the page sent no report and no progress and
which went away when the checks were loaded one by one, fits this fault: with the 3D library
imported by the page's first script, a cut-off copy of it stops every script of the page. That
run's program was not kept, so this is a fit and not a finding.

## What this does not show

- Nobody has listened to sound from the app; the audio was measured from rendered samples.
- The real scenes (head, brain, headset) and the real sound engine were not run; the probes are
  much lighter.
- Long sessions (a hidden window was tested for about ten seconds, not for an hour).
- A real Mac with an Intel chip, and older macOS versions.
