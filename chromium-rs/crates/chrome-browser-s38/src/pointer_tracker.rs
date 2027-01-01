// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/pointer_tracker.{h,cc}`.

use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::geometry::{PointF, Vector2dF};
use ui_gfx_s2::geometry::rect_f::{bounding_rect, RectF};

// Minimum number of samples required to classify an area gesture.
const K_MIN_AREA_GESTURE_SAMPLES: usize = 4;
// At least one leading transit sample must precede an area gesture suffix.
const K_MIN_SAMPLES_WITH_INCOMING_PREFIX: usize = K_MIN_AREA_GESTURE_SAMPLES + 1;
// Maximum path/displacement ratio for a prefix to count as a straight approach.
const K_INCOMING_MAX_TORTUOSITY: f32 = 1.35;
// Minimum cosine (~60 deg) between a step and the initial approach vector
// before stopping prefix trimming at a sharp turn into the gesture.
const K_INCOMING_MIN_DIRECTION_COS: f32 = 0.5;
// Ignore tiny steps below this length when checking incoming direction changes.
const K_INCOMING_MIN_STEP_LENGTH_DIP: f32 = 4.0;
// Require this much accumulated approach displacement before enforcing turns.
const K_INCOMING_MIN_APPROACH_LENGTH_DIP: f32 = 10.0;
// Maximum step size treated as leading tremor/jitter before an incoming flick.
const K_INCOMING_JITTER_STEP_MAX_DIP: f32 = 3.0;
// Require the split point to stay outside this fraction of the suffix radius so
// parallel-axis scrubs do not lose their first forward pass.
const K_INCOMING_MIN_SPLIT_CENTROID_FRACTION: f32 = 0.7;
// Require trimmed suffixes to travel several radii so a plain flick with a
// single overshoot correction does not look like an area gesture.
const K_INCOMING_MIN_SUFFIX_PATH_RADIUS_RATIO: f32 = 4.0;

/// `PointerTracker::Config`.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// How far back samples are kept.
    pub history: TimeDelta,
    /// Hard cap on the number of samples kept.
    pub max_samples: usize,
    /// A move closer than this in time to the last kept sample is dropped, so
    /// that a 120 Hz pointer does not fill the history in two seconds. Presses
    /// are always kept.
    pub min_sample_interval: TimeDelta,
    /// Samples within this distance of a run's centroid belong to the run.
    pub dwell_radius_dip: f32,
    /// A run must last at least this long to count as a dwell.
    pub min_dwell_duration: TimeDelta,
    /// People often point just before they start speaking, so the turn's
    /// window starts this much before the turn.
    pub pre_turn_lookback: TimeDelta,
    /// A pointer that had not moved in this long when the turn's window opened
    /// is parked, not pointing.
    pub idle_limit: TimeDelta,
    /// The most locations `resolve_locations()` returns.
    pub max_results: usize,
    /// Time window around a spoken deictic word when `resolve_at()` resolves a
    /// target.
    pub word_window_before: TimeDelta,
    pub word_window_after: TimeDelta,
    /// Area-gesture detection thresholds within the spoken-word window.
    pub area_gesture_min_radius_dip: f32,
    pub area_gesture_max_radius_dip: f32,
    pub area_gesture_min_tortuosity: f32,
    pub incoming_min_speed_dip_per_sec: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            history: TimeDelta::from_secs(20),
            max_samples: 256,
            min_sample_interval: TimeDelta::from_millis(16),
            dwell_radius_dip: 12.0,
            min_dwell_duration: TimeDelta::from_millis(300),
            pre_turn_lookback: TimeDelta::from_secs(1),
            idle_limit: TimeDelta::from_secs(15),
            max_results: 1,
            word_window_before: TimeDelta::from_millis(500),
            word_window_after: TimeDelta::from_millis(150),
            area_gesture_min_radius_dip: 25.0,
            area_gesture_max_radius_dip: 300.0,
            area_gesture_min_tortuosity: 1.8,
            incoming_min_speed_dip_per_sec: 800.0,
        }
    }
}

