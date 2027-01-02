// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/system_glitch_reporter.h` and `.cc`.
//!
//! The histograms go to the [`Histograms`] that the caller passes to
//! [`SystemGlitchReporter::new`], instead of to the global UMA functions. The
//! trace event of the C++ is left out.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// Stats are reported every this many callbacks, about every 10 seconds with
/// 10 ms buffers.
const CALLBACKS_PER_LOG_PERIOD: i32 = 1000;

/// Which stream a reporter belongs to. It selects the metric names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamType {
    Capture,
    Render,
    Loopback,
    LoopbackReference,
}

/// Glitch statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub glitches_detected: i32,
    pub total_glitch_duration: TimeDelta,
    pub largest_glitch_duration: TimeDelta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MetricType {
    NumGlitches,
    TotalDuration,
    LargestDuration,
    EarlyDetected,
}

/// The name of the histogram for `stream_type` and `metric_type`.
fn get_metric_name(stream_type: StreamType, metric_type: MetricType) -> &'static str {
    match (stream_type, metric_type) {
        (StreamType::Capture, MetricType::NumGlitches) => "Media.Audio.Capture.Glitches2",
        (StreamType::Capture, MetricType::TotalDuration) => "Media.Audio.Capture.LostFramesInMs2",
        (StreamType::Capture, MetricType::LargestDuration) => {
            "Media.Audio.Capture.LargestGlitchMs2"
        }
        (StreamType::Capture, MetricType::EarlyDetected) => {
            "Media.Audio.Capture.EarlyGlitchDetected"
        }
        (StreamType::Render, MetricType::NumGlitches) => "Media.Audio.Render.Glitches2",
        (StreamType::Render, MetricType::TotalDuration) => "Media.Audio.Render.LostFramesInMs2",
        (StreamType::Render, MetricType::LargestDuration) => "Media.Audio.Render.LargestGlitchMs2",
        (StreamType::Render, MetricType::EarlyDetected) => "Media.Audio.Render.EarlyGlitchDetected",
        (StreamType::Loopback, MetricType::NumGlitches) => "Media.Audio.Loopback.Glitches2",
        (StreamType::Loopback, MetricType::TotalDuration) => "Media.Audio.Loopback.LostFramesInMs2",
        (StreamType::Loopback, MetricType::LargestDuration) => {
            "Media.Audio.Loopback.LargestGlitchMs2"
        }
        (StreamType::Loopback, MetricType::EarlyDetected) => {
            "Media.Audio.Loopback.EarlyGlitchDetected"
        }
        (StreamType::LoopbackReference, MetricType::NumGlitches) => {
            "Media.Audio.LoopbackReference.Glitches2"
        }
        (StreamType::LoopbackReference, MetricType::TotalDuration) => {
            "Media.Audio.LoopbackReference.LostFramesInMs2"
        }
        (StreamType::LoopbackReference, MetricType::LargestDuration) => {
            "Media.Audio.LoopbackReference.LargestGlitchMs2"
        }
        (StreamType::LoopbackReference, MetricType::EarlyDetected) => {
            "Media.Audio.LoopbackReference.EarlyGlitchDetected"
        }
    }
}

/// The C++ passes the millisecond count to `UmaHistogramCounts1M`, whose sample
/// is an `int`, so the 64-bit value is truncated to 32 bits.
fn histogram_int_sample(milliseconds: i64) -> i64 {
    i64::from(milliseconds as i32)
}

/// Aggregates and reports glitch statistics.
///
/// Stats are reported to the histograms every 1000th call to
/// [`SystemGlitchReporter::update_stats`]. Long-term stats are available from
/// [`SystemGlitchReporter::get_long_term_stats_and_reset`].
pub struct SystemGlitchReporter {
    histograms: Histograms,
    num_glitches_detected_metric_name: &'static str,
    total_glitch_duration_metric_name: &'static str,
    largest_glitch_duration_metric_name: &'static str,
    early_glitch_detected_metric_name: &'static str,

