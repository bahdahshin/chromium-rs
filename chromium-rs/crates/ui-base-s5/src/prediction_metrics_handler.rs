// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::PredictionMetricsHandler`: compares predicted input events with the
//! real ones and records the over/under prediction and jitter metrics.
//!
//! The histograms are passed in as a `Histograms`, which stands in for the
//! `UMA` histograms of the C++.

use std::collections::VecDeque;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeTicks;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::{dot_product, scale_vector2d_uniform, Vector2dF};

/// A real or predicted event: a position with its timestamp and frame time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EventData {
    pos: PointF,
    time_stamp: TimeTicks,
    frame_time: TimeTicks,
}

/// The histogram of the metrics is `Histogram::FactoryGet(name, 1, 1000, 50)`.
const HISTOGRAM_MINIMUM: i64 = 1;
const HISTOGRAM_MAXIMUM: i64 = 1000;
const HISTOGRAM_BUCKET_COUNT: usize = 50;
/// `HistogramBase::kSampleType_MAX`. The last bucket is the overflow bucket.
const SAMPLE_TYPE_MAX: i64 = i32::MAX as i64;

/// The start of each bucket, as `Histogram::InitializeBucketRanges` computes
/// them. Bucket 0 starts at 0, and the entry after the last bucket is
/// `SAMPLE_TYPE_MAX`.
fn bucket_ranges() -> Vec<i64> {
    let bucket_count = HISTOGRAM_BUCKET_COUNT;
    let mut ranges = vec![0_i64; bucket_count + 1];
    let log_max = (HISTOGRAM_MAXIMUM as f64).ln();
    let mut current = HISTOGRAM_MINIMUM;
    if let Some(start) = ranges.get_mut(1) {
        *start = current;
    }
    let mut index = 1;
    loop {
        index += 1;
        if bucket_count <= index {
            break;
        }
        let log_current = (current as f64).ln();
        // The count'th root of the range that is left.
        let log_ratio = (log_max - log_current) / ((bucket_count - index) as f64);
        let log_next = log_current + log_ratio;
        let next = log_next.exp().round() as i64;
        // A narrow bucket is used where the exponential growth is too small.
        current = if next > current { next } else { current + 1 };
        if let Some(start) = ranges.get_mut(index) {
            *start = current;
        }
    }
    if let Some(end) = ranges.get_mut(bucket_count) {
        *end = SAMPLE_TYPE_MAX;
    }
    ranges
}

/// The start of the bucket that `sample` falls into. A histogram reports the
/// start of a bucket for each sample, as `HistogramTester` does.
fn bucket_start(ranges: &[i64], sample: i64) -> i64 {
    let value = sample.clamp(0, SAMPLE_TYPE_MAX - 1);
    let bucket_count = ranges.len().saturating_sub(1);
    let index = ranges[..bucket_count]
        .partition_point(|&start| start <= value)
        .saturating_sub(1);
    ranges.get(index).copied().unwrap_or(0)
}

/// Returns `v` as the difference `a - b`, in float, as `PointF - PointF` does.
fn point_diff(a: PointF, b: PointF) -> Vector2dF {
    Vector2dF::new(a.x() - b.x(), a.y() - b.y())
}

/// `PointF + Vector2dF`, in float.
fn point_add(p: PointF, v: Vector2dF) -> PointF {
    PointF::new(p.x() + v.x(), p.y() + v.y())
}

/// The position of an event: with `scrolling`, only the y coordinate is kept.
fn event_pos(pos: PointF, scrolling: bool) -> PointF {
    if scrolling {
        PointF::new(0.0, pos.y())
    } else {
        pos
    }
}

/// `PredictionMetricsHandler`.
pub struct PredictionMetricsHandler {
    events_queue: VecDeque<EventData>,
    predicted_events_queue: VecDeque<EventData>,
    interpolated: PointF,
    frame_interpolated: PointF,
    last_interpolated: PointF,
    last_frame_interpolated: PointF,
    last_predicted: Option<PointF>,
    next_real: PointF,
    next_real_point_after_frame: PointF,
    histogram_name: String,
    report_score_metrics: bool,
    histograms: Histograms,
    bucket_ranges: Vec<i64>,
}

