"""Build the weights of the five merged areas from a standard head model.

Development-time only. The library and the app never run this script and never
import MNE; they read the file it writes, ``src/analysis/data/areas-v1.json``.

Run it in an environment made from ``scripts/model/requirements.txt``:

    uv run --no-project --python 3.12 \
        --with-requirements scripts/model/requirements.txt \
        python scripts/model/build_weights.py --cache <folder> --check

``--cache`` names a folder outside the repository. MNE downloads its standard
fsaverage files into it once (about 800 MB) and the script keeps the source
space there. ``--check`` builds everything, compares the result with the
shipped file and writes nothing. ``--write`` writes the weights file, its
provenance file and the test fixture ``tests/fixtures/analysis/area_plants.json``,
and only if every check passed. The exit status is 0 when every check passed
and 1 otherwise; every check is printed with its numbers.

What is built: a forward model of the four sensors (C3, C4 and the two ear
sensors at the standard sites TP9 and TP10) on the fsaverage three-layer head,
the eLORETA kernel MNE-Python computes for it, and for each of five areas of
cortex a row of four weights. A row applied to the four channels gives an
estimate through a standard head from four sensors. It is not a measurement of
the activity of that area: four sensors with an unknown reference give three
independent signals, and the planted-source check below says how often a
simulated source is named in the right area.

The functions between the two "ported" marks are taken from the prototype this
model was developed in (its ``srcmodel.py`` and ``build_model.py``) with their
arithmetic, their seeds and the order of their random draws unchanged; only
what the five areas' eLORETA weights need was taken.

Inside this script the sensor order is C3, C4, A1, A2. The files are written
in the library's order, A2, A1, C4, C3; the columns are reordered in
``in_library_order`` and nowhere else.
"""

import argparse
import datetime
import hashlib
import json
import os
import sys
import warnings
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
WEIGHTS = ROOT / "src" / "analysis" / "data" / "areas-v1.json"
PROVENANCE = ROOT / "src" / "analysis" / "data" / "areas-v1.provenance.json"
PLANTS = ROOT / "tests" / "fixtures" / "analysis" / "area_plants.json"

SENSORS = ["C3", "C4", "A1", "A2"]
#: standard-montage site used for each sensor
SITES = {"C3": "C3", "C4": "C4", "A1": "TP9", "A2": "TP10"}
#: the library's channel order, and where each of its channels is in SENSORS
CHANNELS = ["A2", "A1", "C4", "C3"]
LIBRARY_ORDER = [SENSORS.index(c) for c in CHANNELS]

FS = 250
BANDS = {"theta": (4.0, 8.0), "alpha": (8.0, 13.0), "beta": (13.0, 30.0)}
LOW_HZ, HIGH_HZ = 1.0, 45.0
SEGMENT_S, STEP_S = 2.0, 1.0
SPACING = "ico4"
MINDIST_MM = 5.0
DEPTH = 0.8
LAMBDA2 = 1.0 / 9.0  # eLORETA regularisation (amplitude signal-to-noise 3)
SAME = 0.9  # |correlation| of two weight rows above this: the same estimate
PLACEMENT_SD_MM = 15.0  # a judgement of how far a sensor may sit from its site

PATCH_MM = 15.0  # radius of a planted source patch
PLANT_NAM = 30.0  # its total dipole moment, nAm root-mean-square
BACKGROUND_UV = 5.0  # background per channel (average reference), 1/f, RMS
SENSOR_UV = 1.0  # independent noise per sensor, white, RMS
SIM_SECONDS = 60
AREA_SITES = 40  # random places per merged area in the planted-source check
UNDER_RUNS = 20  # noisy runs of the source under each top sensor

AREA_ORDER = ["Left upper", "Right upper", "Left lower", "Right lower", "Middle"]
#: what each check must find (measured with the pinned packages on 2026-12-17)
EXPECT_SINGULAR = [5200.0, 4394.0, 2735.0]
EXPECT_MEMBERS = {
    "Left upper": ["L frontal", "L parietal"],
    "Right upper": ["R frontal", "R parietal"],
    "Left lower": ["L occipital", "L temporal"],
    "Right lower": ["R occipital", "R temporal"],
    "Middle": ["L limbic", "R limbic"],
}
EXPECT_SOURCES = [1335, 1340, 822, 833, 398]
EXPECT_CORRELATION = 0.72
EXPECT_TALLY = {"contrast": [20, 19, 13, 16, 17], "share": [19, 23, 13, 14, 20]}
EXPECT_UNDER = {"C3": ("Left upper", 39), "C4": ("Right upper", 37)}
CHECK_TOLERANCE = 1e-5

