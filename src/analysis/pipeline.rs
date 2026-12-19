//! One line of results for each second of a stream of samples.
//!
//! [`Analyzer`] takes the samples in order, with the places where samples
//! were lost, and gives one [`Metrics`] for every complete second. Everything
//! is placed on the timeline of sample indices, which counts lost samples
//! too: second `n` (from 1) is indices `250(n − 1)` up to `250n`, and it is
//! complete once every index below `250n` has been given or skipped as lost.
//!
//! - Each channel goes through its own filter chain
//!   ([`Chain::eeg`]). The chain is set to the first sample at the start and
//!   after every gap.
//! - Segment `k` (from 0) is indices `250k` up to `250k + 500`. A segment
//!   that holds a lost index is not used and has no contact classes. A
//!   segment in which a raw or filtered sample is not finite (NaN or
//!   infinite) is not used either; its contact classes say off for that
//!   sensor.
//! - A second's band powers are the mean over the usable segments among the
//!   last 9, when at least 5 of them are usable. Its two indices and its
//!   muscle level ([`super::index`]) are computed from the mean powers of
//!   each central channel and then averaged over the two channels.
//! - A second that has band powers also has the values of the five areas
//!   ([`super::areas`]), from the same usable segments and the weights
//!   compiled into the library; a second without band powers has none. They
//!   are estimates from four sensors through a standard head.
//! - The first seconds are the baseline: the median and the standard
//!   deviation of the two indices over those seconds, taken from the same
//!   per-second values that are compared with them afterwards. A second
//!   whose muscle level is above the median level of the collected seconds
//!   by more than `ln(muscle_factor)` is left out, and the baseline closes
//!   at the first second, from `baseline_seconds` on, at which
//!   `min_baseline_values` seconds are left in. Its statistics are in the
//!   line of that second and in no other.
//! - After the baseline, each index is given as a distance from the
//!   baseline's median (a z), and a state label follows from the state rule
//!   ([`super::state`]). A second whose muscle level is above the
//!   baseline's median level by more than `ln(muscle_factor)` has its
//!   indices in the line and no z: for the rule it is a second without a
//!   reading.
//! - Every 5 seconds from second 40, the links ([`super::links`]) are
//!   computed from the usable segments of the last 40 seconds. They are in
//!   the line of that second and in no other.
//! - From second 10, the app-style values ([`super::appstyle`]) are computed
//!   from the last 10 seconds of the samples as they came, not filtered.
//!   They are there whatever the contact classes say, and only when none of
//!   those 10 seconds was lost; the line also says whether the nine segments
//!   of the same 10 seconds were all usable.
//!
//! The lines are numbers computed from the four signals. They do not say
//! what produced the signals. The numbers of the state rule, of the muscle
//! gate and of the baseline ([`StateNumbers`]) are provisional.

use super::appstyle::{AppStyle, AppValues, CALM_LEVEL, FOCUS_LEVEL, WINDOW_SAMPLES};
use super::areas::{area_segment, area_values, AreaSegment, AreaValues, AreaWeights};
use super::filter::{Chain, Mains};
use super::index::{
    baseline_stats, central_indices, index_bands, mean_index_bands, BaselineStats, IndexBands,
    Indices,
};
use super::links::{links, Links, SegmentCoefficients, LINK_STEP_S, LINK_WINDOW_S};
use super::quality::{classify, contact_features, segment_usable, Contact, Thresholds};
use super::spectrum::{band_power, mean_bands, SegmentFft};
use super::state::{state_for, step_latch, Latch, SessionKind, State, StateNumbers};
use super::{average_reference, central, Bands, SEGMENT_SAMPLES, STEP_SAMPLES};
use crate::chunk::Chunk;
use crate::replay::Recording;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt;

/// Samples in one second.
const SECOND: u64 = STEP_SAMPLES as u64;
/// Segments in the window a second's band powers are averaged over.
const WINDOW_SEGMENTS: u64 = 9;
/// Fewest usable segments in the window for a second to have a reading.
const MIN_USABLE_SEGMENTS: usize = 5;
/// Segments kept: those that lie within the window of the links.
const KEPT_SEGMENTS: usize = LINK_WINDOW_S as usize - 1;