impl PredictionMetricsHandler {
    /// `histogram_name` is the start of the names of the metrics. The score
    /// metrics are recorded only if `report_score_metrics` is true.
    pub fn new(histogram_name: &str, report_score_metrics: bool, histograms: Histograms) -> Self {
        Self {
            events_queue: VecDeque::new(),
            predicted_events_queue: VecDeque::new(),
            interpolated: PointF::new(0.0, 0.0),
            frame_interpolated: PointF::new(0.0, 0.0),
            last_interpolated: PointF::new(0.0, 0.0),
            last_frame_interpolated: PointF::new(0.0, 0.0),
            last_predicted: None,
            next_real: PointF::new(0.0, 0.0),
            next_real_point_after_frame: PointF::new(0.0, 0.0),
            histogram_name: histogram_name.to_owned(),
            report_score_metrics,
            histograms,
            bucket_ranges: bucket_ranges(),
        }
    }

    /// Buffers a real event. An event that is not later than the last one is
    /// skipped, as delegated ink trails may submit points again.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if such an event is not in the queue, as the
    /// C++ DCHECK does.
    pub fn add_real_event(
        &mut self,
        pos: PointF,
        time_stamp: TimeTicks,
        frame_time: TimeTicks,
        scrolling: bool,
    ) {
        if let Some(back) = self.events_queue.back() {
            if time_stamp <= back.time_stamp {
                let Some(front) = self.events_queue.front() else {
                    return;
                };
                // Points older than the front of the queue are not needed.
                if time_stamp < front.time_stamp {
                    return;
                }
                let event_exists = self.events_queue.iter().any(|e| e.time_stamp == time_stamp);
                debug_assert!(event_exists, "the event of the real event must be queued");
                return;
            }
        }
        self.events_queue.push_back(EventData {
            pos: event_pos(pos, scrolling),
            time_stamp,
            frame_time,
        });
    }

    /// Buffers a predicted event. Nothing is buffered before the first real
    /// event, or before the first real event's timestamp.
    pub fn add_predicted_event(
        &mut self,
        pos: PointF,
        time_stamp: TimeTicks,
        frame_time: TimeTicks,
        scrolling: bool,
    ) {
        let Some(front) = self.events_queue.front() else {
            return;
        };
        if time_stamp < front.time_stamp {
            return;
        }
        let needs_sorting = self
            .predicted_events_queue
            .back()
            .is_some_and(|back| time_stamp < back.time_stamp);
        self.predicted_events_queue.push_back(EventData {
            pos: event_pos(pos, scrolling),
            time_stamp,
            frame_time,
        });
        if needs_sorting {
            // A stable sort keeps the order of equal timestamps.
            self.predicted_events_queue
                .make_contiguous()
                .sort_by_key(|a| a.time_stamp);
        }
    }

    /// Computes the metrics of the predicted events that the real events cover.
    pub fn evaluate_prediction(&mut self) {
        while let Some(predicted) = self.predicted_events_queue.front().copied() {
            // Not enough events to compute the metrics yet.
            let Some(last_real) = self.events_queue.back().copied() else {
                return;
            };
            if self.events_queue.len() < 2
                || last_real.time_stamp <= predicted.time_stamp
                || last_real.time_stamp <= predicted.frame_time
            {
                return;
            }
            self.compute_metrics();
            self.last_predicted = Some(predicted.pos);
            self.last_interpolated = self.interpolated;
            self.last_frame_interpolated = self.frame_interpolated;
            self.predicted_events_queue.pop_front();
        }
    }

    /// Clears all the buffers.
    pub fn reset(&mut self) {
        self.events_queue.clear();
        self.predicted_events_queue.clear();
        self.last_predicted = None;
    }