#: What the files the model is computed from are, and the terms found for them.
#: Every quote was read on the date given, in the file or at the address named.
LICENCES = {
    "read_on": "2026-12-17",
    "shipped": (
        "None of the files named here is in this repository. areas-v1.json "
        "holds forty numbers computed from them."
    ),
    "head_model": {
        "what": (
            "fsaverage, the average subject of FreeSurfer: its cortical "
            "surfaces, and the head surfaces and three-layer boundary-element "
            "model that MNE-Python made from it, as downloaded by "
            "mne.datasets.fetch_fsaverage of MNE-Python 1.13.2"
        ),
        "terms_found": (
            "The download holds no licence file. Its file "
            "fsaverage/scripts/recon-all.local-copy says 'Distribution, usage "
            "and copying of this software is covered under the terms found in "
            "the License Agreement file named 'COPYING' found in the "
            "FreeSurfer source code root directory' and gives the address "
            "https://surfer.nmr.mgh.harvard.edu/fswiki/FreeSurferOpenSourceLicense"
            " , which answered 'not found' on the day it was read. The page "
            "https://surfer.nmr.mgh.harvard.edu/fswiki/FreeSurferSoftwareLicense"
            " , headed 'FreeSurfer Software License Agreement' and 'Version "
            "1.0, February 2011', says 'Part B of this Agreement applies to "
            "downloads of software and/or data from' FreeSurfer, and in Part B "
            "paragraph 1 grants 'a royalty-free, non-exclusive license to use, "
            "reproduce, make derivative works of, display and distribute the "
            "Software, provided that' five conditions (a) to (e) are kept, "
            "among them '(c) you preserve and maintain all applicable "
            "attributions, copyright notices and licenses included in or "
            "applicable to the Software'. Paragraph 4 says 'The Software has "
            "been designed for research purposes only'."
        ),
        "not_found": (
            "No statement was found, in the download or in the MNE-Python "
            "1.13.2 package, of the terms under which MNE-Python distributes "
            "these files. That the agreement quoted above is the one that "
            "applies to them is an inference from the two quotes, not "
            "something either source says. Whether numbers computed from the "
            "files fall under its conditions has not been settled here."
        ),
    },
    "atlas": {
        "what": (
            "The PALS-B12 lobes, fsaverage/label/lh.PALS_B12_Lobes.annot and "
            "rh.PALS_B12_Lobes.annot of the same download. The metadata of "
            "fsaverage/label/lh.PALS_B12.labels.gii says 'Adapted from:  Van "
            "Essen, D.C. (2005) A Population-Average, Landmark- and "
            "Surface-based (PALS) Atlas of Human Cerebral Cortex.  Neuroimage."
            " 28: 635-62.' and 'New demarcation of lobes on PALS atlas, based "
            "on Ono et al atlas'."
        ),
        "terms_found": "None.",
        "not_found": (
            "No terms of use for the PALS-B12 files were found: not in the "
            "annotation files, not in the metadata of "
            "lh.PALS_B12.labels.gii, and not on "
            "https://surfer.nmr.mgh.harvard.edu/fswiki/PALS_B12 . They come "
            "in the same download as fsaverage; see head_model."
        ),
    },
    "software": {
        "what": "MNE-Python 1.13.2, which computes the model",
        "terms_found": (
            "BSD 3-clause: the file licenses/LICENSE.txt of the mne 1.13.2 "
            "distribution, which begins 'Copyright 2011-2025 MNE-Python "
            "authors'."
        ),
    },
}

#: orthonormal basis of the zero-sum (average reference) subspace of four channels
U = np.linalg.svd(np.eye(4) - 0.25, full_matrices=False)[0][:, :3]

failures = []


def check(ok, text):
    """Print one check as ``ok`` or ``FAILED`` and remember a failure."""
    ok = bool(ok)
    print(("  ok      " if ok else "  FAILED  ") + text)
    if not ok:
        failures.append(text)
    return ok


# ------------------------------------------------- ported from the prototype


def quiet():
    import mne

    mne.set_log_level("ERROR")
    warnings.filterwarnings("ignore", category=FutureWarning)
    warnings.filterwarnings("ignore", message=".*deprecated.*")
    return mne


def fetch(cache):
    """Download (once) the fsaverage files through MNE into `cache`.

    Returns the subjects folder. MNE's own settings file goes into
    `cache`/home, not into the home directory of whoever runs this.
    """
    mne = quiet()
    os.makedirs(cache, exist_ok=True)
    os.environ.setdefault("_MNE_FAKE_HOME_DIR", os.path.join(cache, "home"))
    os.makedirs(os.environ["_MNE_FAKE_HOME_DIR"], exist_ok=True)
    subjects = os.path.join(cache, "subjects")
    os.makedirs(subjects, exist_ok=True)
    mne.datasets.fetch_fsaverage(subjects_dir=subjects, verbose=False)
    return subjects


def montage_positions():
    """Standard-montage positions in mm, fsaverage MRI (surface RAS) coordinates."""
    mne = quiet()
    m = mne.channels.make_standard_montage("standard_1020")
    pos = m.get_positions()
    if pos["coord_frame"] != "mri":
        raise RuntimeError(
            f"montage frame is {pos['coord_frame']}, expected fsaverage MRI coordinates"
        )
    out = {k: v * 1000.0 for k, v in pos["ch_pos"].items()}
    out.update(
        LPA=pos["lpa"] * 1000.0, RPA=pos["rpa"] * 1000.0, NAS=pos["nasion"] * 1000.0
    )
    return out


