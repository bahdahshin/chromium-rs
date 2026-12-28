// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/output_glitch_counter.{h,cc}`.

use chromium_base::metrics::Histograms;
use media_base_s1::audio_latency::AudioLatencyType;

/// Number of `ReportMissedCallback()` calls that make one sample period. For
/// 10 ms buffers this is 10 seconds.
const SAMPLE_INTERVAL: usize = 1000;

/// `AudioGlitchResult` in `output_glitch_counter.cc`. The values are recorded
/// in a histogram, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AudioGlitchResult {
    NoGlitches = 0,
    Glitches = 1,
}

/// `media::AudioLatency::ToString`, copied from `media/base/audio_latency.cc`.
/// The strings are part of the histogram names.
fn latency_tag_name(latency_tag: AudioLatencyType) -> &'static str {
    match latency_tag {
        AudioLatencyType::ExactMs => "LatencyExactMs",
        AudioLatencyType::Interactive => "LatencyInteractive",
        AudioLatencyType::Rtc => "LatencyRtc",
        AudioLatencyType::Playback => "LatencyPlayback",
        AudioLatencyType::Unknown => "LatencyUnknown",
    }
}

/// `OutputGlitchCounter::LogStats`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogStats {
    pub callback_count: usize,
    pub miss_count: usize,
}

/// `OutputGlitchCounter::Counter`: keeps the callback statistics for one set of
/// callbacks, and records histograms when a sample is complete or on reset.
struct Counter {
    histograms: Histograms,
    // Precomputed histogram names.
    histogram_name_intervals: String,
    histogram_name_intervals_with_latency: String,
    histogram_name_short: String,
    histogram_name_short_with_latency: String,
    // The total number of callbacks received by this counter.
    callback_count: usize,
    // The number of missed callbacks in this 1000 callback interval.
    current_miss_count: usize,
    // The total number of missed callbacks.
    total_miss_count: usize,
    // The total number of missed callbacks since the last successful callback.
    total_trailing_miss_count: usize,
    // Samples of the number of missed callbacks during 1000 callback intervals,
    // that can be uploaded as soon as they are known not to be trailing.
    complete_samples: Vec<usize>,
}

impl Counter {
    fn new(histograms: Histograms, latency_tag: AudioLatencyType, mixing: bool) -> Self {
        let mixing_part = if mixing { ".Mixing" } else { "" };
        let latency = latency_tag_name(latency_tag);
        let histogram_name_intervals =
            format!("Media.AudioRendererMissedDeadline3{mixing_part}.Intervals");
        let histogram_name_short = format!("Media.AudioRendererMissedDeadline3{mixing_part}.Short");
        Self {
            histograms,
            histogram_name_intervals_with_latency: format!("{histogram_name_intervals}.{latency}"),
            histogram_name_short_with_latency: format!("{histogram_name_short}.{latency}"),
            histogram_name_intervals,
            histogram_name_short,
            callback_count: 0,
            current_miss_count: 0,
            total_miss_count: 0,
            total_trailing_miss_count: 0,
            complete_samples: Vec::with_capacity(45),
        }
    }

    /// Updates the counters for a callback that this counter should count. Does
    /// not record any histograms, except for the samples that are complete and
    /// not trailing.
    fn report(&mut self, missed_callback: bool) {
        self.callback_count = self.callback_count.saturating_add(1);
        if missed_callback {
            self.current_miss_count = self.current_miss_count.saturating_add(1);
            self.total_miss_count = self.total_miss_count.saturating_add(1);
            self.total_trailing_miss_count = self.total_trailing_miss_count.saturating_add(1);
        }
        // At the end of the sample window, queue the current sample to be
        // uploaded and start a new sample.
        if self.callback_count.is_multiple_of(SAMPLE_INTERVAL) {
            self.complete_samples.push(self.current_miss_count);
            self.current_miss_count = 0;
        }
        if !missed_callback {
            // Without a missed callback there are no trailing errors, so the
            // complete samples do not contain trailing errors either.
            self.total_trailing_miss_count = 0;
            for &miss_count in &self.complete_samples {
                self.histograms
                    .record(&self.histogram_name_intervals, miss_count as i64);
                self.histograms.record(
                    &self.histogram_name_intervals_with_latency,
                    miss_count as i64,
                );
            }
            self.complete_samples.clear();
        }
    }