    /// Returns the index of the last real event whose timestamp is not later
    /// than `timestamp`, or -1 if there is none. The interpolated position is
    /// returned only when there is one.
    fn get_interpolated_event_for_predicted_event(
        &self,
        interpolation_timestamp: TimeTicks,
    ) -> (i64, Option<PointF>) {
        let mut idx = 0;
        while let Some(event) = self.events_queue.get(idx) {
            if interpolation_timestamp < event.time_stamp {
                break;
            }
            idx += 1;
        }
        if idx == 0 || idx == self.events_queue.len() {
            return (-1, None);
        }
        let (Some(prev), Some(next)) = (self.events_queue.get(idx - 1), self.events_queue.get(idx))
        else {
            return (-1, None);
        };
        // The C++ divides two TimeDeltas as doubles, then converts to float.
        let alpha = ((interpolation_timestamp - prev.time_stamp).in_micros() as f64
            / (next.time_stamp - prev.time_stamp).in_micros() as f64) as f32;
        let interpolated = point_add(
            prev.pos,
            scale_vector2d_uniform(&point_diff(next.pos, prev.pos), alpha),
        );
        let index = i64::try_from(idx - 1).unwrap_or(-1);
        (index, Some(interpolated))
    }

    fn compute_metrics(&mut self) {
        let Some(predicted) = self.predicted_events_queue.front().copied() else {
            return;
        };
        // Interpolations at the predicted time and at the frame time.
        let (low_idx_interpolated, interpolated) =
            self.get_interpolated_event_for_predicted_event(predicted.time_stamp);
        if let Some(value) = interpolated {
            self.interpolated = value;
        }
        let (low_idx_frame_interpolated, frame_interpolated) =
            self.get_interpolated_event_for_predicted_event(predicted.frame_time);
        if let Some(value) = frame_interpolated {
            self.frame_interpolated = value;
        }
        // Both indices are at least -1, so `+ 1` is a valid index.
        if let Some(pos) = self.event_pos_at(low_idx_interpolated + 1) {
            self.next_real = pos;
        }
        if let Some(pos) = self.event_pos_at(low_idx_frame_interpolated + 1) {
            self.next_real_point_after_frame = pos;
        }
        let first_needed_event = low_idx_interpolated.min(low_idx_frame_interpolated);
        if first_needed_event == -1 {
            return;
        }
        // Clean the real events queue.
        for _ in 0..(first_needed_event - 1).max(0) {
            self.events_queue.pop_front();
        }

        if self.report_score_metrics {
            let score = self.compute_over_under_prediction_metric();
            if score >= 0.0 {
                self.record_score("OverPrediction", score);
            } else {
                self.record_score("UnderPrediction", -score);
            }
            self.record_score("PredictionScore", score.abs());

            let frame_score = self.compute_frame_over_under_prediction_metric();
            if frame_score >= 0.0 {
                self.record_score("FrameOverPrediction", frame_score);
            } else {
                self.record_score("FrameUnderPrediction", -frame_score);
            }
            self.record_score("FramePredictionScore", frame_score.abs());
        }

        // The jitter metrics need the last predicted point.
        if self.last_predicted.is_none() {
            return;
        }
        let jitter = self.compute_prediction_jitter_metric();
        self.record("PredictionJitter", jitter);
        let visual = self.compute_visual_jitter_metric();
        self.record("VisualJitter", visual);
    }

    /// The position of the real event at `idx`, if there is one.
    fn event_pos_at(&self, idx: i64) -> Option<PointF> {
        usize::try_from(idx)
            .ok()
            .and_then(|i| self.events_queue.get(i))
            .map(|e| e.pos)
    }

    /// Records `sample` in the histogram `name.suffix`. The sample is truncated
    /// toward zero as `Add(double)` does, and the start of its bucket is
    /// recorded.
    fn record(&self, suffix: &str, sample: f64) {
        let name = format!("{}.{}", self.histogram_name, suffix);
        let bucket = bucket_start(&self.bucket_ranges, sample as i64);
        self.histograms.record(&name, bucket);
    }