def make_info(positions_mm=None):
    """An MNE Info for the four sensors with an average-reference projector.

    `positions_mm`: {sensor: xyz in fsaverage MRI mm}; default the standard sites.
    """
    mne = quiet()
    std = montage_positions()
    pos = {s: std[SITES[s]] for s in SENSORS}
    if positions_mm:
        pos.update({k: np.asarray(v, float) for k, v in positions_mm.items()})
    dig = mne.channels.make_dig_montage(
        ch_pos={s: pos[s] / 1000.0 for s in SENSORS},
        nasion=std["NAS"] / 1000.0,
        lpa=std["LPA"] / 1000.0,
        rpa=std["RPA"] / 1000.0,
        coord_frame="mri",
    )
    info = mne.create_info(SENSORS, FS, "eeg")
    info.set_montage(dig)
    raw = mne.io.RawArray(np.zeros((4, 2)), info)
    raw.set_eeg_reference("average", projection=True)
    return raw.info, pos


def source_space(subjects, cache):
    mne = quiet()
    path = os.path.join(cache, f"fsaverage-{SPACING}-src.fif")
    if not os.path.exists(path):
        src = mne.setup_source_space(
            "fsaverage", spacing=SPACING, subjects_dir=subjects, add_dist=False
        )
        mne.write_source_spaces(path, src, overwrite=True)
    return mne.read_source_spaces(path)


def bem_path(subjects):
    return os.path.join(
        subjects, "fsaverage", "bem", "fsaverage-5120-5120-5120-bem-sol.fif"
    )


def forward(info, src, subjects):
    """EEG forward solutions on the fsaverage three-layer BEM.

    Returns (free orientation in surface coordinates, which MNE's inverse
    wants; fixed along the surface normal, used everywhere else).
    """
    mne = quiet()
    fwd = mne.make_forward_solution(
        info,
        trans="fsaverage",
        src=src,
        bem=bem_path(subjects),
        eeg=True,
        meg=False,
        mindist=MINDIST_MM,
    )
    free = mne.convert_forward_solution(
        fwd, surf_ori=True, force_fixed=False, use_cps=True
    )
    return free, mne.convert_forward_solution(
        fwd, surf_ori=True, force_fixed=True, use_cps=True
    )


def gain(fwd):
    """Lead field in the order of SENSORS: 4 x sources, volts per ampere-metre."""
    order = [fwd["sol"]["row_names"].index(s) for s in SENSORS]
    return fwd["sol"]["data"][order]


def fwd_vertices(fwd):
    """(hemisphere index, vertex number, position mm) of every source."""
    hemi = np.concatenate(
        [np.full(len(s["vertno"]), h) for h, s in enumerate(fwd["src"])]
    )
    vert = np.concatenate([s["vertno"] for s in fwd["src"]])
    rr = fwd["source_rr"] * 1000.0
    return hemi, vert, rr


LOBE_NAMES = {
    "LOBE.FRONTAL": "frontal",
    "LOBE.PARIETAL": "parietal",
    "LOBE.TEMPORAL": "temporal",
    "LOBE.OCCIPITAL": "occipital",
    "LOBE.LIMBIC": "limbic",
}


def candidate_parcellations(subjects):
    """The ten lobes of the PALS-B12 atlas, five per side.

    Returns [(lobe name, hemisphere 'lh'|'rh', vertex numbers on the full
    surface)]. The prototype's function of this name also returned other
    parcellations; only the lobes were taken.
    """
    mne = quiet()
    lobes = []
    for lab in mne.read_labels_from_annot(
        "fsaverage", "PALS_B12_Lobes", subjects_dir=subjects
    ):
        base = lab.name.rsplit("-", 1)[0]
        if base in LOBE_NAMES:
            lobes.append((LOBE_NAMES[base], lab.hemi, lab.vertices))
    return lobes


def region_index(fwd, regions):
    """For each region the indices of its sources in the forward solution's columns."""
    hemi, vert, _ = fwd_vertices(fwd)
    out = []
    for _, h, vertices in regions:
        hi = 0 if h == "lh" else 1
        out.append(np.flatnonzero((hemi == hi) & np.isin(vert, vertices)))
    return out


def region_leadfields(G, index):
    """Region-level lead fields in the 3 reference-free coordinates (regions x 3).

    Also returns, for each region, the share of its sources' lead-field energy
    that the one pattern holds. Summary used: the first singular vector of the
    region's (average-referenced, surface-normal) source lead fields, scaled to
    the root-mean-square gain of the region's sources along it.
    """
    Y = U.T @ G
    L, share = [], []
    for idx in index:
        A = Y[:, idx]
        u, s, _ = np.linalg.svd(A, full_matrices=False)
        lead = u[:, 0] * s[0] / np.sqrt(len(idx))
        if lead @ A.mean(axis=1) < 0:
            lead = -lead
        L.append(lead)
        share.append(float(s[0] ** 2 / np.sum(s**2)))
    return np.array(L), np.array(share)


def eloreta_kernel(info, fwd_free):
    """Vertex-level eLORETA kernel from MNE (sources x 4).

    The inverse operator applied to the four unit sensor patterns. Noise
    covariance: equal, independent noise on the four sensors.
    """
    mne = quiet()
    cov = mne.make_ad_hoc_cov(info)
    inv = mne.minimum_norm.make_inverse_operator(
        info, fwd_free, cov, fixed=True, depth=DEPTH, rank={"eeg": 3}
    )
    ev = mne.EvokedArray(np.eye(4), info, tmin=0.0, nave=1)
    stc = mne.minimum_norm.apply_inverse(
        ev, inv, lambda2=LAMBDA2, method="eLORETA", pick_ori=None
    )
    order = [info["ch_names"].index(s) for s in SENSORS]
    return stc.data[:, order], inv


