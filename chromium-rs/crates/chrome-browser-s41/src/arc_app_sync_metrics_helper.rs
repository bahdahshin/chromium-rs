// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/arc/arc_app_sync_metrics_helper.{h,cc}`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::metrics_env::{system_clock, uma_histograms};

const HISTOGRAM_NAME_BASE: &str = "Arc.AppSync.InitialSession.";

/// Converts a `uint64_t` to the `int` that the C++ passes to the histogram
/// functions: the low 32 bits, read as a signed number.
fn uint64_as_int(value: u64) -> i64 {
    i64::from((value as u32) as i32)
}

/// Records the metrics of the app sync at the start of the initial session.
pub struct ArcAppSyncMetricsHelper {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    time_sync_started: TimeTicks,
    time_last_install_finished: TimeTicks,
    num_installed_apps: u64,
    num_expected_apps: u64,
}

impl Default for ArcAppSyncMetricsHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl ArcAppSyncMetricsHelper {
    /// Records to the histograms of this thread, with the operating system's
    /// clock.
    pub fn new() -> Self {
        Self::with_dependencies(system_clock(), uma_histograms())
    }

    /// Takes the clock and the histograms, for tests and for callers that have
    /// their own.
    pub fn with_dependencies(clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            clock,
            histograms,
            time_sync_started: TimeTicks::default(),
            time_last_install_finished: TimeTicks::default(),
            num_installed_apps: 0,
            num_expected_apps: 0,
        }
    }

    fn name(&self, suffix: &str) -> String {
        format!("{HISTOGRAM_NAME_BASE}{suffix}")
    }

    /// Sets `time_sync_started` to current time.
    pub fn set_time_sync_started(&mut self) {
        self.time_sync_started = self.clock.now_ticks();
        self.time_last_install_finished = self.time_sync_started;
    }

    /// When an app is installed, count of installed apps is incremented,
    /// the current time is saved, and app size is recorded in UMA.
    pub fn on_app_installed(&mut self, app_size_in_bytes: Option<u64>) {
        self.time_last_install_finished = self.clock.now_ticks();
        self.num_installed_apps += 1;

        if let Some(bytes) = app_size_in_bytes {
            // The size is converted to megabytes, rounding down.
            let megabytes = bytes / (1000 * 1000);
            self.histograms
                .record(&self.name("InstalledAppSize"), uint64_as_int(megabytes));
        }
    }

    /// Sets `num_expected_apps` and records the count in UMA.
    pub fn set_and_record_num_expected_apps(&mut self, num_expected_apps: u64) {
        self.num_expected_apps = num_expected_apps;
        self.histograms.record(
            &self.name("NumAppsExpected"),
            uint64_as_int(self.num_expected_apps),
        );
    }

    /// Records the remaining metrics in UMA.
    pub fn record_metrics(&mut self) {
        if self.time_sync_started != self.time_last_install_finished {
            let latency: TimeDelta = self.time_last_install_finished - self.time_sync_started;
            self.histograms
                .record(&self.name("Latency"), latency.in_secs_floored());
        }

        self.histograms.record(
            &self.name("NumAppsInstalled"),
            uint64_as_int(self.num_installed_apps),
        );
        // The difference wraps when more apps were installed than expected.
        // The C++ passes it as an `int`, which keeps the low 32 bits.
        self.histograms.record(
            &self.name("NumAppsNotInstalled"),
            uint64_as_int(self.num_expected_apps.wrapping_sub(self.num_installed_apps)),
        );
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TestClock;

    use super::*;

    const LATENCY_HISTOGRAM_NAME: &str = "Arc.AppSync.InitialSession.Latency";
    const EXPECTED_APP_HISTOGRAM_NAME: &str = "Arc.AppSync.InitialSession.NumAppsExpected";
    const INSTALLED_APP_HISTOGRAM_NAME: &str = "Arc.AppSync.InitialSession.NumAppsInstalled";
    const NOT_INSTALLED_APP_HISTOGRAM_NAME: &str = "Arc.AppSync.InitialSession.NumAppsNotInstalled";
    const INSTALLED_APP_SIZE_HISTOGRAM_NAME: &str = "Arc.AppSync.InitialSession.InstalledAppSize";

    const TEST_APP_SIZE_IN_BYTES: u64 = 2048000;
    const TEST_APP_SIZE_IN_MB: i64 = (TEST_APP_SIZE_IN_BYTES / (1000 * 1000)) as i64;

    struct Fixture {
        clock: TestClock,
        histograms: Histograms,
        helper: ArcAppSyncMetricsHelper,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = TestClock::default();
            let histograms = Histograms::default();
            let helper = ArcAppSyncMetricsHelper::with_dependencies(
                Rc::new(clock.clone()),
                histograms.clone(),
            );
            Self {
                clock,
                histograms,
                helper,
            }
        }
    }

    #[test]
    fn one_app_expected_and_not_downloaded_then_dont_record_latency() {
        let mut f = Fixture::new();
        f.helper.set_time_sync_started();
        f.helper.set_and_record_num_expected_apps(1);
        f.helper.record_metrics();

        assert_eq!(
            vec![1],
            f.histograms.samples(NOT_INSTALLED_APP_HISTOGRAM_NAME)
        );
        assert_eq!(vec![0], f.histograms.samples(INSTALLED_APP_HISTOGRAM_NAME));
        assert_eq!(vec![1], f.histograms.samples(EXPECTED_APP_HISTOGRAM_NAME));
        assert_eq!(0, f.histograms.total(LATENCY_HISTOGRAM_NAME));
    }

    #[test]
    fn one_app_expected_and_downloaded() {
        let mut f = Fixture::new();
        let expected_latency = TimeDelta::from_minutes(1);
        f.helper.set_time_sync_started();
        f.helper.set_and_record_num_expected_apps(1);
        f.clock.advance(expected_latency);
        f.helper.on_app_installed(Some(TEST_APP_SIZE_IN_BYTES));
        f.helper.record_metrics();

        assert_eq!(
            vec![0],
            f.histograms.samples(NOT_INSTALLED_APP_HISTOGRAM_NAME)
        );
        assert_eq!(vec![1], f.histograms.samples(INSTALLED_APP_HISTOGRAM_NAME));
        assert_eq!(vec![1], f.histograms.samples(EXPECTED_APP_HISTOGRAM_NAME));
        assert_eq!(
            vec![expected_latency.in_secs_floored()],
            f.histograms.samples(LATENCY_HISTOGRAM_NAME)
        );
    }

    #[test]
    fn two_apps_expected_and_one_downloaded() {
        let mut f = Fixture::new();
        let expected_latency = TimeDelta::from_minutes(5);
        f.helper.set_time_sync_started();
        f.helper.set_and_record_num_expected_apps(2);
        f.clock.advance(expected_latency);
        f.helper.on_app_installed(Some(TEST_APP_SIZE_IN_BYTES));
        f.helper.record_metrics();

        assert_eq!(
            vec![1],
            f.histograms.samples(NOT_INSTALLED_APP_HISTOGRAM_NAME)
        );
        assert_eq!(vec![1], f.histograms.samples(INSTALLED_APP_HISTOGRAM_NAME));
        assert_eq!(vec![2], f.histograms.samples(EXPECTED_APP_HISTOGRAM_NAME));
        assert_eq!(
            vec![expected_latency.in_secs_floored()],
            f.histograms.samples(LATENCY_HISTOGRAM_NAME)
        );
    }

    #[test]
    fn three_apps_expected_and_downloaded_then_record_total_latency() {
        let mut f = Fixture::new();
        let num_expected_apps: u64 = 3;
        let latency_per_app = TimeDelta::from_minutes(1);
        f.helper.set_time_sync_started();
        f.helper.set_and_record_num_expected_apps(num_expected_apps);
        for _ in 0..num_expected_apps {
            f.clock.advance(latency_per_app);
            f.helper.on_app_installed(Some(TEST_APP_SIZE_IN_BYTES));
        }
        f.helper.record_metrics();
        let expected_latency = TimeDelta::from_minutes(3);

        assert_eq!(
            vec![0],
            f.histograms.samples(NOT_INSTALLED_APP_HISTOGRAM_NAME)
        );
        assert_eq!(vec![3], f.histograms.samples(INSTALLED_APP_HISTOGRAM_NAME));
        assert_eq!(vec![3], f.histograms.samples(EXPECTED_APP_HISTOGRAM_NAME));
        assert_eq!(
            vec![expected_latency.in_secs_floored()],
            f.histograms.samples(LATENCY_HISTOGRAM_NAME)
        );
    }

    #[test]
    fn do_not_record_installed_app_size() {
        let mut f = Fixture::new();
        f.helper.on_app_installed(None);
        assert_eq!(0, f.histograms.total(INSTALLED_APP_SIZE_HISTOGRAM_NAME));
    }

    #[test]
    fn record_installed_app_size_for_one_app() {
        let mut f = Fixture::new();
        f.helper.on_app_installed(Some(TEST_APP_SIZE_IN_BYTES));
        assert_eq!(
            vec![TEST_APP_SIZE_IN_MB],
            f.histograms.samples(INSTALLED_APP_SIZE_HISTOGRAM_NAME)
        );
    }

    #[test]
    fn record_installed_app_size_for_two_apps() {
        let mut f = Fixture::new();
        let test_app_size_bytes: u64 = 2048000000;
        f.helper.on_app_installed(Some(TEST_APP_SIZE_IN_BYTES));
        assert_eq!(
            vec![TEST_APP_SIZE_IN_MB],
            f.histograms.samples(INSTALLED_APP_SIZE_HISTOGRAM_NAME)
        );

        f.helper.on_app_installed(Some(test_app_size_bytes));
        assert_eq!(
            1,
            f.histograms.count(
                INSTALLED_APP_SIZE_HISTOGRAM_NAME,
                (test_app_size_bytes / (1000 * 1000)) as i64
            )
        );
        assert_eq!(2, f.histograms.total(INSTALLED_APP_SIZE_HISTOGRAM_NAME));
    }

    #[test]
    fn not_installed_is_the_low_bits_of_the_wrapped_difference() {
        let mut f = Fixture::new();
        f.helper.set_time_sync_started();
        f.helper.set_and_record_num_expected_apps(1);
        f.helper.on_app_installed(None);
        f.helper.on_app_installed(None);
        f.helper.record_metrics();
        // 1 - 2 wraps to u64::MAX, which the C++ `int` sample reads as -1.
        assert_eq!(
            vec![-1],
            f.histograms.samples(NOT_INSTALLED_APP_HISTOGRAM_NAME)
        );
        assert_eq!(vec![2], f.histograms.samples(INSTALLED_APP_HISTOGRAM_NAME));
    }
}