    /// Records a score metric, if the score metrics are reported.
    fn record_score(&self, suffix: &str, sample: f64) {
        if self.report_score_metrics {
            self.record(suffix, sample);
        }
    }

    fn compute_over_under_prediction_metric(&self) -> f64 {
        let Some(predicted) = self.predicted_events_queue.front() else {
            return 0.0;
        };
        let real_direction = point_diff(self.next_real, self.interpolated);
        let relative_direction = point_diff(predicted.pos, self.interpolated);
        signed_length(&real_direction, &relative_direction)
    }

    fn compute_frame_over_under_prediction_metric(&self) -> f64 {
        let Some(predicted) = self.predicted_events_queue.front() else {
            return 0.0;
        };
        let real_direction = point_diff(self.next_real_point_after_frame, self.frame_interpolated);
        let relative_direction = point_diff(predicted.pos, self.frame_interpolated);
        signed_length(&real_direction, &relative_direction)
    }

    fn compute_prediction_jitter_metric(&self) -> f64 {
        let Some(predicted) = self.predicted_events_queue.front() else {
            return 0.0;
        };
        let delta = point_diff(self.interpolated, predicted.pos);
        let last_delta = point_diff(
            self.last_interpolated,
            self.last_predicted.unwrap_or(predicted.pos),
        );
        f64::from((delta - last_delta).length())
    }

    fn compute_visual_jitter_metric(&self) -> f64 {
        let Some(predicted) = self.predicted_events_queue.front() else {
            return 0.0;
        };
        let delta = point_diff(self.frame_interpolated, predicted.pos);
        let last_delta = point_diff(
            self.last_frame_interpolated,
            self.last_predicted.unwrap_or(predicted.pos),
        );
        f64::from((delta - last_delta).length())
    }
}