def region_weights_from_kernel(K, fwd, regions, index):
    """Region weights from a vertex-level kernel, regions x 4.

    The mean over the region's sources after the sign flip MNE uses for
    `extract_label_time_course(mode="mean_flip")`.
    """
    mne = quiet()
    W = []
    for (name, hemi, vertices), idx in zip(regions, index, strict=True):
        lab = mne.Label(vertices, hemi=hemi, name=name, subject="fsaverage")
        flip = mne.label_sign_flip(lab, fwd["src"])
        if len(flip) != len(idx):
            raise RuntimeError(
                f"{name}-{hemi}: {len(flip)} flips for {len(idx)} sources"
            )
        W.append((flip[:, None] * K[idx]).mean(axis=0))
    W = np.array(W)
    return W - W.mean(axis=1, keepdims=True)


def unit_rows(W):
    W3 = W @ U if W.shape[1] == 4 else W
    return W3 / np.maximum(np.linalg.norm(W3, axis=1, keepdims=True), 1e-300)


def same_estimate_groups(W, limit=SAME):
    """Groups of rows that are the same estimate, by complete linkage.

    Every row of a group has |correlation| above `limit` with every other row
    of the group. Returns (labels, |correlation| matrix).
    """
    from scipy.cluster.hierarchy import fcluster, linkage
    from scipy.spatial.distance import squareform

    R = np.abs(unit_rows(W) @ unit_rows(W).T)
    if len(R) == 1:
        return np.array([1]), R
    D = 1.0 - R
    np.fill_diagonal(D, 0.0)
    Z = linkage(squareform(np.clip(D, 0, None), checks=False), "complete")
    return fcluster(Z, 1.0 - limit, "distance"), R


def segment_coefficients(x):
    """Fourier coefficients of 2 s segments every 1 s, 1 to 45 Hz.

    Mean removed, Hann window. Returns (segments, bins, channels), the bin
    frequencies, and the factor that turns |coef|^2 into power per hertz.
    """
    length, step = int(SEGMENT_S * FS), int(STEP_S * FS)
    seg = np.lib.stride_tricks.sliding_window_view(x, length, axis=0)[::step].transpose(
        0, 2, 1
    )
    w = np.hanning(length)
    freqs = np.fft.rfftfreq(length, 1.0 / FS)
    keep = np.flatnonzero((freqs >= LOW_HZ) & (freqs <= HIGH_HZ))
    coef = np.fft.rfft(
        (seg - seg.mean(axis=1, keepdims=True)) * w[None, :, None], axis=1
    )[:, keep, :]
    return coef, freqs[keep], 2.0 / (FS * np.sum(w**2))


def band_bins(freqs, band):
    return np.flatnonzero((freqs >= band[0]) & (freqs < band[1]))


def pink(rng, n, size):
    """`size` independent series of 1/f noise, n samples, unit variance."""
    f = np.fft.rfftfreq(n, 1.0 / FS)
    shape = np.zeros_like(f)
    shape[1:] = 1.0 / np.sqrt(f[1:])
    spec = (
        rng.standard_normal((len(f), size)) + 1j * rng.standard_normal((len(f), size))
    ) * shape[:, None]
    x = np.fft.irfft(spec, n=n, axis=0)
    return x / x.std(axis=0)


def narrowband(rng, n, f0, width=1.0):
    """A unit-variance oscillation around f0 with wandering amplitude and phase.

    A complex analytic series; take the real part, or multiply by exp(i lag)
    first.
    """
    f = np.fft.fftfreq(n, 1.0 / FS)
    spec = (rng.standard_normal(n) + 1j * rng.standard_normal(n)) * np.exp(
        -0.5 * ((f - f0) / width) ** 2
    )
    z = np.fft.ifft(spec)
    return z / np.sqrt(np.mean(np.abs(z) ** 2) / 2.0)


class Geometry:
    """A forward model for one set of sensor positions."""

    def __init__(self, src, subjects, positions_mm=None):
        self.info, self.pos = make_info(positions_mm)
        self.free, self.fwd = forward(self.info, src, subjects)
        self.G = gain(self.fwd)  # 4 x sources, V/Am
        self.Y = U.T @ self.G  # the 3 reference-free signals
        self.hemi, self.vert, rr_head = fwd_vertices(self.fwd)
        # source positions and where MNE put the electrodes on the scalp:
        # head coordinates -> MRI mm
        mne = quiet()
        t = self.fwd["mri_head_t"]
        inv = np.linalg.inv(t["trans"])
        self.rr = mne.transforms.apply_trans(inv, rr_head / 1000.0) * 1000.0
        loc = np.array(
            [
                self.fwd["info"]["chs"][self.fwd["info"]["ch_names"].index(s)]["loc"][
                    :3
                ]
                for s in SENSORS
            ]
        )
        self.sensor_mri = mne.transforms.apply_trans(inv, loc) * 1000.0


