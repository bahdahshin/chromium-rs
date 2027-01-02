// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/web_request/web_request_time_tracker.h` and
//! `.cc`: measures how much extensions delay web requests, and records the
//! UMA histograms of it.
//!
//! The C++ class records with the global UMA macros. Here the samples go to a
//! [`Histograms`] handle, which a test can read. The samples are the values
//! before the histogram buckets are applied: milliseconds for the `TIMES`
//! histograms, microseconds for the `MICROSECONDS_TIMES` one, and the
//! percentage for the `PERCENTAGE` one.

use std::collections::HashMap;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};

/// `ExtensionWebRequestTimeTracker::RequestTimeLog`: the timing information
/// for one request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RequestTimeLog {
    request_start_time: TimeTicks,
    before_request_dnr_start_time: TimeTicks,
    before_request_dnr_completion_time: TimeTicks,
    block_duration: TimeDelta,
    has_listener: bool,
    has_extra_headers_listener: bool,
}

/// `ExtensionWebRequestTimeTracker`.
#[derive(Debug, Default)]
pub struct ExtensionWebRequestTimeTracker {
    /// Where the UMA samples are recorded.
    histograms: Histograms,
    /// A map of current request IDs to timing info for each request.
    request_time_logs: HashMap<i64, RequestTimeLog>,
}

impl ExtensionWebRequestTimeTracker {
    /// `ExtensionWebRequestTimeTracker()`. The samples go to a new
    /// [`Histograms`] that no one else reads; use
    /// [`ExtensionWebRequestTimeTracker::with_histograms`] to read them.
    pub fn new() -> Self {
        Self::with_histograms(Histograms::default())
    }

    /// Like [`ExtensionWebRequestTimeTracker::new`], but the samples are
    /// recorded into `histograms`.
    pub fn with_histograms(histograms: Histograms) -> Self {
        Self {
            histograms,
            request_time_logs: HashMap::new(),
        }
    }

    /// `LogRequestStartTime`: records the time that a request was created.
    /// `has_listener` is true if there is at least one webRequest listener
    /// registered. `has_extra_headers_listener` is true if there is at least one
    /// listener with 'extraHeaders' in the extraInfoSpec. A second start time
    /// for the same request is ignored.
    pub fn log_request_start_time(
        &mut self,
        request_id: i64,
        start_time: TimeTicks,
        has_listener: bool,
        has_extra_headers_listener: bool,
    ) {
        if self.request_time_logs.contains_key(&request_id) {
            return;
        }
        let log = self.request_time_logs.entry(request_id).or_default();
        log.request_start_time = start_time;
        log.has_listener = has_listener;
        log.has_extra_headers_listener = has_extra_headers_listener;
    }

    /// `LogBeforeRequestDNRStartTime`: records the time at which Chrome started
    /// to evaluate declarativeNetRequest rules at the beginning of a request.
    ///
    /// # Panics
    ///
    /// Panics if the request was not started, as the C++ `CHECK` does.
    pub fn log_before_request_dnr_start_time(&mut self, request_id: i64, start_time: TimeTicks) {
        self.existing_log(request_id).before_request_dnr_start_time = start_time;
    }

    /// `LogBeforeRequestDNRCompletionTime`: records the time at which Chrome
    /// completed handling declarativeNetRequest rules. Only called if at least
    /// one rule was applied.
    ///
    /// # Panics
    ///
    /// Panics if the request was not started, as the C++ `CHECK` does.
    pub fn log_before_request_dnr_completion_time(
        &mut self,
        request_id: i64,
        completion_time: TimeTicks,
    ) {
        self.existing_log(request_id)
            .before_request_dnr_completion_time = completion_time;
    }

    /// `LogRequestEndTime`: records the time that a request either completed or
    /// encountered an error. The request is forgotten afterwards. An unknown
    /// request is ignored.
    pub fn log_request_end_time(&mut self, request_id: i64, end_time: TimeTicks) {
        if let Some(log) = self.request_time_logs.remove(&request_id) {
            self.analyze_log_request(&log, end_time);
        }
    }