/// The most samples that can be skipped as lost in one run: the most the
/// headset's 16 bit packet counter can report between two samples. A run of
/// this length completes at most 263 seconds, so one call never returns
/// more lines than that for the samples it skips. A longer run is refused
/// ([`AnalysisError::GapTooLong`]).
pub const MAX_LOST_SAMPLES: u64 = 65_535;

/// What an [`Analyzer`] is set up with.
///
/// More settings may be added in a later version, so outside this crate a
/// `Config` is built with [`Config::new`] and adjusted with the `with_*`
/// methods or by assigning to a field of the value `new` returned.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Config {
    /// The kind of session, which the state label depends on.
    pub kind: SessionKind,
    /// The mains frequency the filters remove; written as its frequency in
    /// Hz when serialized.
    pub mains: Mains,
    /// The second at which the baseline closes, if it has enough values by
    /// then; otherwise it closes at the first later second at which it has.
    pub baseline_seconds: u32,
    /// The limits for the contact classes and for using a segment.
    pub thresholds: Thresholds,
    /// The numbers of the state rule.
    pub numbers: StateNumbers,
    /// The seed of the links' thresholds: the window that ends at second
    /// `n` uses `link_seed + n`.
    pub link_seed: u64,
}

impl Config {
    /// The configuration for a session of `kind`: 60 Hz mains, a baseline of
    /// 60 seconds, the default thresholds and state numbers, and seed 0.
    pub fn new(kind: SessionKind) -> Config {
        Config {
            kind,
            mains: Mains::Hz60,
            baseline_seconds: 60,
            thresholds: Thresholds::default(),
            numbers: StateNumbers::default(),
            link_seed: 0,
        }
    }

    /// This configuration with the mains frequency `mains`.
    #[must_use]
    pub fn with_mains(mut self, mains: Mains) -> Config {
        self.mains = mains;
        self
    }

    /// This configuration with a baseline that closes at second
    /// `baseline_seconds`.
    #[must_use]
    pub fn with_baseline_seconds(mut self, baseline_seconds: u32) -> Config {
        self.baseline_seconds = baseline_seconds;
        self
    }

    /// This configuration with the limits `thresholds`.
    #[must_use]
    pub fn with_thresholds(mut self, thresholds: Thresholds) -> Config {
        self.thresholds = thresholds;
        self
    }

    /// This configuration with the state rule's numbers `numbers`.
    #[must_use]
    pub fn with_numbers(mut self, numbers: StateNumbers) -> Config {
        self.numbers = numbers;
        self
    }

    /// This configuration with the links' seed `link_seed`.
    #[must_use]
    pub fn with_link_seed(mut self, link_seed: u64) -> Config {
        self.link_seed = link_seed;
        self
    }
}

/// The power in each band of the six derived signals, in µV².
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BandPower {
    /// Each channel minus the mean of the four, in channel order.
    pub average_reference: [Bands; 4],
    /// C4 and C3, each minus the mean of the two ear channels.
    pub central: [Bands; 2],
}

/// The statistics of the baseline: of the two indices over the seconds that
/// were left in, and the muscle level those seconds were chosen by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Baseline {
    pub focus: BaselineStats,
    pub calm: BaselineStats,
    /// The median muscle level of every second collected for the baseline,
    /// those left out included.
    pub muscle_median: f64,
}