def background_mixer(geo):
    """4 x 4 matrix M for the background of the simulated signals.

    M @ (4 unit 1/f series) has the covariance of equal, independent sources
    everywhere on the cortex, scaled to BACKGROUND_UV per average-referenced
    channel.
    """
    Gr = geo.G - geo.G.mean(axis=0, keepdims=True)
    S = Gr @ Gr.T
    S *= (BACKGROUND_UV * 1e-6) ** 2 * 4 / np.trace(S)
    w, v = np.linalg.eigh(S)
    return v * np.sqrt(np.clip(w, 0, None))


def simulate(rng, geo, plants, seconds, common_uv=0.0):
    """Sensor signals in volts (samples x 4).

    `plants`: (source indices, Hz, nAm, lag in degrees, key); plants with the
    same key share one oscillation, each delayed by its lag.
    """
    n = int(seconds * FS)
    x = pink(rng, n, 4) @ background_mixer(geo).T
    x += rng.standard_normal((n, 4)) * SENSOR_UV * 1e-6
    shared = {}
    for idx, hz, nam, lag, key in plants:
        if key not in shared:
            shared[key] = narrowband(rng, n, hz)
        s = np.real(shared[key] * np.exp(-1j * np.deg2rad(lag)))
        x += np.outer(s, geo.G[:, idx].mean(axis=1) * nam * 1e-9)
    if common_uv:
        x += pink(rng, n, 1) * common_uv * 1e-6
    return x


def band_cov(coef, freqs, band):
    """Covariance of the 3 reference-free signals in a band.

    The real part of the mean cross-spectrum over segments, summed over the
    band's bins.
    """
    z = coef[:, band_bins(freqs, band), :] @ U
    return np.real(np.einsum("sbi,sbj->ij", z, np.conj(z))) / len(coef)


def node_power(W, C3):
    W3 = W @ U
    return np.einsum("ai,ij,aj->a", W3, C3, W3)


def eloreta_region_weights(geo, K, regions, index, L3):
    """Region weights from the MNE eLORETA kernel.

    The mean over the region's sources, each signed by whether its sensor
    pattern agrees with the region's pattern; rows scaled to unit length (so
    that equal sensor noise gives equal output at every node).
    """
    W = np.array(
        [
            (np.sign(geo.Y[:, i].T @ lead)[:, None] * K[i]).mean(axis=0)
            for i, lead in zip(index, L3, strict=True)
        ]
    )
    W = W - W.mean(axis=1, keepdims=True)
    return W / np.linalg.norm(W, axis=1, keepdims=True)


def merge_areas(regions, groups):
    """One area per group of lobes that are the same estimate.

    Returns [(name, members (indices of the lobes), [(hemisphere, vertices)])],
    in a fixed order.
    """
    out = []
    for g in sorted(set(groups)):
        members = [k for k in range(len(regions)) if groups[k] == g]
        hemis = {regions[k][1] for k in members}
        lobes = {regions[k][0] for k in members}
        if len(hemis) == 2:
            name = "Middle"
        else:
            side = "Left" if hemis == {"lh"} else "Right"
            name = (
                f"{side} upper" if lobes & {"frontal", "parietal"} else f"{side} lower"
            )
        parts = [
            (
                h,
                np.unique(
                    np.concatenate(
                        [regions[k][2] for k in members if regions[k][1] == h]
                    )
                ),
            )
            for h in sorted(hemis)
        ]
        out.append((name, members, parts))
    order = AREA_ORDER
    if sorted(a[0] for a in out) != sorted({a[0] for a in out}) or any(
        a[0] not in order for a in out
    ):
        raise SystemExit(
            f"the groups of lobes do not make the expected areas: {[a[0] for a in out]}"
        )
    return sorted(out, key=lambda a: order.index(a[0]))


def area_index(geo, areas):
    return [
        np.flatnonzero(
            np.any(
                [
                    (geo.hemi == (0 if h == "lh" else 1)) & np.isin(geo.vert, v)
                    for h, v in parts
                ],
                axis=0,
            )
        )
        for _, _, parts in areas
    ]


def area_weights(geo, K, areas):
    """Lead field and eLORETA weights of each merged area.

    The lead field is the first singular vector of all the area's sources'
    lead fields; the weights are the MNE kernel averaged over all its sources,
    each signed by agreement with that pattern. Both come from the forward
    model, not from the lobes' outputs.
    """
    idx = area_index(geo, areas)
    L3, share = region_leadfields(geo.G, idx)
    W = np.array(
        [
            (np.sign(geo.Y[:, i].T @ lead)[:, None] * K[i]).mean(axis=0)
            for i, lead in zip(idx, L3, strict=True)
        ]
    )
    W = W - W.mean(axis=1, keepdims=True)
    return idx, L3, share, W / np.linalg.norm(W, axis=1, keepdims=True)


