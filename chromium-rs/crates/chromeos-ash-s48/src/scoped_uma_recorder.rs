// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/content_verifier/scoped_uma_recorder.h`.
//!
//! The C++ class takes the names of its two histograms as template arguments.
//! Rust has no `&str` const generics, so the names are passed to the
//! constructor. The samples are recorded into the `Histograms` that the caller
//! passes in, and the elapsed time is read from the `Clock` that the caller
//! passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};

/// Records a boolean result when it goes out of scope, and the time taken when
/// the result is a success. If `record_success` was not called, a failure is
/// recorded on drop.
pub struct ScopedUmaRecorder<'a> {
    histograms: Histograms,
    result_histogram_name: &'static str,
    time_histogram_name: &'static str,
    clock: &'a dyn Clock,
    /// The start of the timer, as `base::ElapsedTimer`.
    start: TimeTicks,
    recorded: bool,
}

impl<'a> ScopedUmaRecorder<'a> {
    /// Starts the timer. `result_histogram_name` gets the boolean result, and
    /// `time_histogram_name` gets the elapsed time in milliseconds.
    pub fn new(
        histograms: Histograms,
        result_histogram_name: &'static str,
        time_histogram_name: &'static str,
        clock: &'a dyn Clock,
    ) -> Self {
        let start = clock.now_ticks();
        Self {
            histograms,
            result_histogram_name,
            time_histogram_name,
            clock,
            start,
            recorded: false,
        }
    }

    /// Records a success, with the time taken so far.
    pub fn record_success(&mut self) {
        self.recorded = true;
        self.record_impl(true);
    }

    fn record_impl(&self, succeeded: bool) {
        self.histograms
            .record(self.result_histogram_name, i64::from(succeeded));
        if succeeded {
            let elapsed = self.clock.now_ticks() - self.start;
            self.histograms
                .record(self.time_histogram_name, elapsed.in_millis());
        }
    }
}

impl Drop for ScopedUmaRecorder<'_> {
    fn drop(&mut self) {
        if self.recorded {
            return;
        }
        self.record_impl(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;

    const RESULT: &str = "Extensions.ContentVerifier.Result";
    const TIME: &str = "Extensions.ContentVerifier.Time";

    #[test]
    fn success_records_true_and_elapsed_time() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        {
            let mut recorder = ScopedUmaRecorder::new(histograms.clone(), RESULT, TIME, &queue);
            queue.fast_forward_by(TimeDelta::from_millis(250));
            recorder.record_success();
        }
        assert_eq!(1, histograms.count(RESULT, 1));
        assert_eq!(0, histograms.count(RESULT, 0));
        assert_eq!(vec![250], histograms.samples(TIME));
    }

    #[test]
    fn drop_without_success_records_false_and_no_time() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        {
            let _recorder = ScopedUmaRecorder::new(histograms.clone(), RESULT, TIME, &queue);
            queue.fast_forward_by(TimeDelta::from_millis(250));
        }
        assert_eq!(0, histograms.count(RESULT, 1));
        assert_eq!(1, histograms.count(RESULT, 0));
        assert!(histograms.samples(TIME).is_empty());
    }

    #[test]
    fn success_is_recorded_once() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        {
            let mut recorder = ScopedUmaRecorder::new(histograms.clone(), RESULT, TIME, &queue);
            recorder.record_success();
        }
        assert_eq!(1, histograms.total(RESULT));
        assert_eq!(1, histograms.total(TIME));
    }
}