/// The results for one second.
///
/// An [`Analyzer`] makes these, and a line read back with serde gives the
/// same value; code outside this crate reads the fields and does not build
/// one, so that a later version can add fields without a breaking change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Metrics {
    /// The number of the second, from 1.
    pub second: u64,
    /// The usable segments among the last 9, divided by 9.
    pub usable_fraction: f64,
    /// The contact class of each sensor in the newest segment, or `None`
    /// when there is no such segment yet or it holds a lost sample.
    pub contact: Option<[Contact; 4]>,
    /// The mean band powers over the usable segments, or `None` when fewer
    /// than 5 of the last 9 are usable or the indices have no value. Its
    /// beta is 13 to 30 Hz; the indices use 13 to 20 Hz.
    pub band_power: Option<BandPower>,
    /// The values of the five areas over the same usable segments: a row
    /// for each area in the order of [`super::areas::AREA_IDS`], each
    /// holding the numbers of [`super::areas::ROW_VALUES`]. There exactly
    /// when `band_power` is. They are estimates from four sensors through a
    /// standard head, not measurements of an area of the brain. They are
    /// rounded to 4 significant figures when the line is made
    /// ([`AreaValues::rounded`]), so the line holds what is written. A
    /// second whose area values are not all finite has no reading.
    pub areas: Option<AreaValues>,
    /// The app-style values of the last 10 seconds of samples as they came:
    /// `None` before second 10, when a sample of those 10 seconds was lost,
    /// and when [`AppStyle::second`] gives none. They do not depend on the
    /// contact classes.
    pub app: Option<AppValues>,
    /// Whether `app` is there and the nine segments of the same 10 seconds
    /// were all usable.
    pub app_clean: bool,
    /// The label from the two app-style ratios: `None` in a record-only
    /// session, [`State::NoReading`] unless `app_clean`; otherwise from
    /// whether the focus ratio is at or above [`FOCUS_LEVEL`] and the calm
    /// ratio at or above [`CALM_LEVEL`], as [`state_for`] combines them.
    pub app_state: Option<State>,
    /// The focus index of the central channels, when there is a reading.
    pub focus: Option<f64>,
    /// The calm index of the central channels, when there is a reading.
    pub calm: Option<f64>,
    /// The muscle level of the central channels, when there is a reading.
    pub muscle: Option<f64>,
    /// Whether this second is part of the baseline.
    pub in_baseline: bool,
    /// The statistics of the baseline, in the line of the second at which
    /// it closed; `None` in every other line.
    pub baseline: Option<Baseline>,
    /// The focus index as a distance from the baseline's median, in the
    /// baseline's standard deviations; after the baseline only, and `None`
    /// in a second that the muscle gate leaves out.
    pub focus_z: Option<f64>,
    /// The calm index likewise.
    pub calm_z: Option<f64>,
    /// The label the state rule gives this second: `None` during the
    /// baseline and in a record-only session, [`State::NoReading`] in a
    /// second without a z.
    pub state: Option<State>,
    /// The links, in the line of a second at which they were computed
    /// (every fifth from second 40) and had enough usable segments; `None`
    /// in every other line. Whoever shows them keeps the last ones.
    pub links: Option<Links>,
}

/// Why an [`Analyzer`] refused its samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisError {
    /// The samples start before the index the analyzer has reached.
    OutOfOrder { expected: u64, got: u64 },
    /// `lost` samples would be skipped as lost in one run, more than
    /// `limit`, which is [`MAX_LOST_SAMPLES`]. The analyzer keeps no line
    /// for each second of so long a run; the stream after it can be given
    /// to a new analyzer ([`Analyzer::starting_at`]).
    GapTooLong { lost: u64, limit: u64 },
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnalysisError::OutOfOrder { expected, got } => write!(
                f,
                "samples out of order: expected index {expected} or later, got {got}"
            ),
            AnalysisError::GapTooLong { lost, limit } => write!(
                f,
                "{lost} samples lost in one run: at most {limit} can be skipped"
            ),
        }
    }
}

impl std::error::Error for AnalysisError {}

/// Refuses a run of lost samples longer than [`MAX_LOST_SAMPLES`].
fn check_run(lost: u64) -> Result<(), AnalysisError> {
    if lost > MAX_LOST_SAMPLES {
        return Err(AnalysisError::GapTooLong {
            lost,
            limit: MAX_LOST_SAMPLES,
        });
    }
    Ok(())
}

/// What is kept of a usable segment.
struct Usable {
    power: BandPower,
    /// The powers the indices use, of the two central signals: from the
    /// same transforms as `power.central`.
    index: [IndexBands; 2],
    /// The transform of each filtered channel as it is, for the links.
    coefficients: SegmentCoefficients,
    /// The values of the five areas, from `coefficients`.
    areas: AreaSegment,
}

/// One segment that has been completed.
struct Segment {
    index: u64,
    /// `None` when the segment holds a lost sample.
    contact: Option<[Contact; 4]>,
    /// `None` when the segment is not used.
    usable: Option<Usable>,
}