def simulation_areas(geo, areas, Wa, sites=AREA_SITES):
    """Planted noisy 10 Hz sources at `sites` random places in every area.

    A place is a 15 mm patch around a randomly drawn source of the area; one
    60 s run each. The answer is the area with the largest value. Two readings:
    "contrast", the alpha power of each area's estimate against the same
    estimate's alpha power in a run without the source, and "share", against
    its own power from 1 to 45 Hz in the same run. Returns the two tallies
    (row: the area the source was in; column: the area named).

    The prototype's function also ran a beamformer and moved sensors; this is
    its eLORETA half for the sensors as modelled, with the same draws.
    """
    na = len(areas)
    band = BANDS["alpha"]
    idx0 = area_index(geo, areas)
    pick = np.random.default_rng(314)
    seeds_at = [pick.choice(i, size=min(sites, len(i)), replace=False) for i in idx0]
    T = {rule: np.zeros((na, na), int) for rule in ("contrast", "share")}
    for a in range(na):
        for k, seed in enumerate(seeds_at[a][:sites]):
            p = np.flatnonzero(
                (geo.hemi == geo.hemi[seed])
                & (np.linalg.norm(geo.rr - geo.rr[seed], axis=1) <= PATCH_MM)
            )
            rng = np.random.default_rng([2000, a, k])
            c_on, f, _ = segment_coefficients(
                simulate(rng, geo, [(p, 10.0, PLANT_NAM, 0.0, "a")], SIM_SECONDS)
            )
            c_off, _, _ = segment_coefficients(simulate(rng, geo, [], SIM_SECONDS))
            C_on, C_off = band_cov(c_on, f, band), band_cov(c_off, f, band)
            C_broad = band_cov(c_on, f, (LOW_HZ, HIGH_HZ + 1))
            pw = node_power(Wa, C_on)
            T["contrast"][a, int(np.argmax(pw / node_power(Wa, C_off)))] += 1
            T["share"][a, int(np.argmax(pw / node_power(Wa, C_broad)))] += 1
    return T


# ------------------------------------------- end of the ported functions


def in_library_order(a):
    """Columns C3, C4, A1, A2 reordered to A2, A1, C4, C3, rounded to 6 decimals."""
    return (np.round(np.asarray(a, float)[..., LIBRARY_ORDER], 6) + 0.0).tolist()


def lobe_name(region):
    return f"{'L' if region[1] == 'lh' else 'R'} {region[0]}"