    /// `AnalyzeLogRequest`: records the UMA metrics for a request and its end
    /// time.
    fn analyze_log_request(&self, log: &RequestTimeLog, end_time: TimeTicks) {
        let request_duration = end_time - log.request_start_time;
        if log.has_listener {
            self.record_times("Extensions.WebRequest.TotalRequestTime", request_duration);
        }
        if log.has_extra_headers_listener {
            self.record_times(
                "Extensions.WebRequest.TotalExtraHeadersRequestTime",
                request_duration,
            );
        }
        if log.block_duration == TimeDelta::ZERO {
            return;
        }
        self.record_times(
            "Extensions.WebRequest.TotalBlockingRequestTime",
            request_duration,
        );
        self.record_times("Extensions.NetworkDelay", log.block_duration);

        // Ignore really short requests. Time spent on these is negligible, and
        // any extra delay the extension adds is likely to be noise.
        let min_request_time_to_care = TimeDelta::from_millis(10);
        if request_duration >= min_request_time_to_care {
            let ratio = log.block_duration.in_micros() as f64 / request_duration.in_micros() as f64;
            // `base::ClampRound`: rounds half away from zero, and saturates.
            let percentage = (ratio * 100.0).round() as i32;
            self.histograms
                .record("Extensions.NetworkDelayPercentage", i64::from(percentage));
        }

        if !log.before_request_dnr_completion_time.is_null() {
            // Since declarativeNetRequest handlers are evaluated synchronously
            // in the same method, if there's a completion time, there should
            // always be a start time. (The inverse is not true, since we only
            // log completion time if there was at least one relevant action.)
            debug_assert!(!log.before_request_dnr_start_time.is_null());
            let elapsed_time =
                log.before_request_dnr_completion_time - log.before_request_dnr_start_time;
            self.record_times(
                "Extensions.WebRequest.BeforeRequestDeclarativeNetRequestEvaluationTime",
                elapsed_time,
            );
            self.histograms.record(
                "Extensions.WebRequest.BeforeRequestDeclarativeNetRequestEvaluationTimeInMicroseconds",
                elapsed_time.in_micros(),
            );
        }
    }

    /// `IncrementTotalBlockTime`: records an additional delay for the request
    /// caused by all extensions combined. An unknown request is ignored.
    pub fn increment_total_block_time(&mut self, request_id: i64, block_time: TimeDelta) {
        if let Some(log) = self.request_time_logs.get_mut(&request_id) {
            log.block_duration += block_time;
        }
    }

    /// `SetRequestCanceled`: called when an extension has canceled the request.
    /// Canceled requests never reach the network, so their time is not
    /// compared with the time spent on the extension. They are ignored.
    pub fn set_request_canceled(&mut self, request_id: i64) {
        self.request_time_logs.remove(&request_id);
    }

    /// `SetRequestRedirected`: called when an extension has redirected the
    /// request to another URL. The time the request would have taken is not
    /// known, so the request is ignored.
    pub fn set_request_redirected(&mut self, request_id: i64) {
        self.request_time_logs.remove(&request_id);
    }

    /// The log of a request that must have been started.
    ///
    /// # Panics
    ///
    /// Panics if the request was not started, as the C++ `CHECK` does.
    fn existing_log(&mut self, request_id: i64) -> &mut RequestTimeLog {
        match self.request_time_logs.get_mut(&request_id) {
            Some(log) => log,
            None => panic!("CHECK failed: no start time for request {request_id}"),
        }
    }