/// Turns samples into one [`Metrics`] a second.
pub struct Analyzer {
    config: Config,
    fft: SegmentFft,
    app: AppStyle,
    chains: [Chain; 4],
    /// Whether each channel's chain is to be set to its next sample.
    reset: [bool; 4],
    /// The index of the first sample of second 1.
    origin: u64,
    /// The index of the next sample: every index from `origin` up to it has
    /// been given or skipped as lost.
    next: u64,
    /// The largest index skipped as lost.
    last_lost: Option<u64>,
    /// The last samples given, at most one segment of them: each row as it
    /// came and after the filters.
    recent: VecDeque<([f64; 4], [f64; 4])>,
    /// The last samples given since the last lost one, as they came: at
    /// most one window of the app-style values.
    app_rows: VecDeque<[f64; 4]>,
    /// The last segments, oldest first.
    segments: VecDeque<Segment>,
    /// The indices and muscle level of each second collected while the
    /// baseline is open.
    baseline_values: Vec<Indices>,
    baseline: Option<Baseline>,
    /// Whether the second being made is still part of the baseline.
    baseline_open: bool,
    focus_latch: Latch,
    calm_latch: Latch,
    /// A chunk whose rows wait for the next call (see
    /// [`Analyzer::push_chunk`]). Its first row has index `next`.
    held: Option<Held>,
}

/// A chunk of which it is not yet known how many samples were lost among
/// its rows.
struct Held {
    /// The rows, or none when they are already known to be unusable and
    /// have been counted as lost.
    rows: Vec<[f64; 4]>,
    /// The most samples that can have been lost among or after the rows.
    max_inside: u64,
}

impl Analyzer {
    /// An analyzer at the start of a stream: the next sample is index 0.
    /// It is [`Analyzer::starting_at`] index 0.
    pub fn new(config: Config) -> Analyzer {
        Analyzer::starting_at(config, 0)
    }

    /// An analyzer that starts part-way through a stream: the next sample
    /// is index `first_sample`. Second 1 is the 250 indices from there, and
    /// the baseline is counted in those seconds. Indices below
    /// `first_sample` are refused as out of order.
    ///
    /// With chunks, `first_sample` is the index at which the first chunk
    /// given begins. If that chunk says samples were lost, it does not say
    /// whether they came before its first row or among its rows; the next
    /// call settles it (see [`Analyzer::push_chunk`]).
    pub fn starting_at(config: Config, first_sample: u64) -> Analyzer {
        let chains = std::array::from_fn(|_| Chain::eeg(config.mains));
        Analyzer {
            config,
            fft: SegmentFft::new(),
            app: AppStyle::new(),
            chains,
            reset: [true; 4],
            origin: first_sample,
            next: first_sample,
            last_lost: None,
            recent: VecDeque::with_capacity(SEGMENT_SAMPLES),
            app_rows: VecDeque::with_capacity(WINDOW_SAMPLES),
            segments: VecDeque::with_capacity(KEPT_SEGMENTS + 1),
            baseline_values: Vec::new(),
            baseline: None,
            baseline_open: true,
            focus_latch: Latch::default(),
            calm_latch: Latch::default(),
            held: None,
        }
    }

    /// Takes `rows`, consecutive samples in microvolts of which the first
    /// has index `first_sample`, and returns the lines of the seconds they
    /// complete. The indices between the end of the last call and
    /// `first_sample` were lost; they count as lost also when `rows` is
    /// empty. Rows held from a chunk ([`Analyzer::push_chunk`]) are settled
    /// first: taken if `first_sample` is the index after them, counted as
    /// lost if it is later.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::OutOfOrder`] if `first_sample` is below the index
    /// the analyzer has reached, and [`AnalysisError::GapTooLong`] if it is
    /// more than [`MAX_LOST_SAMPLES`] above it. Nothing has changed after
    /// either.
    pub fn push(
        &mut self,
        first_sample: u64,
        rows: &[[f64; 4]],
    ) -> Result<Vec<Metrics>, AnalysisError> {
        let lost = self.lost_before(first_sample)?;
        check_run(lost)?;
        let mut lines = Vec::new();
        self.settle(lost == 0, &mut lines);
        self.skip_to(first_sample, &mut lines);
        self.take(rows, &mut lines);
        Ok(lines)
    }