def build(cache):
    """Run steps 1 to 6. Returns (weights file, plants file, checks, positions).

    Returns None in place of the files when the five areas could not be made.
    """
    mne = quiet()
    checks = {}

    print("1. forward model")
    subjects = fetch(cache)
    src = source_space(subjects, cache)
    geo = Geometry(src, subjects)
    rank = int(np.linalg.matrix_rank(geo.G))
    rank_free = int(np.linalg.matrix_rank(geo.G - geo.G.mean(axis=0)))
    sv3 = np.linalg.svd(geo.Y, compute_uv=False)
    bem = mne.read_bem_solution(bem_path(subjects))
    layers = len(bem["surfs"])
    conductivity = [float(s["sigma"]) for s in bem["surfs"]]
    sources = int(geo.G.shape[1])
    check(
        rank == 4 and geo.G.shape == (4, 5124),
        f"the lead field is {geo.G.shape[0]} x {sources} and has rank {rank} "
        "(expected 4 x 5124, rank 4)",
    )
    check(
        rank_free == 3,
        f"with the channel mean removed it has rank {rank_free} (expected 3)",
    )
    off = np.abs(sv3 / np.array(EXPECT_SINGULAR) - 1.0).max()
    check(
        off < 0.01,
        "its three reference-free singular values are "
        f"{sv3[0]:.1f}, {sv3[1]:.1f}, {sv3[2]:.1f}; the furthest is {off:.2%} from "
        f"{EXPECT_SINGULAR} (limit 1 %)",
    )
    check(
        layers == 3,
        f"the head model has {layers} layers, conductivities {conductivity} S/m "
        "(expected 3)",
    )
    checks["forward"] = {
        "sources": sources,
        "rank": rank,
        "rank_reference_free": rank_free,
        "singular_values_reference_free": np.round(sv3, 1).tolist(),
        "bem_layers": layers,
    }
    positions = {
        "frame": "fsaverage MRI (surface RAS) coordinates",
        "site": {s: np.round(geo.pos[s], 1).tolist() for s in CHANNELS},
        "on_scalp": {
            s: np.round(geo.sensor_mri[SENSORS.index(s)], 1).tolist() for s in CHANNELS
        },
    }

    print("2. eLORETA kernel")
    K, inv = eloreta_kernel(geo.info, geo.free)
    row_sum = float(np.abs(K.sum(axis=1)).max() / np.abs(K).max())
    check(
        row_sum < 1e-9,
        "every row of the kernel sums to zero over the sensors (largest row sum "
        f"{row_sum:.1e} of the largest entry, limit 1e-9)",
    )
    regions = candidate_parcellations(subjects)
    index = region_index(geo.fwd, regions)
    x = np.random.default_rng(1).standard_normal((4, 2500)) * 1e-6
    raw = mne.io.RawArray(x, geo.info.copy())
    stc = mne.minimum_norm.apply_inverse_raw(
        raw, inv, lambda2=LAMBDA2, method="eLORETA", pick_ori=None
    )
    labels = [
        mne.Label(v, hemi=h, name=nm, subject="fsaverage") for nm, h, v in regions
    ]
    tc = mne.extract_label_time_course(stc, labels, geo.fwd["src"], mode="mean_flip")
    Wm = region_weights_from_kernel(K, geo.fwd, regions, index)
    rel = float(np.abs(tc.T - x.T @ Wm.T).max() / np.abs(tc).max())
    check(
        len(regions) == 10 and rel < 1e-6,
        f"mean-flip weights of the {len(regions)} lobes reproduce "
        "mne.extract_label_time_course on 10 s of seeded noise (largest relative "
        f"difference {rel:.1e}, limit 1e-6)",
    )
    checks["kernel"] = {
        "largest_row_sum_over_largest_entry": row_sum,
        "mean_flip_largest_relative_difference": rel,
    }

    print("3. the five areas")
    L3, _ = region_leadfields(geo.G, index)
    We = eloreta_region_weights(geo, K, regions, index, L3)
    groups, _ = same_estimate_groups(We)
    try:
        areas = merge_areas(regions, groups)
    except SystemExit as error:
        check(False, str(error))
        return None, None, checks, positions
    members = {a[0]: [lobe_name(regions[k]) for k in a[1]] for a in areas}
    check(
        members == EXPECT_MEMBERS and [a[0] for a in areas] == AREA_ORDER,
        f"the lobes group at |correlation| above {SAME} into {members}",
    )
    idx, La3, _, Wa = area_weights(geo, K, areas)
    counts = [len(i) for i in idx]
    check(
        counts == EXPECT_SOURCES,
        f"sources per area {counts} (expected {EXPECT_SOURCES})",
    )
    R = same_estimate_groups(Wa)[1]
    largest = float(R[~np.eye(len(areas), dtype=bool)].max())
    check(
        abs(largest - EXPECT_CORRELATION) <= 0.01 and largest < SAME,
        "the largest |correlation| of two areas' weight rows is "
        f"{largest:.4f} (expected {EXPECT_CORRELATION} within 0.01, below {SAME})",
    )
    checks["areas"] = {
        "members": members,
        "sources": counts,
        "largest_weight_correlation": round(largest, 4),
    }

    print("4. weights")
    weights = in_library_order(Wa)
    leadfield = in_library_order(La3 @ U.T * 1e-3)
    sums = float(np.abs(np.sum(weights, axis=1)).max())
    lengths = float(np.abs(np.linalg.norm(weights, axis=1) - 1.0).max())
    check(
        sums < 5e-6 and lengths < 5e-6,
        f"as written, each weight row sums to zero (largest {sums:.1e}) and has "
        f"unit length (furthest {lengths:.1e}); limit 5e-6",
    )
    answer = (np.array(weights) @ np.array(leadfield).T) ** 2
    own = np.argmax(answer, axis=0).tolist()
    check(
        own == list(range(len(areas))),
        f"each area's own pattern is answered most by that area (largest at {own})",
    )
    model = {
        "format": "open-eno-area-weights",
        "version": 1,
        "model": "fsaverage-eloreta-5areas-1",
        "channels": CHANNELS,
        "leadfield_unit": "microvolts per nAm",
        "areas": [
            {
                "id": name.lower().replace(" ", "_"),
                "name": name,
                "lobes": members[name],
                "sources": counts[a],
                "weights": weights[a],
                "leadfield": leadfield[a],
            }
            for a, (name, _, _) in enumerate(areas)
        ],
    }

    print(f"5. planted sources ({AREA_SITES} places per area, {SIM_SECONDS} s each)")
    T = simulation_areas(geo, areas, Wa)
    checks["planted"] = {"runs_per_area": AREA_SITES}
    for rule, limit in (("contrast", 85), ("share", 89)):
        got = np.diag(T[rule]).tolist()
        total = int(sum(got))
        want = EXPECT_TALLY[rule]
        check(
            all(abs(g - w) <= 2 for g, w in zip(got, want, strict=True))
            and abs(total - limit) <= 6
            and total > 80,
            f"'{rule}' reading: named correctly {got} of {AREA_SITES} per area, "
            f"{total} of {AREA_SITES * len(areas)} (expected {want} each within 2, "
            f"{limit} within 6, above 80)",
        )
        checks["planted"][rule] = {
            "correct_per_area": got,
            "correct": total,
            "runs": AREA_SITES * len(areas),
            "tally": T[rule].tolist(),
        }

    print(f"6. under the top sensors ({UNDER_RUNS} runs each)")
    names = [a[0] for a in areas]
    band = BANDS["alpha"]
    plants = {"unit": "microvolts per nAm", "channels": CHANNELS}
    checks["under_sensor"] = {}
    for sensor, (want, size) in EXPECT_UNDER.items():
        k = SENSORS.index(sensor)
        seed_v = int(np.argmin(np.linalg.norm(geo.rr - geo.sensor_mri[k], axis=1)))
        p = np.flatnonzero(
            (geo.hemi == geo.hemi[seed_v])
            & (np.linalg.norm(geo.rr - geo.rr[seed_v], axis=1) <= PATCH_MM)
        )
        hits = 0
        for run in range(UNDER_RUNS):
            rng = np.random.default_rng([3000, run])
            c_on, f, _ = segment_coefficients(
                simulate(rng, geo, [(p, 10.0, PLANT_NAM, 0.0, "a")], SIM_SECONDS)
            )
            c_off, _, _ = segment_coefficients(simulate(rng, geo, [], SIM_SECONDS))
            C_on, C_off = band_cov(c_on, f, band), band_cov(c_off, f, band)
            hits += (
                names[int(np.argmax(node_power(Wa, C_on) / node_power(Wa, C_off)))]
                == want
            )
        check(
            len(p) == size and hits == UNDER_RUNS,
            f"the patch around the source nearest {sensor} ({len(p)} sources, "
            f"expected {size}) is named {want} {hits} times of {UNDER_RUNS} "
            f"(expected {UNDER_RUNS})",
        )
        checks["under_sensor"][sensor] = {
            "sources": len(p),
            "named": want,
            "times": int(hits),
            "runs": UNDER_RUNS,
        }
        plants[f"under_{sensor.lower()}"] = in_library_order(
            geo.G[:, p].mean(axis=1) * 1e-3
        )
    return model, plants, checks, positions


