# Analysis

The Rust crate has a module, `open_eno::analysis`, that turns the four channels of the headset into one line of numbers for each second of a stream. It is compiled only with the cargo feature `analysis`. It is Rust only: the Python package has no analysis functions.

This page says what is computed, step by step, with every number. Everything here is arithmetic on four signals. No number on this page is a measurement of a mental state, and the names "focus" and "calm" are the names of two formulas.

Several numbers are provisional: they are conventions or were chosen on simulated noise, and none has been set from a worn headset. Each is marked "provisional" where it is introduced. The section [Not verified on a headset](#not-verified-on-a-headset) lists what is unknown.

```bash
cargo test --features analysis
```

## Input and timeline

The input is rows of four values in microvolts, in the order A2, A1, C4, C3, at 250 samples a second, together with the places where samples were lost.

Everything is placed on the timeline of sample indices, which counts lost samples too. Second `n` (from 1) is indices `250(n − 1)` up to, not including, `250n`. It is complete once every index below `250n` has been given or skipped as lost. `Analyzer` gives exactly one line (`Metrics`) for each complete second, in order. A part of a second at the end of a stream gives none.

Two sets of values are computed side by side and both are in every line:

- the [app-style values](#the-app-style-values), from the last 10 seconds of the samples as they came;
- the [baseline-relative measure](#the-baseline-relative-measure), from filtered 2 second segments, with contact classes, a baseline and a state rule. The [sensor links](#sensor-links) and the [area values](#area-values) use the same segments.

## The app-style values

These follow the method read from the vendor's Android app, so that sessions analysed here can be set beside that app's scores. The implementation was written from a description of that method and from the standard Butterworth design. No code, coefficient or text of that app is in this repository. No output of this code has been compared with a score that the vendor's app showed for the same session.

The method has no baseline, smooths nothing beyond its 10 second window, and rejects nothing for what the signal holds.

### One window

At second `n`, from second 10 on, the window is the 2500 rows with indices `250(n − 10)` up to `250n`, as they came from the headset (not filtered by the chain described further down). If any of those indices was lost, or any value is not finite, the second has no app-style values.

Three derivations are formed: A1 − A2, C4 − A2 and C3 − A2. Each goes through the same steps:

```text
filter      Butterworth band-pass of order 12 (24 poles, 12 second-order sections),
            edges 0.5 Hz and 45 Hz at 250 Hz, bilinear transform with pre-warped edges.
            Applied forwards from zero state, the result reversed, applied again from
            zero state, and reversed again. Nothing is added at the ends.
trim        the first 125 and the last 125 samples are dropped (2250 remain)
scale       y = (y − mean(y)) / sd(y), sd dividing by n − 1
spectrum    seven segments of 750 samples, starting at 0, 250, ..., 1500:
                s = segment − its own mean
                s[i] = s[i] × (0.54 − 0.46 cos(2π i / 749))        (Hamming window)
                P[k] = P[k] + (2 |FFT(s)[k]| / 750)²               for k = 0 ... 375
            P = P / 7
bands       theta = sum of P over bins 12 to 24      (4 to 8 Hz)
            alpha = sum of P over bins 25 to 38      (8 to 13 Hz)
            beta  = sum of P over bins 39 to 90      (13 to 30 Hz)
            gamma = sum of P over bins 91 to 134     (30 to 45 Hz)
shares      each band divided by the sum of the four
```

The four shares of the three derivations are averaged, each share over the three. Then:

```text
calm ratio  = alpha share / beta share
focus ratio = beta share / theta share
```

A second has no values if a derivation is constant after the filter or the four bands hold no power. A ratio that is not finite is left out.

### Scores

The score of a session is the percentage of its seconds whose ratio is at or above a level, rounded to a whole number with halves going up:

|Ratio|Level|
|-|-|
|calm|1.3|
|focus|0.4|

Seconds without a value are not counted. A score of 70 or more is in the upper zone, 40 to 69 in the middle zone, below 40 in the lower zone (`zone`). The levels 1.3 and 0.4 and the cut points 70 and 40 are part of the method that is followed. This project knows of no derivation for the two levels.

### `app_clean` and `app_state`

The app-style values are computed whatever the contact classes say, because the method that is followed has no rejection. Each line also carries `app_clean`: whether the values are there and all nine 2 second segments of the same 10 seconds were usable under the rule in [Contact and usable signal](#contact-and-usable-signal). The values of a second that is not clean are still in the line, so that a score over every second can be formed as the method forms it.

`app_state` is a per-second label from the two levels. It is absent in a record-only session, "no reading" unless `app_clean`, and otherwise "focused" if the focus ratio is at or above 0.4, "calm" if the calm ratio is at or above 1.3, "neither" if neither is; when both hold, a focus session gives "focused" and a meditation session "calm". The method that is followed has no per-second label; this one is this project's addition.

### Details that are this project's choices

The description of the method left these open:

- **Edge bins.** The frequency of bin `k` is taken as the result of adding `250 / 750` to zero `k` times in double precision. The sum for bin 24 comes out just below 8 and the sum for bin 90 just below 30, so the 8 Hz bin counts as theta and the 30 Hz bin as beta. With exact arithmetic they would count as alpha and gamma. On the two committed recordings the other choice changes single ratios by up to 44 % and the four scores by 0 to 6 points.
- **The upper edge of gamma**, 45 Hz. The other candidate was 55 Hz. After the 45 Hz band-pass the choice changes no ratio of the two committed recordings by more than 0.02 % and no score.
- **The standard deviation** divides by `n − 1`. This cannot change a share.
- **All seven segments** of a window are used.
- **Lost samples.** A window that holds a lost or non-finite sample gives no value.

The transform here is in double precision.

### What the method gives for signals that are not from a head

- White noise: the power in each band is in proportion to its width, so the focus ratio sits near 4 and the calm ratio near 0.3 at any amplitude. An hour of generated white noise scores focus 100 and calm 0 (`tests/analysis_noise.rs`).
- The committed recording of the headset lying on a desk, not worn (`tests/fixtures/desk_6min.bin`): calm 99, focus 43.
- The committed 40 second worn recording, in which sensor A2 is classed off throughout: calm 73, focus 57.

In both recordings `app_clean` is false in every second.

## The causal chain

The rest of the page is about values computed from filtered 2 second segments.

### Filters

Each channel goes through its own chain of four second-order sections:

|Section|Design|
|-|-|
|high-pass|Butterworth, order 2, 1 Hz|
|low-pass|Butterworth, order 4, 45 Hz (two sections)|
|notch|Q of 30 at the mains frequency: 60 Hz by default, 50 Hz as a setting|

All are designed by the bilinear transform with pre-warped corners. The chain is causal: each output depends only on samples up to that point, so the numbers of a live session are the numbers of a replay.

At the first sample of a stream and at the first sample after a gap, each chain is set to the state it would settle to if every earlier input had been that sample. The electrode offset, which can be thousands of microvolts, then does not ring through the filters. A sample that is not finite is not given to the filter; the chain starts again from the next sample.

### Derivations

Two sets of signals are formed from the filtered channels. Anything added equally to all four channels cancels in both.

```text
central             C4 − (A1 + A2) / 2,   C3 − (A1 + A2) / 2
average reference   each channel − (A2 + A1 + C4 + C3) / 4
```

### Segments, spectra and bands

Segment `k` (from 0) is indices `250k` up to `250k + 500`: 2 seconds, each starting 1 second after the one before. It is complete at second `k + 2`.

A segment is multiplied by the periodic Hann window, `0.5 − 0.5 cos(2π i / 500)`, and transformed. Bin `k` is centred on `k / 2` Hz. The power of a bin is `2 |c|² / (500 × 187.5)` µV², where 187.5 is the sum of the squared window; a sine wave of amplitude `a` µV then has a total power of `a² / 2`. The power in a band is the sum over its bins. The bin at the lower edge belongs to the band and the bin at the upper edge does not. Powers are not divided by the width of the band.

|Band|Hz|Bins|
|-|-|-|
|theta|4 to 8|8 to 15|
|alpha|8 to 13|16 to 25|
|beta|13 to 30|26 to 59|
|lower beta (for the indices)|13 to 20|26 to 39|
|muscle level|30 to 45|60 to 89|

## Contact and usable signal

For each sensor and each segment without a lost sample, three numbers are computed from that sensor's own channel:

|Feature|How|
|-|-|
|level|root mean square of the filtered segment|
|mains|square root of the power of the raw segment, minus its mean, in the five bins from 1 Hz below the mains frequency to 1 Hz above it|
|drift|absolute difference between the mean of the last 125 raw samples of the segment and the mean of the first 125|

They are compared with fixed limits, in µV. A sensor is **off** if any feature is not finite, if the level is below the flat limit, or if any feature is above its "off" limit; otherwise **weak** if any feature is above its "weak" limit; otherwise **good**. A feature equal to a limit is neither above nor below it.

|Limit|Value (µV)|
|-|-|
|flat: a level below this is off|0.05|
|level above this is weak|60|
|level above this is off|150|
|mains above this is weak|20|
|mains above this is off|100|
|drift above this is weak|150|
|drift above this is off|600|
|amplitude limit (below)|100|

A segment is **usable** if it holds no lost sample, every raw and filtered sample is finite, no sensor is off, and the largest absolute value of the six derived signals (two central, four average-reference) is not above the amplitude limit.

All eight limits are provisional. They are conventions, not measurements: the only worn recording in this repository is 40 seconds long, and under these limits it has no usable segment (see [What has and has not been checked](#what-has-and-has-not-been-checked)). The class is the outcome of comparing three numbers with limits. It is not a measurement of the electrical contact between a sensor and the skin.

## The line of each second

At second `n` the window is the nine segments `n − 10` to `n − 2`, as many as exist: the last 10 seconds.

|Field|Contents|
|-|-|
|`second`|the number of the second, from 1|
|`usable_fraction`|usable segments in the window, divided by 9|
|`contact`|the four classes of segment `n − 2`, in channel order; absent if that segment does not exist or holds a lost sample|
|`band_power`|with at least 5 usable segments, and only if the indices have values: the mean over them of the theta, alpha and beta (13 to 30 Hz) power of the two central and the four average-reference signals, in µV²|
|`areas`|present exactly when `band_power` is: five rows `[theta, alpha, beta, total]`, one for each area in the order of the weights file (`left_upper`, `right_upper`, `left_lower`, `right_lower`, `middle`), rounded to 4 significant figures when the line is made, so that the line holds what is written. They are estimates from four sensors through a standard head; see [Area values](#area-values).|
|`app`, `app_clean`, `app_state`|the [app-style values](#the-app-style-values)|
|`focus`, `calm`, `muscle`|the two indices and the muscle level (below), when there are at least 5 usable segments|
|`in_baseline`|whether the second is part of the baseline|
|`baseline`|the baseline's statistics, in the line of the second it closed and in no other|
|`focus_z`, `calm_z`|after the baseline: each index as a distance from the baseline (below)|
|`state`|the label of the state rule (below)|
|`links`|the [sensor links](#sensor-links), in the lines of the seconds they are computed at and in no other|

A second with fewer than 5 usable segments has no band power, no indices and no z. Nothing is filled in.

## The baseline-relative measure

### Two indices and a muscle level

For each of the two central signals, the power in theta, alpha, lower beta (13 to 20 Hz) and 30 to 45 Hz is averaged over the usable segments of the window. From the mean powers of one signal:

```text
focus index  = ln( lower beta / (alpha + theta) )
calm index   = ln( alpha / (theta + lower beta) )
muscle level = ln( max(power from 30 to 45 Hz, 0.1 µV²) )
```

Each of the three is computed for C4 and for C3 and the two values are averaged, so the logarithm is taken before the mean. If any of the six is not finite, the second has no indices.

The focus index is the logarithm of the ratio beta / (alpha + theta), the formula that Pope, Bogart and Bartolome (1995) found to reflect task engagement best among the indices they tried. Stopping beta at 20 Hz and taking the logarithm are this project's changes to it. The calm index is the logit of alpha's share of the power from 4 to 20 Hz: with `x = alpha / (theta + alpha + lower beta)` it is `ln(x / (1 − x))`. It is relative alpha. Gasser, Bächer and Möcks (1982) report that this transformation brought relative band power close to a normal distribution in a sample of healthy people; taking the logarithm of the focus ratio as well is this project's extension.

What two of the sources report about the bands, and what they do not show about this index:

- Barry and others (2007) report that mean absolute power across the scalp in the delta, theta, alpha and beta bands was all lower with the eyes open than with the eyes closed.
- Enriquez-Geppert, Huster and Herrmann (2017), a review, state that movement, made or imagined, lowers power from 8 to 13 Hz and in the beta range over the sensorimotor areas.

The calm index is a ratio of alpha to theta plus lower beta. Since those reports have the other bands moving the same way as alpha, they do not fix which way the index moves. That it would be higher with the eyes closed or while keeping still is this project's expectation only. Neither paper shows it, and it has not been tried on this headset.

Beta stops at 20 Hz for the indices because of two reports. Whitham and others (2007), from two subjects recorded with and without paralysis, concluded that most of the scalp recording above 20 Hz is of muscle origin. Goncharova and others (2003) found that with a weak contraction of forehead or jaw muscles, muscle activity was detectable near the vertex above 12 Hz, and that its spectra often have peaks in the beta range. Neither paper proposes a 20 Hz edge for an index; that choice is this project's. The power from 30 to 45 Hz is kept apart as a muscle level. The floor of 0.1 µV² (provisional) keeps the rounding remainder of a signal with nothing in that band from looking like a change of level.

### The two indices are not independent

Both are built from the same three band powers:

- more theta lowers both;
- more alpha raises the calm index and lowers the focus index;
- more power from 13 to 20 Hz raises the focus index and lowers the calm index.

Two worked examples. With theta, alpha and lower beta all at 50, both indices are `ln(50 / 100) = −0.693`.

```text
theta falls to 10:    focus = ln(50 / 60)  = −0.182     calm = ln(50 / 60)   = −0.182     (they move up together)
alpha rises to 200:   focus = ln(50 / 250) = −1.609     calm = ln(200 / 100) =  0.693     (they move apart)
```

### Baseline

The first seconds of a session are its baseline. While it is open, each second's focus index, calm index and muscle level are collected, and no z and no state are given.

At each second from second 60 (a setting) the baseline is tried:

```text
m     = median of the muscle levels of all collected seconds
kept  = the collected seconds with muscle level ≤ m + ln(2)
        (the muscle level is the mean of the two central channels' logarithms, so this
         is the geometric mean of their floored 30 to 45 Hz powers at most twice the median)
close   if there are at least 45 kept seconds and both indices have statistics
```

The statistics of an index are the median, the standard deviation (dividing by `n − 1`) and the count of its kept values; they exist only with at least 20 values and a standard deviation above 1e-9. If the baseline cannot close it stays open and is tried again at the next second. The line of the second at which it closes carries the statistics and `m`.

The baseline's values come from the same per-second series that is compared with them afterwards. Comparing an index with a baseline level, instead of using its absolute level, follows the second experiment of Freeman and others (1999); in neurofeedback, thresholds are usually calculated for each person, for example relative to a resting condition (Enriquez-Geppert and others 2017).

The factor of 2 for the muscle gate and the 45 values are provisional. Successive values of a 10 second window share nine tenths of their data, so 45 of them are far fewer than 45 independent values.

### z values

After the baseline, in a second that has indices:

```text
if muscle level > m + ln(2):   no z                    (the muscle gate)
otherwise:                     focus_z = (focus − baseline median of focus) / baseline sd of focus
                               calm_z  = likewise
```

A gated second keeps its indices in the line.

### State rule

Each index has a latch that is off or on. Once a second, after the baseline:

```text
with a z:     an index that is off turns on  after 10 seconds at or above 3.5;
              an index that is on  turns off after  5 seconds below 2.0.
              The count starts again at any second with a z that is not counting.
              Between the two levels nothing changes.
without a z:  nothing changes, the count included, for up to 30 seconds in a row.
              At the 31st the latch goes back to off with a count of zero.
```

The seconds that count need not be next to each other on the clock: five seconds at or above 3.5, up to 30 seconds without a z, then five more turn an index on.

The state of a second: absent during the baseline and in a record-only session; "no reading" in a second without a z; otherwise "focused" if only the focus index is on, "calm" if only the calm index is on, "neither" if neither is. When both are on, a focus session gives "focused" and a meditation session "calm".

A state names what this rule gave for these numbers. The builder wrote the body of the rule (`step_latch`) and chose its numbers, on the project owner's delegation of 2026-12-17.

All five numbers (3.5, 10 seconds, 2.0, 5 seconds, 30 seconds) are provisional. No source known to this project gives such numbers. They were chosen so that stationary noise is seldom labelled, using a simulation in numpy that is not in this repository: 300 simulated hours each of white noise and of 1/f noise, four independent channels. The ranges are over the two kinds of noise and the two indices.

|Enter at, held for; leave below, held for|Mean share of seconds on|95th-percentile session|Worst session|Sessions over 5 %|
|-|-|-|-|-|
|2.0, 5 s; 1.0, 5 s|4.7 to 6.2 %|17 to 24 %|46 to 62 %|32 to 34 %|
|3.0, 5 s; 2.0, 5 s|0.7 to 1.0 %|3.5 to 4.4 %|19 to 28 %|2.7 to 4.7 %|
|3.0, 10 s; 2.0, 5 s|0.1 to 0.2 %|0.4 to 0.8 %|4.2 to 9.6 %|0 to 0.7 %|
|**3.5, 10 s; 2.0, 5 s (used)**|0.1 % or less|0.0 to 0.2 %|2.2 to 4.4 %|none of 1200|
|4.0, 10 s; 2.0, 5 s|under 0.1 %|0.0 %|0.8 to 1.9 %|none|

In the same simulation, a sine wave added to C4 and C3 for 120 seconds in white noise of 5 µV standard deviation, strong enough to triple the power of its band, turned the index on within 17 seconds in all 150 runs. These are statements about sine waves in white noise. The crate's own tests repeat two hours of generated noise (no labelled second) and one planted sine wave for each index (`tests/analysis_noise.rs`).

## Sensor links

For each of the six pairs of sensors (A2–A1, A2–C4, A2–C3, A1–C4, A1–C3, C4–C3) and each of theta, alpha and beta, a link value is computed: the debiased estimator of the squared weighted phase-lag index of Vinck and others (2011), called dwPLI below.

### When

At each second `n` from 40 with `n` divisible by 5, from the usable segments among `n − 40` to `n − 2` (at most 39). With fewer than 30 usable segments there are no links at that second. The line of that second carries them; other lines carry none.

### On which signals

The links are computed on the four filtered channels as the headset delivers them: neither the central nor the average-reference derivation is used. This was the project owner's decision of 2026-12-17.

The reason: on signals re-referenced to the mean of the four, the imaginary cross-spectra of each sensor with the other three sum to zero, so the six values of a segment have only three degrees of freedom, and a sensor whose signal is unrelated to the others can still show links. In generated noise in which two pairs share a lagged source and one channel is independent, five of the six alpha links stood above the threshold after re-referencing, and only the two lagged pairs did without it. The cost: the values depend on where the headset's own reference is, and that position is not known.

The two were compared by simulation only. Nothing in this paragraph or the table was measured on a headset. In a head model with one pair of sources sharing a 10 Hz rhythm a quarter cycle apart under two sensors, 500 windows per case, alpha band only: on the average reference the true link was drawn in 99 % of windows together with 3.1 of the 5 others. On the signals as delivered, by where the hardware reference was assumed to be:

|Hardware reference at|True link drawn|Other links drawn (of 5)|Only the true link drawn|
|-|-|-|-|
|Fpz|99 %|0.8|48 %|
|Cz|95 %|1.0|42 %|
|M1|92 %|1.5|30 %|
|linked mastoids|98 %|2.1|11 %|

When a lagged source lay under the assumed reference site itself, 3.4 to 3.5 of the 6 links were drawn and none was real.

### The value

With `X_i` the transform of one segment of channel `i` (Hann window, as above) and `I` the imaginary part of `X_i × conj(X_j)` in one segment:

```text
value of a bin  = ( (Σ I)² − Σ I² ) / ( (Σ |I|)² − Σ I² )        sums over the segments
value of a band = mean over the bins of the band
```

The value is near 1 when one signal steadily leads or lags the other at the band's frequencies, and near 0 when the two have no steady phase difference, or one of exactly zero or half a cycle. It can be a little below 0. It does not say what produced a lag.

The estimator is a ratio, so on the rounding remainder of an empty bin it would return values as large as on a signal. A bin therefore counts as 0 in three cases: either channel's power in the bin, summed over the segments, is below 1e-18 of its summed power in bins 1 to 249; `Σ |I|` is below 1e-9 of the larger of the two channels' summed power in the bin; or the denominator is not above 1e-30.

### The threshold

A link is "drawn" when its value is above the threshold of its band. The threshold comes from the same segments with the channels shifted against each other by whole segments:

```text
40 times:
    draw four shifts, one for each channel, each below the number of segments K,
        all four drawn again until every two are at least 2 apart around the circle of K
    channel c of segment r becomes channel c of segment (r + shift[c]) mod K
    compute the dwPLI; keep the largest of the six values of each band
threshold of a band = the 95th percentile of its 40 largest values (linear interpolation)
```

The shifts come from a SplitMix64 generator seeded with the configured seed plus the number of the second, so the same samples always give the same thresholds.

A shift keeps each channel's own spectrum and breaks up a phase difference that two channels share only because they move together from moment to moment. It does not break up a phase difference between components that each keep their own phase through the whole window, such as two steady tones of one frequency: every shifted copy gives the value again, the threshold equals the value and the pair is not drawn. One such pair raises the threshold of its band for all six.

## Area values

Each second that has band powers also has twenty numbers: for each of five areas of a standard head, the power of one fixed weighted sum of the four channels in theta, alpha and beta, and from 1 to 45 Hz. They are estimates from four sensors through a standard head. They are not measurements of the activity of an area of the brain, and the head is not the wearer's.

### What is computed

For each usable segment, from the transforms of its four filtered channels (`X_c(f)` is the coefficient of channel `c` in bin `f`):

```text
m(f)    = (X_A2(f) + X_A1(f) + X_C4(f) + X_C3(f)) / 4
y_a(f)  = sum over the four channels c of  w[a][c] × (X_c(f) − m(f))
power of area a in a band  = sum over the band's bins of  2 |y_a(f)|² / (500 × 187.5)
total of area a            = the same sum over bins 2 to 90 (1.0 to 45.0 Hz, both included)
```

`w[a]` is the row of four weights of area `a`. Taking out `m(f)` is the average reference, so anything added equally to all four channels changes no value. The bands are theta, alpha and beta (13 to 30 Hz) of the [table above](#segments-spectra-and-bands).

At second `n` each of the twenty numbers is its mean over the usable segments of the window, when there are at least 5 and the indices have values: exactly when the line has `band_power`. Otherwise the line has no area values; nothing is filled in.

The line holds five rows in the order `left_upper`, `right_upper`, `left_lower`, `right_lower`, `middle`, each `[theta, alpha, beta, total]` in µV², with no names. Each number is rounded to 4 significant figures once, when the line is made, so the line holds exactly what is written; the values are estimates and more figures would say nothing. A value too large to round within the range of a number becomes 1.797e308. If any of the twenty is not finite the second has no reading at all.

Two readings can be made from a row:

- the power in a band, in µV² of a weighted sum whose weights have unit length. It is not a source strength;
- the share of a band, its power divided by the total. Because each number is rounded on its own, the three bands of a row can add up to as much as 0.1 % more than its total; the crate's `share` divides by the larger of the total and the sum of the three bands, so no share is above 1.

### Where the weights come from

The weights are forty numbers in `src/analysis/data/areas-v1.json`, compiled into the crate. Nothing is read or fetched when the crate runs. The file's `model` is `fsaverage-eloreta-5areas-1`, its SHA-256 is `d31d8f5998d63f8488950a9c05a7f89c94858eaf0c87754d8288758b2a41eb76`, and the file beside it, `areas-v1.provenance.json`, records how it was built (2026-12-17, MNE-Python 1.13.2, numpy 2.5.5, scipy 1.18.1, nibabel 5.5.0, Python 3.12.11). A developer builds it with `scripts/model/build_weights.py`:

- **The head.** fsaverage, the average subject of FreeSurfer, as MNE-Python (Gramfort and others 2013) downloads it: a three-layer boundary-element head with conductivities 0.3, 0.006 and 0.3 S/m, and 5124 sources on the cortex (spacing `ico4`, none closer than 5 mm to the inner skull), each with a fixed orientation.
- **The sensors.** At the standard-montage sites C3 and C4, and at TP9 for A1 and TP10 for A2. Where the headset's sensors sit on a head has not been measured. The script takes 15 mm as the uncertainty of each position; that is a judgement, not a measurement.
- **The inverse.** eLORETA (Pascual-Marqui 2007) as MNE-Python computes it, with `lambda2 = 1/9`, depth weighting 0.8, rank 3 and equal, independent noise on the four sensors. It does not depend on the data.
- **The areas.** The lobes of the PALS-B12 atlas (Van Essen 2005) that comes with fsaverage, five on each side. Lobes whose weight rows correlate above 0.9 are the same estimate from these four sensors and are merged, which leaves five areas:

|Area|Lobes|Sources|
|-|-|-|
|`left_upper`|left frontal and parietal|1335|
|`right_upper`|right frontal and parietal|1340|
|`left_lower`|left occipital and temporal|822|
|`right_lower`|right occipital and temporal|833|
|`middle`|left and right limbic|398|

An area's row is the inverse's kernel averaged over the area's sources, each signed by its agreement with the area's main sensor pattern, then scaled to unit length. Each row sums to zero. The file also holds, for each area, that sensor pattern in µV per nAm; the tests plant sources through it.

The two commands that check and rebuild the file need MNE-Python and download fsaverage once into a folder outside the repository. `--check` builds the model again, compares it with the shipped file and writes nothing; `--write` writes the weights, the provenance and `tests/fixtures/analysis/area_plants.json`.

```bash
uv run --no-project --python 3.12 \
    --with-requirements scripts/model/requirements.txt \
    python scripts/model/build_weights.py --cache <folder outside the repository> --check
uv run --no-project --python 3.12 \
    --with-requirements scripts/model/requirements.txt \
    python scripts/model/build_weights.py --cache <folder outside the repository> --write
```

**Terms of the files the model is built from**, as the provenance file records them (read on 2026-12-17). None of those files is in this repository; the weights file holds forty numbers computed from them.

- fsaverage: the download holds no licence file. A file in it says that distribution, usage and copying are covered by the licence agreement of the FreeSurfer source code. The page "FreeSurfer Software License Agreement", Version 1.0, February 2011, says that its Part B applies to downloads of software and data from FreeSurfer, and Part B grants "a royalty-free, non-exclusive license to use, reproduce, make derivative works of, display and distribute the Software" on five conditions; its paragraph 4 says "The Software has been designed for research purposes only". No statement was found of the terms under which MNE-Python distributes these files; that the agreement quoted is the one that applies to them is an inference. Whether numbers computed from the files fall under its conditions has not been settled there.
- The PALS-B12 lobes, in the same download: no terms of use were found.
- MNE-Python 1.13.2: BSD 3-clause.

### What the values can and cannot say

Four sensors whose reference is not known give three independent signals at each moment (the lead field of the four sensors has rank 3 once the channel mean is removed). Five values are computed from those three, so the five are not independent: the largest correlation between two weight rows is 0.72, and a source in one area also gives a value in the others. For a source spread over `left_upper`, `middle` reads 63 % of what `left_upper` reads.

The numbers below are **counts from a simulation in the head model, not from a headset**. The build script plants a 10 Hz source in a patch of 15 mm radius at a random place (30 nAm root mean square, 60 s), adds simulated background (5 µV root mean square in each average-referenced channel, 1/f) and sensor noise (1 µV), and names the area with the largest value. "Largest" is by one of two readings: *contrast*, each area's alpha power against its alpha power in a run without the source, or *share*, against its own total. A line holds neither as such: the share follows from a row, and the contrast needs values from a time without the source.

|Simulated with the shipped weights (eLORETA)|Named correctly|
|-|-|
|200 runs, 40 in each area, contrast|85 (43 %; one in five, 20 %, by chance): 20, 19, 13, 16 and 17 of 40 in the order of the rows|
|the same runs, share|89 (45 %): 19, 23, 13, 14 and 20 of 40|
|runs answered `middle`, contrast|66, of which the source was there in 17 (26 %)|
|runs answered `middle`, share|64, of which the source was there in 20 (31 %)|
|a source under sensor C3, 20 runs|`left_upper` in 20|
|a source under sensor C4, 20 runs|`right_upper` in 20|

- The prototype this model was developed in also moved every sensor 15 mm in a random direction and then counted 39 % correct (contrast, eLORETA). The build script does not repeat that run, and the prototype is not in this repository. The app's design document also gives 45 % and 42 %, in parentheses and marked as a beamformer's; that is a different inverse, which the shipped weights do not use.
- `middle` reads best as "not clearly one of the other four": about three quarters of the simulated runs answered `middle` had their source elsewhere.
- No link between areas is computed. The [sensor links](#sensor-links) are between sensors.
- "Left" and "right" in the names assume that C3 and A1 are on the left and C4 and A2 on the right. Which channel is which side has not been confirmed on a headset (see [Device](device.md)).
- The 20 runs of 20 under C3 and C4 are for the modelled positions of those sensors, on the modelled head.

## What has and has not been checked

**Known answers.** Each part is tested on synthesized signals whose answers are known: sine waves of known amplitude through the spectra, the designed response of the filters, band powers and indices of fixed powers, the state rule second by second, links of signals with a known lag, sources planted through the weights file's own sensor patterns, each of which has to come out largest in its own area with its known power, and whole streams with gaps, late starts, flat channels and values that are not finite (`tests/analysis_*.rs`).

**An independent computation.** `scripts/analysis/reference.py` computes the quantities in the table below in numpy and scipy from the description on this page, sharing no code with the crate; the one thing it restates is the SplitMix64 generator and the rule for the shifts, which define the shifted copies. Both run on the two committed captures, once with the limits above and once with every limit removed, so that the arithmetic is also compared on data the limits reject (`tests/analysis_reference.rs`). The area values are computed there with numpy alone from the same transforms and the weights file, which both sides read as data. Not part of this comparison: the state rule and its labels (`state` and `app_state`; the runs are record-only, which has neither); and which links are drawn (`drawn`), of which the values and thresholds are compared.

|Quantity|Largest difference|Tolerance of the test|
|-|-|-|
|band powers, indices, muscle level, baseline statistics, z values|4e-12 relative|1e-6 relative|
|link values and thresholds|2e-13 absolute|1e-6 absolute|
|area values (8060 numbers: 680 of the worn recording, 7380 of the desk recording)|every one is the reference's value rounded to 4 significant figures|what a value within 1e-6 relative of the reference's rounds to|
|app-style calm and focus ratios|1.5e-6 relative|1e-3 relative|
|app-style shares|8.3e-5 relative (the gamma share)|1e-3 relative|

Usable segments, contact classes, `app_clean`, the two scores, the second the baseline closes and the seconds that have links are equal.

The app-style difference is rounding in the crate's form of the order-24 filter, whose poles lie next to the unit circle. On one window of the worn recording, worked through in 80-digit arithmetic, the crate's sections and scipy's give the same shares; in double precision scipy's stay within 1e-13 of them and the crate's differ by up to 8e-5. No ratio of either recording is within 0.6 % of a level, so no score depends on it.

**The worn recording under the provisional limits.** The committed worn recording (`tests/fixtures/worn_cues_40s.bin`, 39 whole seconds, 38 segments) has no usable segment. The classes of its 38 segments:

|Sensor|good|weak|off|
|-|-|-|-|
|A2|0|0|38|
|A1|0|9|29|
|C4|9|13|16|
|C3|25|11|2|

So under the provisional limits no second of a worn headset has had an index, a z, a state or a link, and none has been looked at. The comparison above with the limits removed checks arithmetic; it says nothing about what those numbers mean on a head. The desk recording has no usable segment under the limits either.

**The weights file.** A test pins the file's checksum, and the loader refuses a file with another format, version, model name, channel order or area order, or a row that does not sum to zero or have unit length. `tests/python/test_area_weights.py` checks the file against the provenance; one test there, run only on request (`-m model`, with MNE-Python and the fsaverage files), rebuilds the model and compares it with the shipped file.

**No area value from a worn headset has been looked at.** The area values above are of the two captures with every limit removed, one of them a headset lying on a desk. Under the provisional limits the worn recording has no usable segment, so no line of it has area values. The comparison checks arithmetic; it says nothing about whether a value follows anything in a head.

**Not compared.** No app-style score computed here has been compared with one from the vendor's app.

## Not verified on a headset

- Where the headset's reference is. The link values depend on it.
- Whether the central sensors of this headset show any change in alpha between open and closed eyes. The one published test known to this project of a dry headphone with sensors at C3, C4, A1 and A2 (a different product, referenced to Cz) found the effect at the site it calls temporal and none at its central site (Mikhaylov and others 2024).
- Every limit and threshold on this page: the contact and amplitude limits, the muscle factor and floor, the five numbers of the state rule, and the 45 values of the baseline.
- What size of change in a worn recording the state rule responds to. The simulation's numbers are for a sine wave added to white noise; the spread of the indices on a head has not been measured.
- The app-style edge bins and the upper edge of gamma.
- Which way the calm index moves with the eyes closed or while keeping still. The cited papers do not show it for this ratio.
- Either measure on a head: under the provisional limits no worn second has been usable.
- Which channel is the left and which the right (see [Device](device.md)). The names of four of the five areas depend on it.
- Where the sensors sit on a head, and how far a wearer's head is from the standard one. The area weights assume the standard sites; the 15 mm uncertainty is a judgement.
- Whether an area value follows a source in that area on a head. The counts under [Area values](#area-values) are from a simulation.

## Sources

Each source is used only for the statement beside it.

|Used for|Source|
|-|-|
|beta / (alpha + theta) reflected task engagement best among the indices tried|Pope, A. T., Bogart, E. H. and Bartolome, D. S. (1995). Biocybernetic system evaluates indices of operator engagement in automated task. Biological Psychology 40, 187–195. <https://doi.org/10.1016/0301-0511(95)05116-3>|
|comparing an index with a baseline level|Freeman, F. G., Mikulka, P. J., Prinzel, L. J. and Scerbo, M. W. (1999). Evaluation of an adaptive automation system using three EEG indices with a visual tracking task. Biological Psychology 50, 61–76. <https://doi.org/10.1016/s0301-0511(99)00002-2>|
|most of the scalp recording above 20 Hz is of muscle origin (two subjects)|Whitham, E. M. and others (2007). Scalp electrical recording during paralysis: quantitative evidence that EEG frequencies above 20 Hz are contaminated by EMG. Clinical Neurophysiology 118, 1877–1888. <https://doi.org/10.1016/j.clinph.2007.04.027>|
|muscle activity detectable near the vertex above 12 Hz, with peaks in the beta range|Goncharova, I. I., McFarland, D. J., Vaughan, T. M. and Wolpaw, J. R. (2003). EMG contamination of EEG: spectral and topographical characteristics. Clinical Neurophysiology 114, 1580–1593. <https://doi.org/10.1016/s1388-2457(03)00093-2>|
|the logit brings relative band power close to a normal distribution|Gasser, T., Bächer, P. and Möcks, J. (1982). Transformations towards the normal distribution of broad band spectral parameters of the EEG. Electroencephalography and Clinical Neurophysiology 53, 119–124. <https://doi.org/10.1016/0013-4694(82)90112-2>|
|delta, theta, alpha and beta power with eyes closed against eyes open|Barry, R. J., Clarke, A. R., Johnstone, S. J., Magee, C. A. and Rushby, J. A. (2007). EEG differences between eyes-closed and eyes-open resting conditions. Clinical Neurophysiology 118, 2765–2773. <https://doi.org/10.1016/j.clinph.2007.07.028>|
|8 to 13 Hz and beta power over sensorimotor areas fall with movement; thresholds calculated for each person, relative to a resting condition|Enriquez-Geppert, S., Huster, R. J. and Herrmann, C. S. (2017). EEG-neurofeedback as a tool to modulate cognition and behavior: a review tutorial. Frontiers in Human Neuroscience 11, 51. <https://doi.org/10.3389/fnhum.2017.00051>|
|a dry headphone with sensors at C3, C4, A1 and A2, referenced to Cz, with no eyes-closed alpha effect at its central site|Mikhaylov, D., Saeed, M., Husain Alhosani, M. and Al Wahedi, Y. F. (2024). Comparison of EEG signal spectral characteristics obtained with consumer- and research-grade devices. Sensors 24, 8108. <https://doi.org/10.3390/s24248108>|
|the eLORETA inverse|Pascual-Marqui, R. D. (2007). Discrete, 3D distributed, linear imaging methods of electric neuronal activity. Part 1: exact, zero error localization. arXiv:0710.3341. <https://arxiv.org/abs/0710.3341>|
|the software that computes the head model and the inverse|Gramfort, A., Luessi, M., Larson, E., Engemann, D. A., Strohmeier, D., Brodbeck, C., Goj, R., Jas, M., Brooks, T., Parkkonen, L. and Hämäläinen, M. (2013). MEG and EEG data analysis with MNE-Python. Frontiers in Neuroscience 7, 267. <https://doi.org/10.3389/fnins.2013.00267>|
|the atlas whose lobes the areas are merged from|Van Essen, D. C. (2005). A Population-Average, Landmark- and Surface-based (PALS) atlas of human cerebral cortex. NeuroImage 28, 635–662. <https://doi.org/10.1016/j.neuroimage.2005.06.058>|
|the debiased weighted phase-lag index|Vinck, M., Oostenveld, R., van Wingerden, M., Battaglia, F. and Pennartz, C. M. A. (2011). An improved index of phase-synchronization for electrophysiological data in the presence of volume-conduction, noise and sample-size bias. NeuroImage 55, 1548–1565. <https://doi.org/10.1016/j.neuroimage.2011.01.055>|