    /// Takes one chunk, as [`crate::chunk::Chunker`] makes them.
    ///
    /// A chunk's `first_sample` is the index of its first row, and its
    /// `lost` counts the samples lost since the chunk before it: those
    /// between that chunk's last row and this one's first, and those among
    /// this one's rows. It does not say where they were. The analyzer knows
    /// how many indices lie between the end of the last call and
    /// `first_sample`; any of `lost` beyond that number were lost among the
    /// rows. Then the whole chunk counts as lost, its rows and the samples
    /// lost among them, because the rows cannot be placed. A chunk with no
    /// loss among its rows is [`Analyzer::push`] of its rows.
    ///
    /// That count is exact when the analyzer has been given every chunk
    /// from index 0. On an analyzer that starts part-way
    /// ([`Analyzer::starting_at`] above 0), the first chunk's `lost` may be
    /// samples from before the start, so it is not known whether any were
    /// lost among its rows. Such a chunk is held back: it gives no line,
    /// and the index at which the next call begins settles it. If that is
    /// the index after the held rows, nothing was lost among them and they
    /// are taken first; if it is later, they count as lost. When the next
    /// chunk reports losses of its own that cannot be told apart from the
    /// held chunk's, it is held or counted as lost in the same way. Rows
    /// still held when the stream ends are not used. In no case does the
    /// analyzer move past the index at which a following chunk begins.
    ///
    /// # Errors
    ///
    /// As [`Analyzer::push`]; [`AnalysisError::GapTooLong`] also when the
    /// chunk says more than [`MAX_LOST_SAMPLES`] were lost.
    pub fn push_chunk(&mut self, chunk: &Chunk) -> Result<Vec<Metrics>, AnalysisError> {
        let gap = self.lost_before(chunk.first_sample)?;
        check_run(gap)?;
        check_run(chunk.lost)?;
        // The fewest and the most samples that were lost among the rows.
        let (fewest, most) = match &self.held {
            // The held chunk ends where this one begins: none of this
            // chunk's losses came before its first row.
            Some(_) if gap == 0 => (chunk.lost, chunk.lost),
            // The gap is shared between the held chunk, which lost at most
            // `max_inside`, and the losses before this chunk's first row.
            Some(held) => (
                chunk.lost - gap.min(chunk.lost),
                chunk
                    .lost
                    .saturating_sub(gap.saturating_sub(held.max_inside)),
            ),
            // The first input of a late start: the losses may be from
            // before the start.
            None if self.origin > 0 && self.next == self.origin => {
                (0, chunk.lost.saturating_sub(gap))
            }
            None => {
                let inside = chunk.lost.saturating_sub(gap);
                (inside, inside)
            }
        };
        let mut lines = Vec::new();
        self.settle(gap == 0, &mut lines);
        if most == 0 {
            self.skip_to(chunk.first_sample, &mut lines);
            self.take(&chunk.data, &mut lines);
        } else if fewest == 0 {
            self.skip_to(chunk.first_sample, &mut lines);
            self.held = Some(Held {
                rows: chunk.data.clone(),
                max_inside: most,
            });
        } else {
            let end = chunk
                .first_sample
                .saturating_add(chunk.data.len() as u64)
                .saturating_add(fewest);
            self.skip_to(end, &mut lines);
            if most > fewest {
                self.held = Some(Held {
                    rows: Vec::new(),
                    max_inside: most - fewest,
                });
            }
        }
        Ok(lines)
    }

    /// Takes a whole recording: the runs of its rows between its lost runs,
    /// each with [`Analyzer::push`]. Samples lost after the last row are not
    /// counted, as the end of a stream is not.
    ///
    /// # Errors
    ///
    /// As [`Analyzer::push`]. A recording counts its samples from index 0,
    /// so it is out of order for an analyzer that has already been given
    /// samples or that starts at a later index; so is one whose lost runs
    /// are not in order.
    /// The runs before the one that was refused have been taken.
    pub fn push_recording(&mut self, recording: &Recording) -> Result<Vec<Metrics>, AnalysisError> {
        let mut lines = Vec::new();
        let mut rows = recording.data.as_slice();
        // The sample index of `rows[0]`.
        let mut index = 0u64;
        for &(at, count) in &recording.lost_runs {
            let before = usize::try_from(at.saturating_sub(index))
                .unwrap_or(usize::MAX)
                .min(rows.len());
            let (run, rest) = rows.split_at(before);
            if !run.is_empty() {
                lines.extend(self.push(index, run)?);
            }
            rows = rest;
            index = at.max(index).saturating_add(count);
        }
        if !rows.is_empty() {
            lines.extend(self.push(index, rows)?);
        }
        Ok(lines)
    }

