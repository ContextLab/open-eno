"""An independent reference for the crate's signal analysis, in numpy and scipy.

    uv run python scripts/analysis/reference.py <recording folder> <out.json> [--band-powers]

It reads a recording folder with ``open_eno.read_recording`` and computes, for
every whole second of it, the numbers that ``docs/analysis.md`` describes. It is
written from that description and shares no code with the Rust: the filters are
designed by ``scipy.signal``, the spectra come from ``numpy.fft.rfft``, and the
statistics from ``numpy``. The one thing restated from the crate is the
SplitMix64 generator and the rule for the shifts, because they define which
shifted copies the links' thresholds are taken from.

The area values are computed with numpy alone from the same transforms and
the weights in ``src/analysis/data/areas-v1.json``, which is read as data: the
file is the model, and both this script and the crate apply it. They are
written here as computed, not rounded; the crate's lines hold them rounded to
4 significant figures.

``tests/analysis_reference.rs`` compares the crate with the two files this
script wrote, ``tests/fixtures/analysis/worn_cues_40s.json`` and
``desk_6min.json``; ``tests/python/test_analysis_reference.py`` checks that the
committed files are what the script computes.

The output holds two runs of the same recording. ``gated`` uses the provisional
contact and amplitude limits. ``ungated`` uses no limit at all, so that the
arithmetic of the indices, the baseline, the area values and the links is
compared on real data that the provisional limits reject. Both use a 60 Hz notch and seed 0. The
numbers are computed from four signals; none is a measurement of a mental
state or of the activity of an area of the brain.
"""

import argparse
import json
import math
from fractions import Fraction
from pathlib import Path

import numpy as np
import open_eno
from scipy import signal

FS = 250
A2, A1, C4, C3 = 0, 1, 2, 3
MAINS_HZ = 60.0

# The 2 s segments of the causal chain.
SEGMENT = 500
STEP = 250
WINDOW_SEGMENTS = 9
MIN_USABLE = 5
THETA, ALPHA, BETA = (4.0, 8.0), (8.0, 13.0), (13.0, 30.0)
BETA_LOW, MUSCLE = (13.0, 20.0), (30.0, 45.0)

# The provisional limits, in microvolts.
PROVISIONAL = {
    "amplitude_limit": 100.0,
    "weak_level": 60.0,
    "off_level": 150.0,
    "flat_level": 0.05,
    "weak_mains": 20.0,
    "off_mains": 100.0,
    "weak_drift": 150.0,
    "off_drift": 600.0,
}
NO_LIMITS = {key: math.inf for key in PROVISIONAL} | {"flat_level": 0.0}

# The area values: the weights file, and the range a band's share is taken of.
AREA_WEIGHTS_FILE = (
    Path(__file__).resolve().parents[2] / "src" / "analysis" / "data" / "areas-v1.json"
)
AREA_IDS = ["left_upper", "right_upper", "left_lower", "right_lower", "middle"]
BROAD_HZ = (1.0, 45.0)

# The baseline and the muscle gate.
BASELINE_SECONDS = 60
MIN_BASELINE_VALUES = 45
MIN_STATISTICS_VALUES = 20
MIN_SPREAD = 1e-9
MUSCLE_FACTOR = 2.0
MUSCLE_FLOOR_UV2 = 0.1

# The links.
PAIRS = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]
LINK_WINDOW_S = 40
LINK_STEP_S = 5
MIN_LINK_SEGMENTS = 30
SURROGATES = 40
LINK_SEED = 0

# The app-style values.
APP_WINDOW = 2500
APP_TRIM = 125
APP_FFT = 750
APP_STEP = 250
APP_BANDS = (THETA, ALPHA, BETA, (30.0, 45.0))
CALM_LEVEL = 1.3
FOCUS_LEVEL = 0.4