    /// Uploads any collected data, then resets the counter.
    fn reset(&mut self) {
        // If callback_count is 0 then report() has not been called since the
        // last reset or construction, so there is nothing to do.
        if self.callback_count == 0 {
            return;
        }
        // Subtract the trailing errors. They happen when the renderer process
        // is killed, or the page is refreshed while the output device is open.
        // The counts should then only include data from before the teardown.
        debug_assert!(self.callback_count >= self.total_trailing_miss_count);
        debug_assert!(self.total_miss_count >= self.total_trailing_miss_count);
        self.callback_count = self
            .callback_count
            .saturating_sub(self.total_trailing_miss_count);
        self.total_miss_count = self
            .total_miss_count
            .saturating_sub(self.total_trailing_miss_count);
        debug_assert!(self.callback_count >= self.total_miss_count);
        if 0 < self.callback_count && self.callback_count < SAMPLE_INTERVAL {
            // The stream without trailing glitches is shorter than
            // SAMPLE_INTERVAL callbacks, so no interval sample has been
            // uploaded. Record the stats in the dedicated histograms.
            self.histograms
                .record(&self.histogram_name_short, self.total_miss_count as i64);
            self.histograms.record(
                &self.histogram_name_short_with_latency,
                self.total_miss_count as i64,
            );
        }
        self.callback_count = 0;
        self.current_miss_count = 0;
        self.total_miss_count = 0;
        self.total_trailing_miss_count = 0;
        self.complete_samples.clear();
    }

    fn had_glitches(&self) -> bool {
        self.total_miss_count
            .saturating_sub(self.total_trailing_miss_count)
            > 0
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        self.reset();
    }
}

/// Logs audio glitch data at 10 second intervals, for use by SyncReader.
///
/// Histograms are recorded into the [`Histograms`] given to
/// [`OutputGlitchCounter::with_histograms`], or into a new set returned by
/// [`OutputGlitchCounter::histograms`].
pub struct OutputGlitchCounter {
    latency_tag: AudioLatencyType,
    histograms: Histograms,
    overall_counter: Counter,
    mixing_counter: Counter,
}

impl OutputGlitchCounter {
    /// `OutputGlitchCounter(latency_tag)`, with its own histogram samples.
    pub fn new(latency_tag: AudioLatencyType) -> Self {
        Self::with_histograms(latency_tag, Histograms::default())
    }

    /// Like [`OutputGlitchCounter::new`], but records into `histograms`.
    pub fn with_histograms(latency_tag: AudioLatencyType, histograms: Histograms) -> Self {
        Self {
            latency_tag,
            overall_counter: Counter::new(histograms.clone(), latency_tag, false),
            mixing_counter: Counter::new(histograms.clone(), latency_tag, true),
            histograms,
        }
    }

    /// The histograms that this counter records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// Reports an attempt to get audio output from the renderer, and whether
    /// the renderer missed the callback.
    pub fn report_missed_callback(&mut self, missed_callback: bool, is_mixing: bool) {
        self.overall_counter.report(missed_callback);
        if is_mixing {
            self.mixing_counter.report(missed_callback);
        } else {
            self.mixing_counter.reset();
        }
    }

    /// Stats used by SyncReader for logging. The trailing misses are not
    /// counted.
    pub fn get_log_stats(&self) -> LogStats {
        LogStats {
            callback_count: self
                .overall_counter
                .callback_count
                .saturating_sub(self.overall_counter.total_trailing_miss_count),
            miss_count: self
                .overall_counter
                .total_miss_count
                .saturating_sub(self.overall_counter.total_trailing_miss_count),
        }
    }
}