    /// The number of rows of a chunk that are held back and wait for the
    /// next call to settle them (see [`Analyzer::push_chunk`]); 0 when none
    /// is held. Rows still held when the stream ends were not used.
    pub fn held_rows(&self) -> usize {
        self.held.as_ref().map_or(0, |held| held.rows.len())
    }

    /// The number of indices between the end of what has been given, held
    /// rows included, and `first_sample`.
    fn lost_before(&self, first_sample: u64) -> Result<u64, AnalysisError> {
        let held = self.held.as_ref().map_or(0, |h| h.rows.len() as u64);
        let expected = self.next.saturating_add(held);
        first_sample
            .checked_sub(expected)
            .ok_or(AnalysisError::OutOfOrder {
                expected,
                got: first_sample,
            })
    }

    /// Ends the wait of a held chunk: its rows are taken when `whole`, and
    /// otherwise left for the caller to skip as lost.
    fn settle(&mut self, whole: bool, lines: &mut Vec<Metrics>) {
        if let Some(held) = self.held.take() {
            if whole {
                self.take(&held.rows, lines);
            }
        }
    }

    /// Takes consecutive rows from the next index on, adding the lines of
    /// the seconds they complete.
    fn take(&mut self, rows: &[[f64; 4]], lines: &mut Vec<Metrics>) {
        for row in rows {
            self.sample(row);
            if (self.next - self.origin).is_multiple_of(SECOND) {
                lines.push(self.second());
            }
        }
    }

    /// Counts the indices from the next one up to `end` as lost, adding the
    /// lines of the seconds that completes.
    fn skip_to(&mut self, end: u64, lines: &mut Vec<Metrics>) {
        if end <= self.next {
            return;
        }
        self.reset = [true; 4];
        self.recent.clear();
        self.app_rows.clear();
        while self.next < end {
            let second = (self.next - self.origin) / SECOND;
            let boundary = self
                .origin
                .saturating_add((second + 1).saturating_mul(SECOND));
            let to = end.min(boundary);
            self.last_lost = Some(to - 1);
            self.next = to;
            if to == boundary {
                lines.push(self.second());
            }
        }
    }

    /// Filters one row and keeps it.
    fn sample(&mut self, row: &[f64; 4]) {
        let mut filtered = [f64::NAN; 4];
        for c in 0..4 {
            // A sample that is not finite would stay in the state of the
            // filter for good. It is not given to the filter, and the filter
            // starts again from the next sample, as after a gap.
            if !row[c].is_finite() {
                self.reset[c] = true;
                continue;
            }
            if self.reset[c] {
                self.chains[c].reset_to(row[c]);
                self.reset[c] = false;
            }
            filtered[c] = self.chains[c].step(row[c]);
            // Finite samples large enough to overflow in the filter.
            if !filtered[c].is_finite() {
                self.reset[c] = true;
            }
        }
        if self.recent.len() == SEGMENT_SAMPLES {
            self.recent.pop_front();
        }
        self.recent.push_back((*row, filtered));
        if self.app_rows.len() == WINDOW_SAMPLES {
            self.app_rows.pop_front();
        }
        self.app_rows.push_back(*row);
        self.next += 1;
    }