def timeline(recording) -> np.ndarray:
    """The rows on the timeline of sample indices, lost indices as NaN rows."""
    data = np.asarray(recording.data, dtype=float)
    if not np.isfinite(data).all():
        raise ValueError("the reference handles finite samples only")
    parts, taken, index = [], 0, 0
    for at, count in recording.lost:
        before = at - index
        parts.append(data[taken : taken + before])
        parts.append(np.full((count, 4), np.nan))
        taken += before
        index = at + count
    parts.append(data[taken:])
    rows = np.concatenate(parts)
    # Samples lost after the last row are the end of the stream, not a gap.
    while len(rows) and np.isnan(rows[-1, 0]):
        rows = rows[:-1]
    return rows


def runs(given: np.ndarray) -> list[tuple[int, int]]:
    """The stretches of consecutive indices that were given, as (start, end)."""
    edges = np.flatnonzero(np.diff(np.concatenate(([0], given.astype(int), [0]))))
    return list(zip(edges[::2].tolist(), edges[1::2].tolist(), strict=True))


def causal_chain() -> np.ndarray:
    """High-pass, low-pass and mains notch as second-order sections."""
    high = signal.butter(2, 1.0, "highpass", fs=FS, output="sos")
    low = signal.butter(4, 45.0, "lowpass", fs=FS, output="sos")
    b, a = signal.iirnotch(MAINS_HZ, 30.0, fs=FS)
    notch = signal.tf2sos(b, a)
    return np.vstack([high, low, notch])


def filter_runs(rows: np.ndarray) -> np.ndarray:
    """Each channel through the chain, started again at every run's first sample."""
    sos = causal_chain()
    settled = signal.sosfilt_zi(sos)
    out = np.full_like(rows, np.nan)
    for start, end in runs(~np.isnan(rows[:, 0])):
        for c in range(4):
            x = rows[start:end, c]
            out[start:end, c], _ = signal.sosfilt(sos, x, zi=settled * x[0])
    return out


def in_band(freqs: np.ndarray, band: tuple[float, float]) -> np.ndarray:
    """The bins of a band: the lower edge is in it, the upper edge is not."""
    return (freqs >= band[0]) & (freqs < band[1])


class Spectrum:
    """Hann-windowed transforms of 2 s segments, scaled to microvolts squared."""

    def __init__(self):
        self.window = signal.get_window("hann", SEGMENT)
        self.freqs = np.fft.rfftfreq(SEGMENT, 1.0 / FS)
        self.scale = 2.0 / (SEGMENT * np.sum(self.window**2))

    def coefficients(self, x: np.ndarray) -> np.ndarray:
        return np.fft.rfft(x * self.window)

    def power(self, coefficients: np.ndarray) -> np.ndarray:
        return self.scale * np.abs(coefficients) ** 2

    def bands(self, x: np.ndarray, bands) -> list[float]:
        power = self.power(self.coefficients(x))
        return [float(power[in_band(self.freqs, band)].sum()) for band in bands]


def area_weights() -> np.ndarray:
    """The weight of each channel for each of the five areas, from the file."""
    model = json.loads(AREA_WEIGHTS_FILE.read_text())
    if model["channels"] != ["A2", "A1", "C4", "C3"]:
        raise ValueError(f"the weights are for channels {model['channels']}")
    if [area["id"] for area in model["areas"]] != AREA_IDS:
        raise ValueError("the areas of the weights file are not the five expected")
    return np.array([area["weights"] for area in model["areas"]], dtype=float)


def area_rows(coefficients: np.ndarray, weights: np.ndarray, spectrum) -> np.ndarray:
    """Theta, alpha, beta and 1 to 45 Hz power of each area for one segment.

    ``coefficients`` holds the transform of each filtered channel (4 x bins).
    The mean over the four channels is taken out of every bin, each area's
    signal is its weighted sum of the four, and its power is added up over the
    bins of each band and over 1 to 45 Hz, both ends included.
    """
    referenced = coefficients - coefficients.mean(axis=0, keepdims=True)
    power = spectrum.power(weights @ referenced)
    freqs = spectrum.freqs
    broad = (freqs >= BROAD_HZ[0]) & (freqs <= BROAD_HZ[1])
    columns = [
        power[:, in_band(freqs, band)].sum(axis=1) for band in (THETA, ALPHA, BETA)
    ]
    columns.append(power[:, broad].sum(axis=1))
    return np.stack(columns, axis=1)