/// The length of `relative`, negated if it points away from `real`.
fn signed_length(real: &Vector2dF, relative: &Vector2dF) -> f64 {
    let length = f64::from(relative.length());
    if dot_product(real, relative) >= 0.0 {
        length
    } else {
        -length
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    /// `PredictionUnittestHelpers::GetStaticTimeStampForTests()`: 123 seconds,
    /// so that no test time is near zero.
    fn static_time() -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_micros(123_000_000))
    }

    fn ms_ticks(value: i64) -> TimeTicks {
        static_time() + TimeDelta::from_millis(value)
    }

    fn point(x: f32, y: f32) -> PointF {
        PointF::new(x, y)
    }

    /// The buckets of a histogram as `(sample, count)`, as `GetAllSamples`.
    fn buckets(histograms: &Histograms, name: &str) -> Vec<(i64, usize)> {
        let mut result: Vec<(i64, usize)> = Vec::new();
        for sample in histograms.samples(name) {
            match result.iter_mut().find(|(value, _)| *value == sample) {
                Some((_, count)) => *count += 1,
                None => result.push((sample, 1)),
            }
        }
        result.sort_unstable();
        result
    }

    const HISTOGRAM_NAME: &str = "Event.InputEventPrediction.Scroll";

    /// The fixture of `PredictionMetricsHandlerTest`.
    struct Fixture {
        handler: PredictionMetricsHandler,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            let histograms = Histograms::default();
            Self {
                handler: PredictionMetricsHandler::new(HISTOGRAM_NAME, true, histograms.clone()),
                histograms,
            }
        }

        /// `Reset()` of the fixture: a new histogram tester, and a reset handler.
        fn reset(&mut self) {
            self.histograms = Histograms::default();
            self.handler =
                PredictionMetricsHandler::new(HISTOGRAM_NAME, true, self.histograms.clone());
            self.handler.reset();
        }

        fn interpolated(&self, timestamp: TimeTicks) -> (i64, Option<PointF>) {
            self.handler
                .get_interpolated_event_for_predicted_event(timestamp)
        }

        fn has_prediction_histograms(&self) -> bool {
            !self
                .histograms
                .samples(&format!("{HISTOGRAM_NAME}.VisualJitter"))
                .is_empty()
        }

        fn buckets(&self, suffix: &str) -> Vec<(i64, usize)> {
            buckets(&self.histograms, &format!("{HISTOGRAM_NAME}.{suffix}"))
        }

        fn histogram_size(&self, suffix: &str) -> usize {
            self.buckets(suffix).len()
        }
    }

    #[test]
    fn can_compute_metrics() {
        let mut f = Fixture::new();
        let start_time = static_time();
        let dt = TimeDelta::from_millis(8);

        // Need at least 2 real events to start computing metrics.
        f.handler
            .add_real_event(point(0.0, 0.0), start_time + dt.mul(3), start_time, false);
        f.handler
            .add_predicted_event(point(0.0, 0.0), start_time + dt.mul(3), start_time, false);
        f.handler.evaluate_prediction();
        assert!(!f.has_prediction_histograms());

        // Need at least a real event strictly after the second predicted event.
        f.reset();
        f.handler
            .add_real_event(point(0.0, 0.0), start_time, start_time, false);
        f.handler
            .add_real_event(point(0.0, 0.0), start_time + dt, start_time, false);
        f.handler
            .add_predicted_event(point(0.0, 0.0), start_time + dt.mul(2), start_time, false);
        f.handler
            .add_predicted_event(point(0.0, 0.0), start_time + dt.mul(3), start_time, false);
        f.handler.evaluate_prediction();
        assert!(!f.has_prediction_histograms());
        f.handler
            .add_real_event(point(0.0, 0.0), start_time + dt.mul(3), start_time, false);
        f.handler.evaluate_prediction();
        assert!(!f.has_prediction_histograms());
        f.handler.add_real_event(
            point(0.0, 0.0),
            start_time + TimeDelta::from_micros((dt.in_micros() as f64 * 3.1) as i64),
            start_time,
            false,
        );
        f.handler.evaluate_prediction();
        assert!(f.has_prediction_histograms());
    }

    #[test]
    fn interpolation() {
        let mut f = Fixture::new();
        let start_time = static_time();
        let dt = TimeDelta::from_millis(8);

        f.handler
            .add_real_event(point(2.0, 2.0), start_time + dt, start_time, false);
        f.handler
            .add_real_event(point(3.0, 3.0), start_time + dt.mul(2), start_time, false);
        f.handler
            .add_real_event(point(5.0, 5.0), start_time + dt.mul(3), start_time, false);
        f.handler
            .add_real_event(point(8.0, 8.0), start_time + dt.mul(4), start_time, false);

        let (index, interpolated) = f.interpolated(
            start_time + TimeDelta::from_micros((dt.in_micros() as f64 * 1.5) as i64),
        );
        assert_eq!(index, 0);
        assert_eq!(interpolated, Some(point(2.5, 2.5)));

        let (index, interpolated) = f.interpolated(
            start_time + TimeDelta::from_micros((dt.in_micros() as f64 * 3.5) as i64),
        );
        assert_eq!(index, 2);
        assert_eq!(interpolated, Some(point(6.5, 6.5)));

        // Before the first and after the last real event there is no point.
        assert_eq!(f.interpolated(start_time).0, -1);
        assert_eq!(f.interpolated(start_time + dt.mul(5)), (-1, None));
    }

    /// Adds the real and predicted events of the C++ `AddEvents` helper.
    fn add_events(handler: &mut PredictionMetricsHandler) {
        handler.add_real_event(point(1.0, 1.0), ms_ticks(8), ms_ticks(12), false); // R0
        handler.add_real_event(point(2.0, 2.0), ms_ticks(16), ms_ticks(20), false); // R1
        handler.add_real_event(point(4.0, 4.0), ms_ticks(24), ms_ticks(28), false); // R2
        handler.add_real_event(point(7.0, 7.0), ms_ticks(32), ms_ticks(36), false); // R3
        handler.add_real_event(point(5.0, 5.0), ms_ticks(40), ms_ticks(44), false); // R4
        handler.add_real_event(point(3.0, 3.0), ms_ticks(48), ms_ticks(54), false); // R5
        handler.add_predicted_event(point(1.0, 1.0), ms_ticks(10), ms_ticks(12), false);
        handler.add_predicted_event(point(3.5, 3.5), ms_ticks(18), ms_ticks(20), false);
        handler.add_predicted_event(point(5.0, 5.0), ms_ticks(26), ms_ticks(28), false);
        handler.add_predicted_event(point(7.0, 7.0), ms_ticks(34), ms_ticks(36), false);
        handler.add_predicted_event(point(3.0, 3.0), ms_ticks(42), ms_ticks(44), false);
    }

    #[test]
    fn prediction_metric() {
        let mut f = Fixture::new();
        add_events(&mut f.handler);
        f.handler.evaluate_prediction();

        assert_eq!(f.buckets("OverPrediction"), vec![(0, 1), (1, 1), (2, 1)]);
        assert_eq!(f.buckets("UnderPrediction"), vec![(0, 2)]);
        assert_eq!(f.buckets("PredictionScore"), vec![(0, 3), (1, 1), (2, 1)]);
        assert_eq!(f.buckets("FrameOverPrediction"), vec![(0, 1), (1, 1)]);
        assert_eq!(f.buckets("FrameUnderPrediction"), vec![(0, 2), (1, 1)]);
        assert_eq!(f.buckets("FramePredictionScore"), vec![(0, 3), (1, 2)]);
        assert_eq!(f.buckets("PredictionJitter"), vec![(0, 1), (1, 2), (2, 1)]);
        assert_eq!(f.buckets("VisualJitter"), vec![(1, 2), (2, 2)]);
    }

    #[test]
    fn score_metrics_can_be_disabled() {
        let histograms = Histograms::default();
        let mut handler = PredictionMetricsHandler::new(HISTOGRAM_NAME, false, histograms.clone());
        add_events(&mut handler);
        handler.evaluate_prediction();
        assert!(histograms
            .samples(&format!("{HISTOGRAM_NAME}.OverPrediction"))
            .is_empty());
        assert!(histograms
            .samples(&format!("{HISTOGRAM_NAME}.PredictionScore"))
            .is_empty());
        assert!(!histograms
            .samples(&format!("{HISTOGRAM_NAME}.PredictionJitter"))
            .is_empty());
    }

    #[test]
    fn bucket_start_of_samples() {
        // The bucket starts of a histogram of 1 to 1000 with 50 buckets.
        let ranges = bucket_ranges();
        assert_eq!(ranges.len(), 51);
        assert_eq!(ranges[13], 14);
        assert_eq!(ranges[48], 888);
        assert_eq!(ranges[49], 1000);
        assert_eq!(ranges[50], i32::MAX as i64);
        assert_eq!(bucket_start(&ranges, -3), 0);
        assert_eq!(bucket_start(&ranges, 0), 0);
        assert_eq!(bucket_start(&ranges, 1), 1);
        assert_eq!(bucket_start(&ranges, 13), 12);
        assert_eq!(bucket_start(&ranges, 14), 14);
        assert_eq!(bucket_start(&ranges, 999), 888);
        assert_eq!(bucket_start(&ranges, 1000), 1000);
        assert_eq!(bucket_start(&ranges, 5000), 1000);
    }

    #[test]
    fn predicted_time_prior_to_real() {
        let mut f = Fixture::new();
        f.handler
            .add_real_event(point(1.0, 1.0), ms_ticks(8), ms_ticks(12), false);
        f.handler
            .add_real_event(point(2.0, 2.0), ms_ticks(10), ms_ticks(12), false);
        f.handler
            .add_predicted_event(point(0.0, 0.0), ms_ticks(7), ms_ticks(12), false);
        f.handler.evaluate_prediction();
        // No prediction metrics result.
        assert_eq!(f.histogram_size("PredictionJitter"), 0);
    }
}