    /// The segment that ends at the next index. Called only when at least
    /// one segment of indices has passed.
    fn segment(&self, index: u64) -> Segment {
        let lost = self
            .last_lost
            .is_some_and(|l| l >= self.origin + index * SECOND);
        if lost || self.recent.len() < SEGMENT_SAMPLES {
            return Segment {
                index,
                contact: None,
                usable: None,
            };
        }
        let channel = |c: usize, filtered: bool| -> Vec<f64> {
            self.recent
                .iter()
                .map(|(raw, f)| if filtered { f[c] } else { raw[c] })
                .collect()
        };
        let raw: [Vec<f64>; 4] = std::array::from_fn(|c| channel(c, false));
        let filtered: [Vec<f64>; 4] = std::array::from_fn(|c| channel(c, true));
        let contact: [Contact; 4] = std::array::from_fn(|c| {
            let features = contact_features(&raw[c], &filtered[c], self.config.mains, &self.fft);
            classify(&features, &self.config.thresholds)
        });

        let central_signals: [Vec<f64>; 2] =
            std::array::from_fn(|d| self.recent.iter().map(|(_, f)| central(f)[d]).collect());
        let reference_signals: [Vec<f64>; 4] = std::array::from_fn(|d| {
            self.recent
                .iter()
                .map(|(_, f)| average_reference(f)[d])
                .collect()
        });
        // `f64::max` passes over a NaN, so the samples are checked on their
        // own: a segment with a sample that is not finite is not used.
        let finite = raw
            .iter()
            .chain(&filtered)
            .all(|signal| signal.iter().all(|v| v.is_finite()));
        let peak = central_signals
            .iter()
            .chain(&reference_signals)
            .flat_map(|signal| signal.iter())
            .fold(0.0_f64, |peak, v| peak.max(v.abs()));
        let usable = finite && segment_usable(&contact, peak, &self.config.thresholds);

        let bands = |signal: &Vec<f64>| band_power(&self.fft.coefficients(signal));
        Segment {
            index,
            contact: Some(contact),
            usable: usable.then(|| {
                let central: [Vec<_>; 2] =
                    std::array::from_fn(|d| self.fft.coefficients(&central_signals[d]));
                let coefficients: SegmentCoefficients =
                    std::array::from_fn(|c| self.fft.coefficients(&filtered[c]));
                Usable {
                    power: BandPower {
                        average_reference: std::array::from_fn(|d| bands(&reference_signals[d])),
                        central: std::array::from_fn(|d| band_power(&central[d])),
                    },
                    index: std::array::from_fn(|d| index_bands(&central[d])),
                    areas: area_segment(AreaWeights::shipped(), &coefficients),
                    coefficients,
                }
            }),
        }
    }

    /// The mean band powers of the usable segments from `first` on, with
    /// the values of the five areas over the same segments, the two indices
    /// and the muscle level, when there are enough of them and the three
    /// have values.
    fn reading(&self, first: u64) -> (usize, Option<(BandPower, AreaValues, Indices)>) {
        let usable: Vec<&Usable> = self
            .segments
            .iter()
            .filter(|s| s.index >= first)
            .filter_map(|s| s.usable.as_ref())
            .collect();
        let count = usable.len();
        if count < MIN_USABLE_SEGMENTS {
            return (count, None);
        }
        let mean = |signal: &dyn Fn(&BandPower) -> Bands| -> Option<Bands> {
            let each: Vec<Bands> = usable.iter().map(|u| signal(&u.power)).collect();
            mean_bands(&each)
        };
        let index = |d: usize| -> Option<IndexBands> {
            let each: Vec<IndexBands> = usable.iter().map(|u| u.index[d]).collect();
            mean_index_bands(&each)
        };
        let reading = (|| {
            let power = BandPower {
                average_reference: [
                    mean(&|p| p.average_reference[0])?,
                    mean(&|p| p.average_reference[1])?,
                    mean(&|p| p.average_reference[2])?,
                    mean(&|p| p.average_reference[3])?,
                ],
                central: [mean(&|p| p.central[0])?, mean(&|p| p.central[1])?],
            };
            let indices = central_indices(&index(0)?, &index(1)?)?;
            let each: Vec<AreaSegment> = usable.iter().map(|u| u.areas).collect();
            // Rounded once, here. Values that are not all finite cannot be
            // written, and then the second has no reading.
            let areas = area_values(&each)?.rounded()?;
            Some((power, areas, indices))
        })();
        (count, reading)
    }

    /// The baseline of the seconds collected so far, when enough of them
    /// pass the muscle gate and both indices have statistics.
    ///
    /// The gate is set from the collected seconds themselves: those whose
    /// muscle level is above the median level of all of them by more than
    /// `ln(muscle_factor)` are left out. [`baseline_stats`] asks for
    /// [`super::index::MIN_BASELINE_VALUES`] values whatever
    /// `min_baseline_values` says.
    fn close_baseline(&self) -> Option<Baseline> {
        let levels: Vec<f64> = self.baseline_values.iter().map(|v| v.muscle).collect();
        let muscle_median = median(&levels)?;
        let limit = muscle_median + self.config.numbers.muscle_factor.ln();
        let kept: Vec<&Indices> = self
            .baseline_values
            .iter()
            .filter(|v| v.muscle <= limit)
            .collect();
        if kept.len() < self.config.numbers.min_baseline_values {
            return None;
        }
        let focus: Vec<f64> = kept.iter().map(|v| v.focus).collect();
        let calm: Vec<f64> = kept.iter().map(|v| v.calm).collect();
        Some(Baseline {
            focus: baseline_stats(&focus)?,
            calm: baseline_stats(&calm)?,
            muscle_median,
        })
    }