    callback_count: i32,
    // Reported periodically. Reset every 1000 callbacks and by
    // `get_long_term_stats_and_reset`.
    short_term_stats: Stats,
    // Reset only by `get_long_term_stats_and_reset`.
    long_term_stats: Stats,
    // Whether a glitch occurred during the first 1000 callbacks.
    early_glitch_detected: bool,
}

impl SystemGlitchReporter {
    /// Creates a reporter for `stream_type` that records to `histograms`.
    pub fn new(stream_type: StreamType, histograms: Histograms) -> Self {
        Self {
            histograms,
            num_glitches_detected_metric_name: get_metric_name(
                stream_type,
                MetricType::NumGlitches,
            ),
            total_glitch_duration_metric_name: get_metric_name(
                stream_type,
                MetricType::TotalDuration,
            ),
            largest_glitch_duration_metric_name: get_metric_name(
                stream_type,
                MetricType::LargestDuration,
            ),
            early_glitch_detected_metric_name: get_metric_name(
                stream_type,
                MetricType::EarlyDetected,
            ),
            callback_count: 0,
            short_term_stats: Stats::default(),
            long_term_stats: Stats::default(),
            early_glitch_detected: false,
        }
    }

    /// Resets all state, both periodic and long-term, and returns the long-term
    /// stats. The early-glitch metric is recorded first, if there were callbacks.
    pub fn get_long_term_stats_and_reset(&mut self) -> Stats {
        if self.callback_count > 0 {
            self.histograms.record(
                self.early_glitch_detected_metric_name,
                i64::from(self.early_glitch_detected),
            );
        }

        let result = self.long_term_stats;
        self.callback_count = 0;
        self.short_term_stats = Stats::default();
        self.long_term_stats = Stats::default();
        self.early_glitch_detected = false;
        result
    }