def compare(model, plants):
    """Step 7 with --check: the fresh build against the committed files."""
    print("7. against the shipped file")
    if not (WEIGHTS.exists() and PLANTS.exists()):
        check(False, "the shipped weights file and the planted patterns exist")
        return
    shipped = json.loads(WEIGHTS.read_text())
    same_shape = all(
        shipped.get(key) == model[key]
        for key in ("format", "version", "model", "channels", "leadfield_unit")
    ) and [(a["id"], a["sources"], a["lobes"]) for a in shipped.get("areas", [])] == [
        (a["id"], a["sources"], a["lobes"]) for a in model["areas"]
    ]
    check(same_shape, "the same format, channels, ids, order, lobes and source counts")
    if same_shape:
        for key in ("weights", "leadfield"):
            d = float(
                np.abs(
                    np.array([a[key] for a in shipped["areas"]])
                    - np.array([a[key] for a in model["areas"]])
                ).max()
            )
            check(
                d <= CHECK_TOLERANCE,
                f"every {key} value is within {CHECK_TOLERANCE} of the shipped one "
                f"(largest difference {d:.1e})",
            )
    fixture = json.loads(PLANTS.read_text())
    ok = fixture.get("channels") == plants["channels"]
    d = float("inf")
    if ok:
        d = max(
            float(np.abs(np.array(fixture[key]) - np.array(plants[key])).max())
            for key in ("under_c3", "under_c4")
        )
    check(
        ok and d <= CHECK_TOLERANCE,
        f"the two planted patterns are within {CHECK_TOLERANCE} of area_plants.json "
        f"(largest difference {d:.1e})",
    )


def write(model, plants, checks, positions):
    """Step 7 with --write: the weights, the planted patterns, the provenance."""
    import mne
    import nibabel
    import scipy

    print("7. writing")
    text = json.dumps(model, indent=2) + "\n"
    WEIGHTS.parent.mkdir(parents=True, exist_ok=True)
    WEIGHTS.write_bytes(text.encode())
    PLANTS.parent.mkdir(parents=True, exist_ok=True)
    PLANTS.write_text(json.dumps(plants, indent=2) + "\n")
    provenance = {
        "file": WEIGHTS.name,
        "sha256": hashlib.sha256(WEIGHTS.read_bytes()).hexdigest(),
        "built": datetime.date.today().isoformat(),
        "script": "scripts/model/build_weights.py",
        "what": (
            "Weights that turn the four channels into an estimate for each of "
            "five areas of a standard head. The values they give are computed "
            "from four sensors through that head; they are not measurements "
            "of the activity of a brain area."
        ),
        "packages": {
            "python": sys.version.split()[0],
            "mne": mne.__version__,
            "numpy": np.__version__,
            "scipy": scipy.__version__,
            "nibabel": nibabel.__version__,
        },
        "head_model": {
            "subject": "fsaverage",
            "bem_conductivity": [0.3, 0.006, 0.3],
            "spacing": SPACING,
            "sources": checks["forward"]["sources"],
            "mindist_mm": MINDIST_MM,
        },
        "sensor_sites": SITES,
        "sensor_positions_mm": positions,
        "placement_uncertainty_mm": PLACEMENT_SD_MM,
        "inverse": {
            "method": "eLORETA",
            "lambda2": round(LAMBDA2, 10),
            "depth": DEPTH,
            "orientation": "fixed",
            "rank": 3,
        },
        "licences": LICENCES,
        "checks": checks,
    }
    PROVENANCE.write_text(json.dumps(provenance, indent=2) + "\n")
    for path in (WEIGHTS, PROVENANCE, PLANTS):
        print(f"  wrote {path.relative_to(ROOT)}")
    print(f"  sha256 {provenance['sha256']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--cache",
        required=True,
        help="folder outside the repository for the fsaverage download",
    )
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--check", action="store_true", help="compare with the shipped file"
    )
    mode.add_argument("--write", action="store_true", help="write the three files")
    args = parser.parse_args()
    cache = Path(args.cache).resolve()
    if cache == ROOT or ROOT in cache.parents:
        raise SystemExit("--cache must name a folder outside the repository")

    model, plants, checks, positions = build(str(cache))
    if model is not None and args.check:
        compare(model, plants)
    if failures:
        print(f"\n{len(failures)} CHECK(S) FAILED; nothing was written:")
        for text in failures:
            print("  -", text)
        return 1
    if args.write:
        write(model, plants, checks, positions)
    print("all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
