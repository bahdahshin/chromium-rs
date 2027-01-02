// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/webrtc/audio_delay_stats_reporter.cc`.
//!
//! The histograms go to a [`Histograms`] that the caller passes in. Its
//! samples are the values that the C++ macros record: milliseconds for the
//! delays, and plain counts for the variances.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

const CAPTURE_DELAY_HISTOGRAM: &str = "Media.Audio.Processing.CaptureDelayMs";
const RENDER_DELAY_HISTOGRAM: &str = "Media.Audio.Processing.RenderDelayMs";
const TOTAL_DELAY_HISTOGRAM: &str = "Media.Audio.Processing.TotalDelayMs";
const CAPTURE_VARIANCE_HISTOGRAM: &str = "Media.Audio.Processing.CaptureDelayVarianceMs";
const RENDER_VARIANCE_HISTOGRAM: &str = "Media.Audio.Processing.RenderDelayVarianceMs";
const TOTAL_VARIANCE_HISTOGRAM: &str = "Media.Audio.Processing.TotalDelayVarianceMs";

/// `AudioDelayStatsReporter`: reports the capture, render and total delays of
/// audio processing, and the variance of each over a window of delays.
#[derive(Debug)]
pub struct AudioDelayStatsReporter {
    variance_window_size: i32,
    // The delay values, in milliseconds.
    capture_delays_ms: Vec<i32>,
    render_delays_ms: Vec<i32>,
    total_delays_ms: Vec<i32>,
    histograms: Histograms,
}

impl AudioDelayStatsReporter {
    /// `variance_window_size` is the number of delay values on which the
    /// variance is calculated. It must be greater than 1.
    pub fn new(variance_window_size: i32, histograms: Histograms) -> Self {
        debug_assert!(variance_window_size > 1);
        let capacity = usize::try_from(variance_window_size).unwrap_or(0);
        Self {
            variance_window_size,
            capture_delays_ms: Vec::with_capacity(capacity),
            render_delays_ms: Vec::with_capacity(capacity),
            total_delays_ms: Vec::with_capacity(capacity),
            histograms,
        }
    }

    /// `ReportDelay`: records the delays. When the number of stored delays
    /// reaches the window size, the variances are recorded and the stored
    /// delays are cleared.
    pub fn report_delay(&mut self, capture_delay: TimeDelta, render_delay: TimeDelta) {
        let total_delay = capture_delay + render_delay;

        self.record_delay_histogram(CAPTURE_DELAY_HISTOGRAM, capture_delay);
        self.record_delay_histogram(RENDER_DELAY_HISTOGRAM, render_delay);
        self.record_delay_histogram(TOTAL_DELAY_HISTOGRAM, total_delay);

        self.capture_delays_ms
            .push(capture_delay.in_millis() as i32);
        self.render_delays_ms.push(render_delay.in_millis() as i32);
        self.total_delays_ms.push(total_delay.in_millis() as i32);

        // The window is full when the size equals the window size. A window
        // size that is not positive is never reached.
        if self.capture_delays_ms.len() as i64 == i64::from(self.variance_window_size) {
            let variance = calculate_variance(&self.capture_delays_ms);
            self.histograms
                .record(CAPTURE_VARIANCE_HISTOGRAM, i64::from(variance));
            self.capture_delays_ms.clear();

            let variance = calculate_variance(&self.render_delays_ms);
            self.histograms
                .record(RENDER_VARIANCE_HISTOGRAM, i64::from(variance));
            self.render_delays_ms.clear();

            let variance = calculate_variance(&self.total_delays_ms);
            self.histograms
                .record(TOTAL_VARIANCE_HISTOGRAM, i64::from(variance));
            self.total_delays_ms.clear();
        }
    }

    /// `UMA_HISTOGRAM_CUSTOM_TIMES`. The bucket range (1 ms to 500 ms, 50
    /// buckets) is not applied: the sample is recorded as it is.
    fn record_delay_histogram(&self, name: &str, delay: TimeDelta) {
        self.histograms.record(name, delay.in_millis());
    }
}

/// The sample variance of `values`, with the integer arithmetic of the C++
/// code. The sum is divided as an unsigned 64-bit value, as `int / size_t`
/// does in C++, and the result is stored as an `int`.
fn calculate_variance(values: &[i32]) -> i32 {
    debug_assert!(values.len() > 1);
    if values.len() <= 1 {
        return 0;
    }

    let count = values.len() as u64;
    let sum = values
        .iter()
        .fold(0_i32, |sum, &value| sum.wrapping_add(value));
    // `sum` is converted to `size_t` before the division.
    let mean = ((i64::from(sum) as u64) / count) as i32;

    let mean_diff_square_sum = values.iter().fold(0_i32, |total, &value| {
        let mean_diff = value.wrapping_sub(mean);
        total.wrapping_add(mean_diff.wrapping_mul(mean_diff))
    });

    ((i64::from(mean_diff_square_sum) as u64) / (count - 1)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: i64) -> TimeDelta {
        TimeDelta::from_millis(value)
    }

    #[test]
    fn variance_of_values() {
        // The mean of [1, 2, 3] is 2. The sum of squared differences is 2, over
        // n - 1 = 2.
        assert_eq!(calculate_variance(&[1, 2, 3]), 1);
        assert_eq!(calculate_variance(&[5, 5, 5]), 0);
        assert_eq!(calculate_variance(&[-1, 1]), 2);
    }

    #[test]
    fn reports_each_delay_and_the_total() {
        let histograms = Histograms::default();
        let mut reporter = AudioDelayStatsReporter::new(10, histograms.clone());
        reporter.report_delay(ms(3), ms(4));
        reporter.report_delay(ms(0), ms(250));

        assert_eq!(histograms.samples(CAPTURE_DELAY_HISTOGRAM), vec![3, 0]);
        assert_eq!(histograms.samples(RENDER_DELAY_HISTOGRAM), vec![4, 250]);
        assert_eq!(histograms.samples(TOTAL_DELAY_HISTOGRAM), vec![7, 250]);
        assert_eq!(histograms.total(CAPTURE_VARIANCE_HISTOGRAM), 0);
    }

    #[test]
    fn variances_are_reported_when_the_window_is_full() {
        let histograms = Histograms::default();
        let mut reporter = AudioDelayStatsReporter::new(3, histograms.clone());
        reporter.report_delay(ms(1), ms(0));
        reporter.report_delay(ms(2), ms(0));
        assert_eq!(histograms.total(CAPTURE_VARIANCE_HISTOGRAM), 0);

        reporter.report_delay(ms(3), ms(0));
        assert_eq!(histograms.samples(CAPTURE_VARIANCE_HISTOGRAM), vec![1]);
        assert_eq!(histograms.samples(RENDER_VARIANCE_HISTOGRAM), vec![0]);
        assert_eq!(histograms.samples(TOTAL_VARIANCE_HISTOGRAM), vec![1]);
    }

    #[test]
    fn window_is_cleared_after_each_report() {
        let histograms = Histograms::default();
        let mut reporter = AudioDelayStatsReporter::new(2, histograms.clone());
        for delay in [1, 3, 5, 5] {
            reporter.report_delay(ms(delay), ms(0));
        }
        // Windows [1, 3] and [5, 5] give variances 2 and 0.
        assert_eq!(histograms.samples(CAPTURE_VARIANCE_HISTOGRAM), vec![2, 0]);
        assert_eq!(histograms.total(CAPTURE_DELAY_HISTOGRAM), 4);
    }
}