def contact_class(raw: np.ndarray, filtered: np.ndarray, spectrum, limits) -> str:
    """Good, weak or off for one sensor in one segment."""
    level = math.sqrt(np.mean(filtered**2))
    power = spectrum.power(spectrum.coefficients(raw - raw.mean()))
    mains = math.sqrt(power[np.abs(spectrum.freqs - MAINS_HZ) <= 1.0].sum())
    drift = abs(raw[-125:].mean() - raw[:125].mean())
    if (
        level < limits["flat_level"]
        or level > limits["off_level"]
        or mains > limits["off_mains"]
        or drift > limits["off_drift"]
    ):
        return "off"
    if (
        level > limits["weak_level"]
        or mains > limits["weak_mains"]
        or drift > limits["weak_drift"]
    ):
        return "weak"
    return "good"


def segment_values(
    raw: np.ndarray, filtered: np.ndarray, spectrum, limits, weights
) -> dict:
    """What one segment without a lost sample gives."""
    contact = [
        contact_class(raw[:, c], filtered[:, c], spectrum, limits) for c in range(4)
    ]
    ears = (filtered[:, A1] + filtered[:, A2]) / 2.0
    central = [filtered[:, C4] - ears, filtered[:, C3] - ears]
    referenced = filtered - filtered.mean(axis=1, keepdims=True)
    peak = max(np.abs(np.array(central)).max(), np.abs(referenced).max())
    usable = "off" not in contact and peak <= limits["amplitude_limit"]
    values = {"contact": contact, "usable": bool(usable)}
    if usable:
        values["central"] = [spectrum.bands(x, (THETA, ALPHA, BETA)) for x in central]
        values["average_reference"] = [
            spectrum.bands(referenced[:, c], (THETA, ALPHA, BETA)) for c in range(4)
        ]
        values["index"] = [
            spectrum.bands(x, (THETA, ALPHA, BETA_LOW, MUSCLE)) for x in central
        ]
        values["coefficients"] = np.array(
            [spectrum.coefficients(filtered[:, c]) for c in range(4)]
        )
        values["areas"] = area_rows(values["coefficients"], weights, spectrum)
    return values


def indices(index_bands: np.ndarray) -> tuple[float, float, float] | None:
    """Focus index, calm index and muscle level from two channels' mean powers."""
    theta, alpha, beta_low, muscle = index_bands.T
    with np.errstate(divide="ignore", invalid="ignore"):
        focus = np.log(beta_low / (alpha + theta))
        calm = np.log(alpha / (theta + beta_low))
        level = np.log(np.where(muscle < MUSCLE_FLOOR_UV2, MUSCLE_FLOOR_UV2, muscle))
    each = np.array([focus, calm, level])
    if not np.isfinite(each).all():
        return None
    return tuple(float(v) for v in each.mean(axis=1))


def statistics(values: list[float]) -> dict | None:
    """Median, standard deviation (n - 1) and count, when there is a spread."""
    if len(values) < MIN_STATISTICS_VALUES:
        return None
    sd = float(np.std(values, ddof=1))
    if not (math.isfinite(sd) and sd > MIN_SPREAD):
        return None
    return {"median": float(np.median(values)), "sd": sd, "n": len(values)}


class SplitMix64:
    """The SplitMix64 generator."""

    MASK = (1 << 64) - 1

    def __init__(self, seed: int):
        self.state = seed & self.MASK

    def next(self) -> int:
        self.state = (self.state + 0x9E3779B97F4A7C15) & self.MASK
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & self.MASK
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & self.MASK
        return z ^ (z >> 31)