    /// `UMA_HISTOGRAM_TIMES`: records a duration in milliseconds.
    fn record_times(&self, name: &str, duration: TimeDelta) {
        self.histograms.record(name, duration.in_millis());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn histograms() {
        let request_delta = ms(100);
        let long_request_delta = ms(200);
        let tiny_delay = ms(1);
        let moderate_delay = ms(25);
        let excessive_delay = ms(75);

        let histograms = Histograms::default();
        let mut tracker = ExtensionWebRequestTimeTracker::with_histograms(histograms.clone());
        let start = TimeTicks::default();

        tracker.log_request_start_time(1, start, false, false);
        tracker.log_request_start_time(2, start, true, false);
        tracker.log_request_start_time(3, start, true, false);
        tracker.log_request_start_time(4, start, true, true);
        tracker.increment_total_block_time(1, tiny_delay);
        tracker.increment_total_block_time(2, moderate_delay);
        tracker.increment_total_block_time(2, moderate_delay);
        tracker.increment_total_block_time(3, excessive_delay);
        tracker.log_request_end_time(1, start + request_delta);
        tracker.log_request_end_time(2, start + request_delta);
        tracker.log_request_end_time(3, start + request_delta);
        tracker.log_request_end_time(4, start + long_request_delta);

        // The `TIMES` histograms hold milliseconds.
        assert_eq!(histograms.count("Extensions.NetworkDelay", 1), 1);
        assert_eq!(histograms.count("Extensions.NetworkDelay", 2 * 25), 1);
        assert_eq!(histograms.count("Extensions.NetworkDelay", 75), 1);
        assert_eq!(histograms.total("Extensions.NetworkDelay"), 3);
        assert_eq!(histograms.count("Extensions.NetworkDelayPercentage", 1), 1);
        assert_eq!(
            histograms.count("Extensions.NetworkDelayPercentage", 2 * 25),
            1
        );
        assert_eq!(histograms.count("Extensions.NetworkDelayPercentage", 75), 1);
        assert_eq!(histograms.total("Extensions.NetworkDelayPercentage"), 3);
        assert_eq!(
            histograms.count("Extensions.WebRequest.TotalRequestTime", 100),
            2
        );
        assert_eq!(
            histograms.count("Extensions.WebRequest.TotalRequestTime", 200),
            1
        );
        assert_eq!(
            histograms.total("Extensions.WebRequest.TotalRequestTime"),
            3
        );
        assert_eq!(
            histograms.count("Extensions.WebRequest.TotalBlockingRequestTime", 100),
            3
        );
        assert_eq!(
            histograms.total("Extensions.WebRequest.TotalBlockingRequestTime"),
            3
        );
        assert_eq!(
            histograms.count("Extensions.WebRequest.TotalExtraHeadersRequestTime", 200),
            1
        );
        assert_eq!(
            histograms.total("Extensions.WebRequest.TotalExtraHeadersRequestTime"),
            1
        );
        assert!(tracker.request_time_logs.is_empty());
    }

    #[test]
    fn second_start_time_is_ignored() {
        let mut tracker = ExtensionWebRequestTimeTracker::new();
        let start = TimeTicks::default();
        tracker.log_request_start_time(7, start, true, false);
        tracker.log_request_start_time(7, start + ms(50), false, true);
        let log = tracker.request_time_logs[&7];
        assert_eq!(log.request_start_time, start);
        assert!(log.has_listener);
        assert!(!log.has_extra_headers_listener);
    }

    #[test]
    fn dnr_evaluation_time_is_recorded_in_microseconds_too() {
        let histograms = Histograms::default();
        let mut tracker = ExtensionWebRequestTimeTracker::with_histograms(histograms.clone());
        let start = TimeTicks::default();
        tracker.log_request_start_time(1, start, false, false);
        tracker.increment_total_block_time(1, ms(5));
        tracker.log_before_request_dnr_start_time(1, start + ms(20));
        tracker.log_before_request_dnr_completion_time(1, start + ms(23));
        tracker.log_request_end_time(1, start + ms(100));
        assert_eq!(
            histograms
                .samples("Extensions.WebRequest.BeforeRequestDeclarativeNetRequestEvaluationTime"),
            vec![3]
        );
        assert_eq!(
            histograms.samples(
                "Extensions.WebRequest.BeforeRequestDeclarativeNetRequestEvaluationTimeInMicroseconds"
            ),
            vec![3000]
        );
    }

    #[test]
    fn short_requests_have_no_percentage() {
        let histograms = Histograms::default();
        let mut tracker = ExtensionWebRequestTimeTracker::with_histograms(histograms.clone());
        let start = TimeTicks::default();
        tracker.log_request_start_time(1, start, false, false);
        tracker.increment_total_block_time(1, ms(1));
        tracker.log_request_end_time(1, start + ms(9));
        assert_eq!(histograms.total("Extensions.NetworkDelayPercentage"), 0);
        assert_eq!(histograms.total("Extensions.NetworkDelay"), 1);
    }

    #[test]
    fn canceled_and_redirected_requests_are_forgotten() {
        let histograms = Histograms::default();
        let mut tracker = ExtensionWebRequestTimeTracker::with_histograms(histograms.clone());
        let start = TimeTicks::default();
        tracker.log_request_start_time(1, start, true, true);
        tracker.log_request_start_time(2, start, true, true);
        tracker.set_request_canceled(1);
        tracker.set_request_redirected(2);
        tracker.log_request_end_time(1, start + ms(100));
        tracker.log_request_end_time(2, start + ms(100));
        assert_eq!(
            histograms.total("Extensions.WebRequest.TotalRequestTime"),
            0
        );
    }

    #[test]
    #[should_panic]
    fn dnr_start_time_for_unknown_request_is_not_reached() {
        let mut tracker = ExtensionWebRequestTimeTracker::new();
        tracker.log_before_request_dnr_start_time(1, TimeTicks::default());
    }
}