/// `PointerTracker::Sample`: a recorded pointer position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Position in root-widget DIPs.
    pub point: PointF,
    /// When the pointer was there.
    pub time: TimeTicks,
    /// Whether the sample comes from a press (e.g. a mouse-down).
    pub is_press: bool,
}

/// `PointerTracker::Location`: a place the user pointed at, as resolved by
/// `resolve_locations()`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Location {
    /// Root-widget DIPs: for a dwell, the point of its last press if it has one,
    /// otherwise the centroid of its samples.
    pub point: PointF,
    /// When the pointer arrived there.
    pub time: TimeTicks,
    /// Whether it includes a press made during the turn's window.
    pub is_press: bool,
    /// False only for the fallback, the most recent sample.
    pub is_dwell: bool,
}

/// `PointerTracker::ResolvedTarget`: a pointer target resolved around a spoken
/// deictic word by `resolve_at()`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResolvedTarget {
    /// Root-widget DIPs: the press point if pressed in the window, otherwise
    /// the spatial centroid or interpolated position at `word_time`.
    pub point: PointF,
    /// Non-empty in root-widget DIPs when the user rapidly motioned (circled,
    /// waved, or scrubbed) around an area (`is_area == true`).
    pub area_bounds: RectF,
    pub is_press: bool,
    pub is_area: bool,
}

/// `PointerTracker`.
#[derive(Clone, Debug)]
pub struct PointerTracker {
    config: Config,
    samples: VecDeque<Sample>,
    location_override: Option<PointF>,
}

/// A maximal sequence of samples that stayed near the same spot.
#[derive(Clone, Copy, Debug)]
struct Run {
    /// When the pointer arrived, i.e. the time of the first sample.
    start: TimeTicks,
    /// The running mean of the run's samples.
    centroid: PointF,
    sample_count: usize,
    is_press: bool,
    /// The point of the run's last press, if `is_press`.
    press_point: PointF,
}

#[derive(Clone, Copy, Debug, Default)]
struct WindowStats {
    centroid: PointF,
    bounds: RectF,
    max_radius: f32,
    path_length: f32,
    net_displacement: f32,
    tortuosity: f32,
}

fn dot(a: Vector2dF, b: Vector2dF) -> f32 {
    a.x() * b.x() + a.y() * b.y()
}

/// Returns `seconds` as f32 from a `TimeDelta`, as `static_cast<float>(InSecondsF())`.
fn seconds_f32(delta: TimeDelta) -> f32 {
    delta.in_secs_f64() as f32
}

/// `a.time`-ordered lookup: the number of samples in `samples` with `time`
/// strictly before `time` (`std::ranges::lower_bound`).
fn lower_bound_index(samples: &VecDeque<Sample>, time: TimeTicks) -> usize {
    samples.partition_point(|s| s.time < time)
}

/// The number of samples in `samples` with `time` at or before `time`
/// (`std::ranges::upper_bound`).
fn upper_bound_index(samples: &VecDeque<Sample>, time: TimeTicks) -> usize {
    samples.partition_point(|s| s.time <= time)
}

/// `Run`-free helper: linearly interpolates between `a` and `b` at
/// `target_time`, returning `a.point` instead when `b.time - a.time >=
/// min_dwell_duration` because a gap that long means the pointer rested at `a`
/// before jumping to `b`.
fn interpolate_at(
    a: &Sample,
    b: &Sample,
    target_time: TimeTicks,
    min_dwell_duration: TimeDelta,
) -> PointF {
    if target_time >= b.time {
        return b.point;
    }
    if target_time <= a.time || b.time <= a.time || b.time - a.time >= min_dwell_duration {
        return a.point;
    }
    let fraction =
        ((target_time - a.time).in_micros() as f64 / (b.time - a.time).in_micros() as f64) as f32;
    let mut step = b.point - a.point;
    step.scale(fraction);
    a.point + step
}