    /// Updates the statistics and the reporting counter. Any positive
    /// `glitch_duration` is a glitch.
    pub fn update_stats(&mut self, glitch_duration: TimeDelta) {
        // The counters are 32-bit and wrap on overflow.
        self.callback_count = self.callback_count.wrapping_add(1);

        if glitch_duration > TimeDelta::ZERO {
            if self.callback_count <= CALLBACKS_PER_LOG_PERIOD {
                self.early_glitch_detected = true;
            }

            self.short_term_stats.glitches_detected =
                self.short_term_stats.glitches_detected.wrapping_add(1);
            self.long_term_stats.glitches_detected =
                self.long_term_stats.glitches_detected.wrapping_add(1);

            self.short_term_stats.total_glitch_duration += glitch_duration;
            self.long_term_stats.total_glitch_duration += glitch_duration;

            self.short_term_stats.largest_glitch_duration = self
                .short_term_stats
                .largest_glitch_duration
                .max(glitch_duration);
            self.long_term_stats.largest_glitch_duration = self
                .long_term_stats
                .largest_glitch_duration
                .max(glitch_duration);
        }

        if self.callback_count % CALLBACKS_PER_LOG_PERIOD != 0 {
            return;
        }

        // The glitch count is recorded even when there are none, to show how often
        // there are none.
        self.histograms.record(
            self.num_glitches_detected_metric_name,
            i64::from(self.short_term_stats.glitches_detected),
        );

        if self.short_term_stats.glitches_detected != 0 {
            self.histograms.record(
                self.total_glitch_duration_metric_name,
                histogram_int_sample(self.short_term_stats.total_glitch_duration.in_millis()),
            );
            self.histograms.record(
                self.largest_glitch_duration_metric_name,
                histogram_int_sample(self.short_term_stats.largest_glitch_duration.in_millis()),
            );
        }

        self.short_term_stats = Stats::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RENDER_GLITCHES: &str = "Media.Audio.Render.Glitches2";
    const RENDER_TOTAL: &str = "Media.Audio.Render.LostFramesInMs2";
    const RENDER_LARGEST: &str = "Media.Audio.Render.LargestGlitchMs2";
    const RENDER_EARLY: &str = "Media.Audio.Render.EarlyGlitchDetected";

    #[test]
    fn metric_names_per_stream() {
        assert_eq!(
            get_metric_name(StreamType::Capture, MetricType::NumGlitches),
            "Media.Audio.Capture.Glitches2"
        );
        assert_eq!(
            get_metric_name(StreamType::Loopback, MetricType::TotalDuration),
            "Media.Audio.Loopback.LostFramesInMs2"
        );
        assert_eq!(
            get_metric_name(StreamType::LoopbackReference, MetricType::EarlyDetected),
            "Media.Audio.LoopbackReference.EarlyGlitchDetected"
        );
    }

    #[test]
    fn periodic_report_without_glitches_records_only_the_count() {
        let histograms = Histograms::default();
        let mut reporter = SystemGlitchReporter::new(StreamType::Render, histograms.clone());
        for _ in 0..CALLBACKS_PER_LOG_PERIOD {
            reporter.update_stats(TimeDelta::ZERO);
        }
        assert_eq!(histograms.samples(RENDER_GLITCHES), [0]);
        assert_eq!(histograms.total(RENDER_TOTAL), 0);
        assert_eq!(histograms.total(RENDER_LARGEST), 0);
    }

    #[test]
    fn periodic_report_with_glitches_and_reset() {
        let histograms = Histograms::default();
        let mut reporter = SystemGlitchReporter::new(StreamType::Render, histograms.clone());
        reporter.update_stats(TimeDelta::from_millis(5));
        reporter.update_stats(TimeDelta::from_millis(3));
        for _ in 2..CALLBACKS_PER_LOG_PERIOD {
            reporter.update_stats(TimeDelta::ZERO);
        }
        assert_eq!(histograms.samples(RENDER_GLITCHES), [2]);
        assert_eq!(histograms.samples(RENDER_TOTAL), [8]);
        assert_eq!(histograms.samples(RENDER_LARGEST), [5]);
        // The short-term stats were reset, so the next period sees no glitches.
        for _ in 0..CALLBACKS_PER_LOG_PERIOD {
            reporter.update_stats(TimeDelta::ZERO);
        }
        assert_eq!(histograms.samples(RENDER_GLITCHES), [2, 0]);
        assert_eq!(histograms.total(RENDER_TOTAL), 1);
    }

    #[test]
    fn long_term_stats_and_early_flag() {
        let histograms = Histograms::default();
        let mut reporter = SystemGlitchReporter::new(StreamType::Render, histograms.clone());
        reporter.update_stats(TimeDelta::from_millis(7));
        reporter.update_stats(TimeDelta::ZERO);

        let stats = reporter.get_long_term_stats_and_reset();
        assert_eq!(
            stats,
            Stats {
                glitches_detected: 1,
                total_glitch_duration: TimeDelta::from_millis(7),
                largest_glitch_duration: TimeDelta::from_millis(7),
            }
        );
        assert_eq!(histograms.samples(RENDER_EARLY), [1]);

        // After the reset there were no callbacks, so no early flag is recorded.
        let stats = reporter.get_long_term_stats_and_reset();
        assert_eq!(stats, Stats::default());
        assert_eq!(histograms.samples(RENDER_EARLY), [1]);
    }

    #[test]
    fn late_glitch_does_not_set_early_flag() {
        let histograms = Histograms::default();
        let mut reporter = SystemGlitchReporter::new(StreamType::Render, histograms.clone());
        for _ in 0..CALLBACKS_PER_LOG_PERIOD {
            reporter.update_stats(TimeDelta::ZERO);
        }
        reporter.update_stats(TimeDelta::from_millis(1));
        reporter.get_long_term_stats_and_reset();
        assert_eq!(histograms.samples(RENDER_EARLY), [0]);
    }
}