def shifts(rng: SplitMix64, k: int) -> list[int]:
    """Four shifts below k, every two at least 2 apart around the circle of k."""
    while True:
        drawn = [rng.next() % k for _ in range(4)]
        apart = all(
            min(abs(drawn[i] - drawn[j]), k - abs(drawn[i] - drawn[j])) >= 2
            for i, j in PAIRS
        )
        if apart:
            return drawn


def dwpli(x: np.ndarray, empty: np.ndarray, freqs: np.ndarray) -> np.ndarray:
    """The debiased weighted phase-lag index: rows theta, alpha, beta; six pairs.

    ``x`` has shape (segments, 4, bins). A bin is 0 where either channel is
    empty, where the summed |Im| is below 1e-9 of the larger channel power, and
    where the denominator is not above 1e-30.
    """
    out = np.zeros((3, 6))
    for p, (i, j) in enumerate(PAIRS):
        imaginary = np.imag(x[:, i, :] * np.conj(x[:, j, :]))
        total = imaginary.sum(axis=0)
        magnitudes = np.abs(imaginary).sum(axis=0)
        squares = (imaginary**2).sum(axis=0)
        larger = np.maximum(
            (np.abs(x[:, i, :]) ** 2).sum(axis=0), (np.abs(x[:, j, :]) ** 2).sum(axis=0)
        )
        denominator = magnitudes**2 - squares
        valid = (
            ~empty[i]
            & ~empty[j]
            & (magnitudes >= 1e-9 * larger)
            & (denominator > 1e-30)
        )
        value = np.zeros(len(freqs))
        value[valid] = (total[valid] ** 2 - squares[valid]) / denominator[valid]
        for b, band in enumerate((THETA, ALPHA, BETA)):
            out[b, p] = value[in_band(freqs, band)].mean()
    return out


def links(second: int, x: np.ndarray, freqs: np.ndarray) -> dict:
    """The links of the window that ends at ``second``, from its usable segments."""
    k = len(x)
    power = (np.abs(x) ** 2).sum(axis=0)
    empty = power < 1e-18 * power[:, 1:250].sum(axis=1, keepdims=True)
    value = dwpli(x, empty, freqs)
    rng = SplitMix64(LINK_SEED + second)
    largest = np.zeros((SURROGATES, 3))
    for s in range(SURROGATES):
        by = shifts(rng, k)
        shifted = np.stack([np.roll(x[:, c, :], -by[c], axis=0) for c in range(4)], 1)
        largest[s] = dwpli(shifted, empty, freqs).max(axis=1)
    threshold = np.percentile(largest, 95, axis=0)
    names = ("theta", "alpha", "beta")
    return {
        "window_end_s": second,
        "segments": k,
        "value": {name: value[b].tolist() for b, name in enumerate(names)},
        "threshold": {name: float(threshold[b]) for b, name in enumerate(names)},
    }