/// Resolves a single point at `word_time` from `samples[begin..end]`. Snaps
/// forward to `after.point` if `before` is older than `word_time - idle_limit`
/// so a stale parked sample does not override fresh post-word samples.
fn interpolate_at_word_time(
    samples: &VecDeque<Sample>,
    begin: usize,
    end: usize,
    word_time: TimeTicks,
    idle_limit: TimeDelta,
    min_dwell_duration: TimeDelta,
) -> Option<PointF> {
    // The first sample after `word_time` in [begin, end).
    let after = upper_bound_index(samples, word_time).clamp(begin, end);
    if after == begin {
        return samples.get(begin).map(|s| s.point);
    }
    let before = samples.get(after - 1)?;
    if after == end {
        return Some(before.point);
    }
    let after_sample = samples.get(after)?;
    if before.time < word_time - idle_limit {
        return Some(after_sample.point);
    }
    Some(interpolate_at(
        before,
        after_sample,
        word_time,
        min_dwell_duration,
    ))
}

fn has_consecutive_gap_at_least(samples: &[Sample], min_dwell_duration: TimeDelta) -> bool {
    samples
        .windows(2)
        .any(|pair| pair[1].time - pair[0].time >= min_dwell_duration)
}

fn compute_window_stats(samples: &[Sample]) -> WindowStats {
    let (Some(first), Some(last)) = (samples.first(), samples.last()) else {
        return WindowStats::default();
    };
    let mut stats = WindowStats::default();
    let mut sum = PointF::default();
    let mut min_pt = first.point;
    let mut max_pt = first.point;
    for (i, sample) in samples.iter().enumerate() {
        let pt = sample.point;
        sum.offset(pt.x(), pt.y());
        min_pt.set_to_min(&pt);
        max_pt.set_to_max(&pt);
        if i > 0 {
            stats.path_length += (pt - samples[i - 1].point).length();
        }
    }
    let count = samples.len() as f32;
    stats.centroid = PointF::new(sum.x() / count, sum.y() / count);
    stats.bounds = bounding_rect(&min_pt, &max_pt);
    for sample in samples {
        stats.max_radius = stats
            .max_radius
            .max((sample.point - stats.centroid).length());
    }
    stats.net_displacement = (last.point - first.point).length();
    stats.tortuosity = stats.path_length / stats.net_displacement.max(1.0);
    stats
}

/// Drops a leading straight, high-speed incoming transit prefix when followed by
/// a local high-tortuosity gesture so the gesture's centroid stays centered on
/// the circled/scrubbed target. Returns the index of the first kept sample.
fn maybe_trim_incoming_transit(window: &[Sample], config: &Config) -> usize {
    if window.len() < K_MIN_SAMPLES_WITH_INCOMING_PREFIX {
        return 0;
    }
    // Skip leading rest gaps and micro-jitter before measuring incoming speed and
    // direction so a brief pause or tremor before a fast flick does not mask it.
    let mut transit_start = 0;
    while transit_start + K_MIN_SAMPLES_WITH_INCOMING_PREFIX <= window.len() {
        let step_dt = window[transit_start + 1].time - window[transit_start].time;
        let step_len = (window[transit_start + 1].point - window[transit_start].point).length();
        if step_dt < config.min_dwell_duration && step_len >= K_INCOMING_JITTER_STEP_MAX_DIP {
            break;
        }
        transit_start += 1;
    }

    let mut best_split = 0;
    let mut prefix_path_len = 0.0f32;
    for split in (transit_start + 1)..window.len() {
        if split + K_MIN_AREA_GESTURE_SAMPLES > window.len() {
            break;
        }
        let step: Vector2dF = window[split].point - window[split - 1].point;
        let step_len = step.length();
        prefix_path_len += step_len;

        // Stop extending the incoming prefix once the pointer turns away from the
        // initial approach direction into the target gesture.
        if split >= transit_start + 2 && step_len >= K_INCOMING_MIN_STEP_LENGTH_DIP {
            let approach: Vector2dF = window[split - 1].point - window[transit_start].point;
            let approach_len = approach.length();
            if approach_len >= K_INCOMING_MIN_APPROACH_LENGTH_DIP {
                let cos_angle = dot(step, approach) / (step_len * approach_len);
                if cos_angle < K_INCOMING_MIN_DIRECTION_COS {
                    break;
                }
            }
        }

        // Require the prefix `[transit_start, split]` to be a fast, roughly
        // straight incoming flick rather than part of a slow or curved gesture.
        let prefix_dt = seconds_f32(window[split].time - window[transit_start].time);
        if prefix_dt <= 0.0
            || (prefix_path_len / prefix_dt) <= config.incoming_min_speed_dip_per_sec
        {
            continue;
        }
        let prefix_vec: Vector2dF = window[split].point - window[transit_start].point;
        let prefix_disp = prefix_vec.length();
        let prefix_tortuosity = prefix_path_len / prefix_disp.max(1.0);
        if prefix_tortuosity >= K_INCOMING_MAX_TORTUOSITY {
            continue;
        }

        // Confirm the remaining suffix `[split, end)` forms a localized area
        // gesture (including enough path travel to exclude simple flick+overshoot)
        // and that `split` still approaches monotonically from outside its core.
        let suffix_stats = compute_window_stats(&window[split..]);
        let dist_from_start_to_target =
            (window[transit_start].point - suffix_stats.centroid).length();
        let split_to_centroid: Vector2dF = suffix_stats.centroid - window[split].point;
        let dist_from_split_to_target = split_to_centroid.length();
        if suffix_stats.tortuosity >= config.area_gesture_min_tortuosity
            && suffix_stats.max_radius >= config.area_gesture_min_radius_dip
            && suffix_stats.max_radius <= config.area_gesture_max_radius_dip
            && suffix_stats.path_length
                >= K_INCOMING_MIN_SUFFIX_PATH_RADIUS_RATIO * suffix_stats.max_radius
            && prefix_disp >= 2.0 * suffix_stats.max_radius
            && dist_from_start_to_target >= 2.0 * suffix_stats.max_radius
            && dot(prefix_vec, split_to_centroid) > 0.0
            && dist_from_split_to_target
                >= K_INCOMING_MIN_SPLIT_CENTROID_FRACTION * suffix_stats.max_radius
        {
            best_split = split;
        }
    }
    best_split
}