impl Drop for OutputGlitchCounter {
    fn drop(&mut self) {
        // Log whether or not there was any dropped data at all.
        let name = "Media.AudioRendererAudioGlitches2";
        let result = if self.overall_counter.had_glitches() {
            AudioGlitchResult::Glitches
        } else {
            AudioGlitchResult::NoGlitches
        };
        self.histograms.record(name, result as i64);
        self.histograms.record(
            &format!("{name}.{}", latency_tag_name(self.latency_tag)),
            result as i64,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVALS: &str = "Media.AudioRendererMissedDeadline3.Intervals";
    const MIXING_INTERVALS: &str = "Media.AudioRendererMissedDeadline3.Mixing.Intervals";
    const SHORT: &str = "Media.AudioRendererMissedDeadline3.Short";
    const MIXING_SHORT: &str = "Media.AudioRendererMissedDeadline3.Mixing.Short";
    const GLITCHES: &str = "Media.AudioRendererAudioGlitches2";

    fn new_counter() -> (OutputGlitchCounter, Histograms) {
        let histograms = Histograms::default();
        let counter =
            OutputGlitchCounter::with_histograms(AudioLatencyType::Rtc, histograms.clone());
        (counter, histograms)
    }

    #[test]
    fn interval_histograms() {
        let (mut counter, h) = new_counter();
        // 500 non-mixing callbacks, 50 of which are missed.
        for i in 0..500 {
            counter.report_missed_callback(i % (500 / 50) == 0, false);
        }
        // 500 mixing callbacks, 100 of which are missed. This makes 1000.
        for i in 0..500 {
            counter.report_missed_callback(i % (500 / 100) == 0, true);
        }
        assert_eq!(h.samples(INTERVALS), vec![150]);
        assert_eq!(h.total(MIXING_INTERVALS), 0);

        // 500 mixing callbacks, 25 of which are missed. This makes 1000
        // consecutive mixing callbacks.
        for i in 0..500 {
            counter.report_missed_callback(i % (500 / 25) == 0, true);
        }
        assert_eq!(h.samples(INTERVALS), vec![150]);
        assert_eq!(h.samples(MIXING_INTERVALS), vec![125]);

        // 2000 mixing callbacks, none of which are missed.
        for _ in 0..2000 {
            counter.report_missed_callback(false, true);
        }
        assert_eq!(h.samples(INTERVALS), vec![150, 25, 0]);
        assert_eq!(h.samples(MIXING_INTERVALS), vec![125, 0, 0]);

        // The stream was at least 1000 callbacks, so there are no short stats.
        drop(counter);
        assert_eq!(h.total(SHORT), 0);
        assert_eq!(h.total(MIXING_SHORT), 0);
    }

    #[test]
    fn mixing_then_stop_mixing() {
        let (mut counter, h) = new_counter();
        for i in 0..500 {
            counter.report_missed_callback(i % (500 / 25) == 0, true);
        }
        // A non-mixing callback ends mixing, so the mixing data is uploaded.
        counter.report_missed_callback(false, false);
        assert_eq!(h.total(MIXING_INTERVALS), 0);
        assert_eq!(h.samples(MIXING_SHORT), vec![25]);

        // The sample is not uploaded again on destruction.
        drop(counter);
        assert_eq!(h.samples(MIXING_SHORT), vec![25]);
    }

    #[test]
    fn short_histograms() {
        let (mut counter, h) = new_counter();
        // 100 non-mixing callbacks, 4 of which are missed.
        for i in 0..100 {
            counter.report_missed_callback(i % (100 / 4) == 0, false);
        }
        // 100 mixing callbacks, 10 of which are missed.
        for i in 0..100 {
            counter.report_missed_callback(i % (100 / 10) == 0, true);
        }
        // Trailing missed mixing callbacks. They are not in the histograms.
        for _ in 0..2000 {
            counter.report_missed_callback(true, true);
        }
        assert_eq!(h.total(SHORT), 0);
        assert_eq!(h.total(MIXING_SHORT), 0);
        drop(counter);
        assert_eq!(h.samples(SHORT), vec![14]);
        assert_eq!(h.samples(MIXING_SHORT), vec![10]);
        // The stream was shorter than 1000 callbacks, so no interval data.
        assert_eq!(h.total(INTERVALS), 0);
        assert_eq!(h.total(MIXING_INTERVALS), 0);
    }

    #[test]
    fn binary_glitch_metric_true() {
        let (mut counter, h) = new_counter();
        counter.report_missed_callback(true, false);
        counter.report_missed_callback(false, false);
        drop(counter);
        assert_eq!(h.samples(GLITCHES), vec![1]);
    }

    #[test]
    fn binary_glitch_metric_false() {
        let (mut counter, h) = new_counter();
        counter.report_missed_callback(false, false);
        // This missed callback is trailing.
        counter.report_missed_callback(true, false);
        drop(counter);
        assert_eq!(h.samples(GLITCHES), vec![0]);
    }

    #[test]
    fn get_log_stats() {
        let (mut counter, _h) = new_counter();
        // 100 callbacks, 25 of which are missed.
        for i in 0..100 {
            counter.report_missed_callback(i % (100 / 25) == 0, i % 3 == 0);
        }
        counter.report_missed_callback(true, false);
        // The 101st call (a miss) is trailing and is not counted.
        assert_eq!(
            counter.get_log_stats(),
            LogStats {
                callback_count: 100,
                miss_count: 25
            }
        );
    }

    #[test]
    fn metric_names() {
        let cases = [
            (AudioLatencyType::ExactMs, "LatencyExactMs"),
            (AudioLatencyType::Interactive, "LatencyInteractive"),
            (AudioLatencyType::Rtc, "LatencyRtc"),
            (AudioLatencyType::Playback, "LatencyPlayback"),
            (AudioLatencyType::Unknown, "LatencyUnknown"),
        ];
        for (latency_type, suffix) in cases {
            // Short statistics.
            let h = Histograms::default();
            let mut counter = OutputGlitchCounter::with_histograms(latency_type, h.clone());
            for i in 0..100 {
                counter.report_missed_callback(i % (100 / 10) == 0, true);
            }
            drop(counter);
            assert_eq!(h.samples(&format!("{SHORT}.{suffix}")), vec![10]);
            assert_eq!(h.samples(&format!("{MIXING_SHORT}.{suffix}")), vec![10]);
            assert_eq!(h.samples(&format!("{GLITCHES}.{suffix}")), vec![1]);

            // Interval statistics.
            let h = Histograms::default();
            let mut counter = OutputGlitchCounter::with_histograms(latency_type, h.clone());
            for i in 0..1000 {
                counter.report_missed_callback(i % (1000 / 10) == 0, true);
            }
            assert_eq!(h.samples(&format!("{INTERVALS}.{suffix}")), vec![10]);
            assert_eq!(h.samples(&format!("{MIXING_INTERVALS}.{suffix}")), vec![10]);
        }
    }
}