def chain_run(rows, filtered, limits, band_powers: bool) -> dict:
    """The per-second values of the causal chain under one set of limits."""
    spectrum = Spectrum()
    weights = area_weights()
    seconds = len(rows) // FS
    segments = []
    for k in range(max(seconds - 1, 0)):
        part = slice(STEP * k, STEP * k + SEGMENT)
        if np.isnan(rows[part, 0]).any():
            segments.append(None)
        else:
            segments.append(
                segment_values(rows[part], filtered[part], spectrum, limits, weights)
            )

    def usable(first: int, last: int) -> list[dict]:
        window = segments[max(first, 0) : max(last + 1, 0)]
        return [s for s in window if s is not None and s["usable"]]

    lines, link_lines = [], []
    collected, baseline, closed_at = [], None, None
    for n in range(1, seconds + 1):
        newest = segments[n - 2] if n >= 2 else None
        used = usable(n - 10, n - 2)
        line = {
            "second": n,
            "usable_segments": len(used),
            "contact": newest["contact"] if newest else None,
        }
        reading = None
        if len(used) >= MIN_USABLE:
            reading = indices(np.mean([s["index"] for s in used], axis=0))
        focus, calm, muscle = reading if reading else (None, None, None)
        line |= {"focus": focus, "calm": calm, "muscle": muscle}
        # Five rows of theta, alpha, beta and 1 to 45 Hz power, where there
        # is a reading: the mean over the same usable segments.
        line["areas"] = (
            np.mean([s["areas"] for s in used], axis=0).tolist() if reading else None
        )
        if band_powers:
            for name in ("central", "average_reference"):
                line[name] = (
                    np.mean([s[name] for s in used], axis=0).tolist()
                    if reading
                    else None
                )

        line |= {"focus_z": None, "calm_z": None}
        if baseline is None:
            if reading:
                collected.append(reading)
            if n >= BASELINE_SECONDS and collected:
                levels = np.array([v[2] for v in collected])
                median = float(np.median(levels))
                kept = [
                    v for v in collected if v[2] <= median + math.log(MUSCLE_FACTOR)
                ]
                focus_stats = statistics([v[0] for v in kept])
                calm_stats = statistics([v[1] for v in kept])
                if len(kept) >= MIN_BASELINE_VALUES and focus_stats and calm_stats:
                    baseline = {
                        "second": n,
                        "focus": focus_stats,
                        "calm": calm_stats,
                        "muscle_median": median,
                    }
                    closed_at = n
        elif reading and muscle <= baseline["muscle_median"] + math.log(MUSCLE_FACTOR):
            for name, value in (("focus", focus), ("calm", calm)):
                stats = baseline[name]
                line[name + "_z"] = (value - stats["median"]) / stats["sd"]
        lines.append(line)

        if n >= LINK_WINDOW_S and n % LINK_STEP_S == 0:
            window = usable(n - LINK_WINDOW_S, n - 2)
            if len(window) >= MIN_LINK_SEGMENTS:
                x = np.array([s["coefficients"] for s in window])
                link_lines.append(links(n, x, spectrum.freqs))
    assert closed_at is None or baseline["second"] == closed_at
    return {"seconds": lines, "links": link_lines, "baseline": baseline}