impl Default for PointerTracker {
    fn default() -> Self {
        Self::with_config(Config::default())
    }
}

impl PointerTracker {
    /// Uses the default `Config`.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_config(config: Config) -> Self {
        Self {
            config,
            samples: VecDeque::new(),
            location_override: None,
        }
    }

    /// Records that the pointer was at `point` at `time`. `is_press` marks a
    /// sample from a press (e.g. a mouse-down) rather than a move; a press is the
    /// strongest pointing gesture and always counts as a dwell (see
    /// `resolve_locations()`). A move to the same point as the last sample is
    /// ignored, since it is not movement: Aura synthesizes such moves when content
    /// changes under a still pointer. So is a move within `min_sample_interval`
    /// of the last kept sample. Samples are expected in roughly increasing time
    /// order; a sample earlier than the last is treated as if it had the last
    /// sample's time.
    pub fn record_sample(&mut self, time: TimeTicks, point: PointF, is_press: bool) {
        let mut time = time;
        if let Some(back) = self.samples.back() {
            time = time.max(back.time);
            if !is_press
                && (point == back.point || time - back.time < self.config.min_sample_interval)
            {
                return;
            }
        }
        self.samples.push_back(Sample {
            point,
            time,
            is_press,
        });
        self.prune(time);
    }

    /// Resolves where the user pointed during the turn that started at
    /// `turn_start`, as of `now`. Returns up to `Config::max_results` locations,
    /// most recent first.
    ///
    /// - Each run of samples that stayed within `dwell_radius_dip` of its centroid
    ///   for at least `min_dwell_duration` is a dwell. A run lasts from its first
    ///   sample until the first sample of the next run (or `now`), so a pointer
    ///   that stops moving is dwelling even though no samples arrive.
    /// - A press marks its run as a dwell regardless of duration. A press within
    ///   `dwell_radius_dip` of the current run joins it; one farther away starts
    ///   a run of its own.
    /// - Only the turn's window, which opens at `turn_start - pre_turn_lookback`,
    ///   counts. If the pointer had arrived at its position within `idle_limit`
    ///   when the window opened, that position starts the first run, but its
    ///   duration is measured from the window's start, and a press before the
    ///   window does not count.
    /// - If there is no dwell, the pointer is still moving, and the most recent
    ///   sample is returned as a single non-dwell location.
    /// - If the pointer was parked for longer than `idle_limit` when the window
    ///   opened and has not moved since, nothing is returned.
    ///
    /// Also drops samples older than `history` as of `now`, as `record_sample()`
    /// would.
    pub fn resolve_locations(&mut self, turn_start: TimeTicks, now: TimeTicks) -> Vec<Location> {
        // Samples older than `history` as of now are only still here because nothing
        // has been recorded since.
        self.prune(now);

        if let Some(point) = self.location_override {
            return vec![Location {
                point,
                time: now,
                is_press: true,
                is_dwell: true,
            }];
        }

        let mut results = Vec::new();
        let window_start = turn_start - self.config.pre_turn_lookback;

        // The first sample in the window, or the one before it if that is where the
        // pointer was when the window opened and it had arrived there within the
        // idle limit, so it was pointing rather than parked.
        let mut first = lower_bound_index(&self.samples, window_start);
        if first > 0 {
            if let Some(prev) = self.samples.get(first - 1) {
                if prev.time >= window_start - self.config.idle_limit {
                    first -= 1;
                }
            }
        }
        if first >= self.samples.len() {
            return results;
        }

        // Group the samples into runs. A sample joins the current run if it is
        // within the dwell radius of the run's centroid; a press also marks the run
        // as a press. Anything else starts a new run. A press before the window
        // (e.g. from an earlier turn) does not count.
        let mut runs: Vec<Run> = Vec::new();
        for sample in self.samples.range(first..) {
            let is_press = sample.is_press && sample.time >= window_start;
            let starts_new_run = match runs.last() {
                None => true,
                Some(run) => (sample.point - run.centroid).length() > self.config.dwell_radius_dip,
            };
            if starts_new_run {
                runs.push(Run {
                    start: sample.time,
                    centroid: sample.point,
                    sample_count: 0,
                    is_press: false,
                    press_point: PointF::default(),
                });
            }
            if let Some(run) = runs.last_mut() {
                run.sample_count += 1;
                let mut delta = sample.point - run.centroid;
                delta.scale(1.0 / run.sample_count as f32);
                run.centroid += delta;
                if is_press {
                    run.is_press = true;
                    run.press_point = sample.point;
                }
            }
        }

        // A run lasts until the next run starts, or until now for the last one, so a
        // pointer that stopped moving is dwelling even though no samples arrive.
        // Only the part of a run inside the window counts towards its duration.
        // Collect the dwells most recent first. A press is the user's own choice of
        // point, so it stands in for the centroid.
        for i in (0..runs.len()).rev() {
            let run = runs[i];
            let end = match runs.get(i + 1) {
                Some(next) => next.start,
                None => now,
            };
            let duration = end - run.start.max(window_start);
            if !run.is_press && duration < self.config.min_dwell_duration {
                continue;
            }
            results.push(Location {
                point: if run.is_press {
                    run.press_point
                } else {
                    run.centroid
                },
                time: run.start,
                is_press: run.is_press,
                is_dwell: true,
            });
            if results.len() >= self.config.max_results {
                break;
            }
        }

        // No dwell means not even the last run lasted the minimum duration, so the
        // pointer is still moving and the user is most likely pointing at wherever
        // it is now. (A press would have made its run a dwell, so this is not one.)
        if results.is_empty() {
            if let Some(latest) = self.samples.back() {
                results.push(Location {
                    point: latest.point,
                    time: latest.time,
                    is_press: false,
                    is_dwell: false,
                });
            }
        }
        results
    }

    /// Resolves where the user was pointing or gesturing within the spoken-word
    /// window around `word_time`, preferring presses, then area gestures
    /// (circles/waves/scrubs), then localized dwell centroids, and finally
    /// falling back to interpolation at `word_time`. Ignores samples older than
    /// `Config::history` as of `now` without mutating state. Returns `None` if
    /// all recorded samples are ignored, none exist at or before
    /// `word_time + Config::word_window_after`, or the pointer has been parked
    /// longer than `Config::idle_limit` as of `word_time`.
    pub fn resolve_at(&self, word_time: TimeTicks, now: TimeTicks) -> Option<ResolvedTarget> {
        if let Some(point) = self.location_override {
            return Some(ResolvedTarget {
                point,
                area_bounds: RectF::default(),
                is_press: true,
                is_area: false,
            });
        }

        let len = self.samples.len();
        let oldest_kept = now - self.config.history;
        let active_begin = lower_bound_index(&self.samples, oldest_kept);

        let window_start = word_time - self.config.word_window_before;
        let window_end = word_time + self.config.word_window_after;

        let upper_end = upper_bound_index(&self.samples, window_end)
            .max(active_begin)
            .min(len);
        if upper_end == active_begin {
            return None;
        }
        let latest_before_end = self.samples.get(upper_end - 1)?;
        if latest_before_end.time < word_time - self.config.idle_limit {
            return None;
        }

        let lower_start = lower_bound_index(&self.samples, window_start)
            .max(active_begin)
            .min(upper_end);
        let window: Vec<Sample> = self
            .samples
            .range(lower_start..upper_end)
            .copied()
            .collect();

        for sample in window.iter().rev() {
            if sample.is_press {
                return Some(ResolvedTarget {
                    point: sample.point,
                    area_bounds: RectF::default(),
                    is_press: true,
                    is_area: false,
                });
            }
        }

        if window.len() >= 2 {
            let start_index = maybe_trim_incoming_transit(&window, &self.config);
            let kept: &[Sample] = window.get(start_index..).unwrap_or(&[]);
            let stats = compute_window_stats(kept);
            if kept.len() >= K_MIN_AREA_GESTURE_SAMPLES
                && stats.tortuosity >= self.config.area_gesture_min_tortuosity
                && stats.max_radius >= self.config.area_gesture_min_radius_dip
                && stats.max_radius <= self.config.area_gesture_max_radius_dip
            {
                let mut area_bounds = stats.bounds;
                area_bounds.set_width(area_bounds.width().max(1.0));
                area_bounds.set_height(area_bounds.height().max(1.0));
                return Some(ResolvedTarget {
                    point: stats.centroid,
                    area_bounds,
                    is_press: false,
                    is_area: true,
                });
            }
            if let (Some(front), Some(back)) = (kept.first(), kept.last()) {
                if kept.len() >= 2
                    && front.time <= word_time
                    && word_time <= back.time
                    && !has_consecutive_gap_at_least(kept, self.config.min_dwell_duration)
                    && stats.max_radius <= self.config.dwell_radius_dip
                {
                    return Some(ResolvedTarget {
                        point: stats.centroid,
                        area_bounds: RectF::default(),
                        is_press: false,
                        is_area: false,
                    });
                }
            }
        }

        let point = interpolate_at_word_time(
            &self.samples,
            active_begin,
            len,
            word_time,
            self.config.idle_limit,
            self.config.min_dwell_duration,
        )?;
        Some(ResolvedTarget {
            point,
            area_bounds: RectF::default(),
            is_press: false,
            is_area: false,
        })
    }

    /// Forgets all samples.
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Makes `resolve_locations()` answer with a press at `point` and `resolve_at()`
    /// answer with `point`, whatever is recorded and whenever the turn started,
    /// until this is called with `None`. For evals, which simulate where the user
    /// points: the machine's own pointer would otherwise compete with theirs.
    pub fn set_location_override(&mut self, point: Option<PointF>) {
        self.location_override = point;
    }

    pub fn sample_count_for_testing(&self) -> usize {
        self.samples.len()
    }

    /// Drops samples older than `history` as of `now`, and over `max_samples`.
    fn prune(&mut self, now: TimeTicks) {
        let oldest_allowed = now - self.config.history;
        while self
            .samples
            .front()
            .is_some_and(|s| s.time < oldest_allowed)
        {
            self.samples.pop_front();
        }
        while self.samples.len() > self.config.max_samples {
            self.samples.pop_front();
        }
    }
}
