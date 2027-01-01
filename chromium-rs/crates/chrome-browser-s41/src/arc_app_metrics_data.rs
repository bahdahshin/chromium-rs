// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/arc/arc_app_metrics_data.{h,cc}`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};

use crate::metrics_env::{system_clock, uma_histograms};

/// Install times of the apps that were requested in the initial session, and the
/// histograms that are recorded for them. The names of the histograms start with
/// `histogram_base`.
pub struct ArcAppMetricsData {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    install_start_time_map: BTreeMap<String, TimeTicks>,
    num_requests: i32,
    histogram_base: String,
}

impl ArcAppMetricsData {
    /// Records to the histograms of this thread, with the operating system's
    /// clock.
    pub fn new(histogram_base: &str) -> Self {
        Self::with_dependencies(histogram_base, system_clock(), uma_histograms())
    }

    /// Takes the clock and the histograms, for tests and for callers that have
    /// their own.
    pub fn with_dependencies(
        histogram_base: &str,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        Self {
            clock,
            histograms,
            install_start_time_map: BTreeMap::new(),
            num_requests: 0,
            histogram_base: histogram_base.to_owned(),
        }
    }

    /// Records the install start time for a specific app.
    pub fn record_app_install_start_time(&mut self, app_name: &str) {
        self.install_start_time_map
            .insert(app_name.to_owned(), self.clock.now_ticks());
        self.num_requests += 1;
    }

    /// Reports install time delta for an app to UMA.
    pub fn maybe_report_install_time_delta(&mut self, app_name: &str) {
        let Some(start) = self.install_start_time_map.get(app_name).copied() else {
            return;
        };

        let time_delta = self.clock.now_ticks() - start;
        // `UmaHistogramLongTimes` records milliseconds.
        self.histograms.record(
            &format!("{}TimeDelta", self.histogram_base),
            time_delta.in_millis(),
        );
        self.install_start_time_map.remove(app_name);
    }

    /// Reports the number of incomplete app installs to UMA.
    pub fn report_metrics(&mut self) {
        if self.num_requests > 0 {
            self.histograms.record(
                &format!("{}NumAppsIncomplete", self.histogram_base),
                i64::try_from(self.install_start_time_map.len()).unwrap_or(i64::MAX),
            );
        }

        self.histograms.record(
            &format!("{}NumAppsRequested", self.histogram_base),
            i64::from(self.num_requests),
        );
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{TestClock, TimeDelta};

    use super::*;

    const PACKAGE_NAME: &str = "com.example.app";
    const PACKAGE_NAME2: &str = "com.example.app2";
    const HISTOGRAM_BASE: &str = "Arc.Test.Histogram.";
    const TEST_TIME_DELTA_HISTOGRAM: &str = "Arc.Test.Histogram.TimeDelta";
    const TEST_APPS_INCOMPLETE_HISTOGRAM: &str = "Arc.Test.Histogram.NumAppsIncomplete";
    const TEST_APPS_REQUESTED_HISTOGRAM: &str = "Arc.Test.Histogram.NumAppsRequested";

    struct Fixture {
        clock: TestClock,
        histograms: Histograms,
        data: ArcAppMetricsData,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = TestClock::default();
            let histograms = Histograms::default();
            let data = ArcAppMetricsData::with_dependencies(
                HISTOGRAM_BASE,
                Rc::new(clock.clone()),
                histograms.clone(),
            );
            Self {
                clock,
                histograms,
                data,
            }
        }
    }

    #[test]
    fn do_not_record_time_delta_when_no_start_exists() {
        let mut f = Fixture::new();
        f.data.maybe_report_install_time_delta(PACKAGE_NAME);
        assert_eq!(0, f.histograms.total(TEST_TIME_DELTA_HISTOGRAM));
    }

    #[test]
    fn do_not_record_incomplete_when_no_installs_requested() {
        let mut f = Fixture::new();
        f.data.report_metrics();
        assert_eq!(0, f.histograms.total(TEST_APPS_INCOMPLETE_HISTOGRAM));
        assert_eq!(vec![0], f.histograms.samples(TEST_APPS_REQUESTED_HISTOGRAM));
    }

    #[test]
    fn record_correct_time_delta_for_one_package() {
        let mut f = Fixture::new();
        let expected_time = TimeDelta::from_minutes(1);
        f.data.record_app_install_start_time(PACKAGE_NAME);
        f.clock.advance(expected_time);
        f.data.maybe_report_install_time_delta(PACKAGE_NAME);
        assert_eq!(
            vec![expected_time.in_millis()],
            f.histograms.samples(TEST_TIME_DELTA_HISTOGRAM)
        );
    }

    #[test]
    fn record_correct_time_delta_for_two_packages() {
        let mut f = Fixture::new();
        f.data.record_app_install_start_time(PACKAGE_NAME);
        f.clock.advance(TimeDelta::from_minutes(1));
        f.data.record_app_install_start_time(PACKAGE_NAME2);
        f.clock.advance(TimeDelta::from_minutes(1));

        f.data.maybe_report_install_time_delta(PACKAGE_NAME);
        f.data.maybe_report_install_time_delta(PACKAGE_NAME2);

        assert_eq!(2, f.histograms.total(TEST_TIME_DELTA_HISTOGRAM));
        assert_eq!(
            1,
            f.histograms.count(
                TEST_TIME_DELTA_HISTOGRAM,
                TimeDelta::from_minutes(1).in_millis()
            )
        );
        assert_eq!(
            1,
            f.histograms.count(
                TEST_TIME_DELTA_HISTOGRAM,
                TimeDelta::from_minutes(2).in_millis()
            )
        );
    }

    #[test]
    fn record_zero_incomplete_installs() {
        let mut f = Fixture::new();
        f.data.record_app_install_start_time(PACKAGE_NAME);
        f.data.maybe_report_install_time_delta(PACKAGE_NAME);
        f.data.report_metrics();

        assert_eq!(
            vec![0],
            f.histograms.samples(TEST_APPS_INCOMPLETE_HISTOGRAM)
        );
        assert_eq!(vec![1], f.histograms.samples(TEST_APPS_REQUESTED_HISTOGRAM));
    }

    #[test]
    fn record_one_incomplete_install() {
        let mut f = Fixture::new();
        f.data.record_app_install_start_time(PACKAGE_NAME);
        f.data.record_app_install_start_time(PACKAGE_NAME2);
        f.data.maybe_report_install_time_delta(PACKAGE_NAME);
        f.data.report_metrics();

        assert_eq!(
            vec![1],
            f.histograms.samples(TEST_APPS_INCOMPLETE_HISTOGRAM)
        );
        assert_eq!(vec![2], f.histograms.samples(TEST_APPS_REQUESTED_HISTOGRAM));
    }

    #[test]
    fn record_two_incomplete_installs() {
        let mut f = Fixture::new();
        f.data.record_app_install_start_time(PACKAGE_NAME);
        f.data.record_app_install_start_time(PACKAGE_NAME2);
        f.data.report_metrics();

        assert_eq!(
            vec![2],
            f.histograms.samples(TEST_APPS_INCOMPLETE_HISTOGRAM)
        );
        assert_eq!(vec![2], f.histograms.samples(TEST_APPS_REQUESTED_HISTOGRAM));
    }
}