def app_band_bins() -> list[np.ndarray]:
    """The bins of theta, alpha, beta and gamma on the added-up frequency axis.

    The frequency of a bin is reached by adding 250 / 750 to zero once per bin,
    so the bins at 8 Hz and at 30 Hz come out just below those values and
    belong to the lower band.
    """
    axis, hz = [], 0.0
    for _ in range(APP_FFT // 2 + 1):
        axis.append(hz)
        hz += FS / APP_FFT
    axis = np.array(axis)
    return [np.flatnonzero((axis >= lo) & (axis < hi)) for lo, hi in APP_BANDS]


def app_shares(x: np.ndarray, sos: np.ndarray, bins) -> np.ndarray | None:
    """The four band shares of one derivation of 2500 samples."""
    once = signal.sosfilt(sos, x)
    twice = signal.sosfilt(sos, once[::-1])[::-1]
    kept = twice[APP_TRIM : APP_WINDOW - APP_TRIM]
    sd = np.std(kept, ddof=1)
    if not (np.isfinite(sd) and sd > 0.0):
        return None
    scaled = (kept - kept.mean()) / sd
    window = signal.get_window("hamming", APP_FFT, fftbins=False)
    starts = range(0, len(scaled) - APP_FFT + 1, APP_STEP)
    power = np.zeros(APP_FFT // 2 + 1)
    for start in starts:
        part = scaled[start : start + APP_FFT]
        amplitude = 2.0 * np.abs(np.fft.rfft((part - part.mean()) * window)) / APP_FFT
        power += amplitude**2
    power /= len(starts)
    bands = np.array([power[b].sum() for b in bins])
    total = bands.sum()
    if not (np.isfinite(total) and total > 0.0):
        return None
    return bands / total


def app_values(rows: np.ndarray) -> list[dict | None]:
    """The app-style values of every second, from the samples as they came."""
    sos = signal.butter(12, [0.5, 45.0], "bandpass", fs=FS, output="sos")
    bins = app_band_bins()
    out = []
    for n in range(1, len(rows) // FS + 1):
        window = rows[max(FS * n - APP_WINDOW, 0) : FS * n]
        if len(window) < APP_WINDOW or np.isnan(window).any():
            out.append(None)
            continue
        shares = [
            app_shares(window[:, c] - window[:, A2], sos, bins) for c in (A1, C4, C3)
        ]
        if any(s is None for s in shares):
            out.append(None)
            continue
        theta, alpha, beta, gamma = (float(v) for v in np.mean(shares, axis=0))
        with np.errstate(divide="ignore", invalid="ignore"):
            calm, focus = float(np.divide(alpha, beta)), float(np.divide(beta, theta))
        out.append(
            {
                "theta": theta,
                "alpha": alpha,
                "beta": beta,
                "gamma": gamma,
                "calm": calm if math.isfinite(calm) else None,
                "focus": focus if math.isfinite(focus) else None,
            }
        )
    return out


def score(values: list[float | None], level: float) -> int | None:
    """The percentage of the values at or above the level, halves going up."""
    there = [v for v in values if v is not None]
    if not there:
        return None
    at_or_above = sum(v >= level for v in there)
    return math.floor(Fraction(100 * at_or_above, len(there)) + Fraction(1, 2))


def compute(folder: Path, band_powers: bool = False) -> dict:
    """The reference values of the recording in ``folder``.

    With ``band_powers`` every ungated second also carries the mean band powers
    of the two central and the four average-referenced signals.
    """
    rows = timeline(open_eno.read_recording(str(folder)))
    filtered = filter_runs(rows)
    app = app_values(rows)

    gated_run = chain_run(rows, filtered, PROVISIONAL, band_powers=False)
    gated = []
    for line, values in zip(gated_run["seconds"], app, strict=True):
        clean = values is not None and line["usable_segments"] == WINDOW_SEGMENTS
        gated.append(
            {
                "second": line["second"],
                "usable_segments": line["usable_segments"],
                "contact": line["contact"],
                "app": values,
                "app_clean": clean,
            }
        )

    ungated_run = chain_run(rows, filtered, NO_LIMITS, band_powers)
    for line in ungated_run["seconds"]:
        del line["contact"]

    there = [v for v in app if v is not None]
    return {
        "samples": len(rows),
        "app_score": {
            "calm": score([v["calm"] for v in there], CALM_LEVEL),
            "focus": score([v["focus"] for v in there], FOCUS_LEVEL),
        },
        "gated": {"seconds": gated},
        "ungated": ungated_run,
    }


def dumps(result: dict) -> str:
    """The result as JSON, each second and each set of links on a line of its own."""

    def one(value) -> str:
        return json.dumps(value, allow_nan=False)

    def many(values: list) -> str:
        return "[\n" + ",\n".join(one(v) for v in values) + "\n]"

    ungated = result["ungated"]
    return (
        "{\n"
        f'"samples": {one(result["samples"])},\n'
        f'"app_score": {one(result["app_score"])},\n'
        f'"gated": {{"seconds": {many(result["gated"]["seconds"])}}},\n'
        f'"ungated": {{"baseline": {one(ungated["baseline"])},\n'
        f'"seconds": {many(ungated["seconds"])},\n'
        f'"links": {many(ungated["links"])}}}\n'
        "}\n"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("folder", type=Path, help="a recording folder")
    parser.add_argument("out", type=Path, help="the JSON file to write")
    parser.add_argument(
        "--band-powers",
        action="store_true",
        help="also write each ungated second's mean band powers",
    )
    args = parser.parse_args()
    result = compute(args.folder, args.band_powers)
    args.out.write_text(dumps(result))
    print(f"{len(result['gated']['seconds'])} seconds written to {args.out}")


if __name__ == "__main__":
    main()