    /// The line of the second that ends at the next index.
    fn second(&mut self) -> Metrics {
        let n = (self.next - self.origin) / SECOND;
        if n >= 2 {
            let segment = self.segment(n - 2);
            self.segments.push_back(segment);
            while self.segments.len() > KEPT_SEGMENTS {
                self.segments.pop_front();
            }
        }
        let contact = self.segments.back().and_then(|s| s.contact);
        let (count, reading) = self.reading(n.saturating_sub(WINDOW_SEGMENTS + 1));
        let (band_power, areas, indices) = match reading {
            Some((power, areas, indices)) => (Some(power), Some(areas), Some(indices)),
            None => (None, None, None),
        };

        let in_baseline = self.baseline_open;
        // The baseline, in the line of the second at which it closes.
        let mut closed = None;
        let (mut focus_z, mut calm_z, mut state) = (None, None, None);
        if in_baseline {
            self.baseline_values.extend(indices);
            if n >= u64::from(self.config.baseline_seconds) {
                closed = self.close_baseline();
                if closed.is_some() {
                    self.baseline.clone_from(&closed);
                    self.baseline_open = false;
                    self.baseline_values = Vec::new();
                }
            }
        } else if let Some(baseline) = &self.baseline {
            // The muscle gate: a second above the limit has no z.
            let limit = baseline.muscle_median + self.config.numbers.muscle_factor.ln();
            let tested = indices.filter(|v| v.muscle <= limit);
            focus_z = tested.map(|v| baseline.focus.z(v.focus));
            calm_z = tested.map(|v| baseline.calm.z(v.calm));
            self.focus_latch = step_latch(self.focus_latch, focus_z, &self.config.numbers);
            self.calm_latch = step_latch(self.calm_latch, calm_z, &self.config.numbers);
            state = state_for(
                self.config.kind,
                focus_z.is_some(),
                self.focus_latch.on,
                self.calm_latch.on,
            );
        }

        let links = if n >= LINK_WINDOW_S && n.is_multiple_of(LINK_STEP_S) {
            let coefficients: Vec<SegmentCoefficients> = self
                .segments
                .iter()
                .filter_map(|s| s.usable.as_ref().map(|u| u.coefficients.clone()))
                .collect();
            links(n, &coefficients, self.config.link_seed)
        } else {
            None
        };

        // The rows kept are consecutive and end at the next index, so a full
        // window of them is the last 10 seconds with nothing lost.
        let app = if self.app_rows.len() == WINDOW_SAMPLES {
            self.app.second(self.app_rows.make_contiguous())
        } else {
            None
        };
        let app_clean = app.is_some() && count as u64 == WINDOW_SEGMENTS;
        let app_state = match &app {
            _ if self.config.kind == SessionKind::RecordOnly => None,
            Some(values) if app_clean => state_for(
                self.config.kind,
                true,
                values.focus.is_some_and(|v| v >= FOCUS_LEVEL),
                values.calm.is_some_and(|v| v >= CALM_LEVEL),
            ),
            _ => Some(State::NoReading),
        };

        Metrics {
            second: n,
            usable_fraction: count as f64 / WINDOW_SEGMENTS as f64,
            contact,
            band_power,
            areas,
            app,
            app_clean,
            app_state,
            focus: indices.map(|v| v.focus),
            calm: indices.map(|v| v.calm),
            muscle: indices.map(|v| v.muscle),
            in_baseline,
            baseline: closed,
            focus_z,
            calm_z,
            state,
            links,
        }
    }
}

/// The middle value of `values`, or the mean of the two middle values of an
/// even count; `None` when there are none.
fn median(values: &[f64]) -> Option<f64> {
    let n = values.len();
    if n == 0 {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    Some(if n.is_multiple_of(2) {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    } else {
        sorted[n / 2]
    })
}
