// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/arc/arc_app_metrics_util.{h,cc}`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;

use crate::arc_app_metrics_data::ArcAppMetricsData;
use crate::metrics_env::{system_clock, uma_histograms};

const MANUAL_INSTALL_HISTOGRAM_BASE: &str = "Arc.AppInstall.Manual.InitialSession.";

const POLICY_INSTALL_HISTOGRAM_BASE: &str = "Arc.AppInstall.Policy.InitialSession.";

/// Keeps the install metrics of the apps installed by policy and of the apps
/// installed manually, in the initial session.
pub struct ArcAppMetricsUtil {
    manual_install_data: ArcAppMetricsData,
    policy_install_data: ArcAppMetricsData,
}

impl Default for ArcAppMetricsUtil {
    fn default() -> Self {
        Self::new()
    }
}

impl ArcAppMetricsUtil {
    /// Records to the histograms of this thread, with the operating system's
    /// clock.
    pub fn new() -> Self {
        Self::with_dependencies(system_clock(), uma_histograms())
    }

    /// Takes the clock and the histograms, for tests and for callers that have
    /// their own.
    pub fn with_dependencies(clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            manual_install_data: ArcAppMetricsData::with_dependencies(
                MANUAL_INSTALL_HISTOGRAM_BASE,
                Rc::clone(&clock),
                histograms.clone(),
            ),
            policy_install_data: ArcAppMetricsData::with_dependencies(
                POLICY_INSTALL_HISTOGRAM_BASE,
                clock,
                histograms,
            ),
        }
    }

    /// Records the install start time for a specific app.
    pub fn record_app_install_start_time(&mut self, app_name: &str, is_controlled_by_policy: bool) {
        if is_controlled_by_policy {
            self.policy_install_data
                .record_app_install_start_time(app_name);
        } else {
            self.manual_install_data
                .record_app_install_start_time(app_name);
        }
    }

    /// Reports install time delta for an app to UMA.
    pub fn maybe_report_install_time_delta(
        &mut self,
        app_name: &str,
        is_controlled_by_policy: bool,
    ) {
        if is_controlled_by_policy {
            self.policy_install_data
                .maybe_report_install_time_delta(app_name);
        } else {
            self.manual_install_data
                .maybe_report_install_time_delta(app_name);
        }
    }

    /// Reports the number of incomplete app installs to UMA.
    pub fn report_metrics(&mut self) {
        self.policy_install_data.report_metrics();
        self.manual_install_data.report_metrics();
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TestClock;

    use super::*;

    const PACKAGE_NAME: &str = "com.example.app";
    const PACKAGE_NAME2: &str = "com.example.app2";

    const MANUAL_TIME_DELTA_HISTOGRAM: &str = "Arc.AppInstall.Manual.InitialSession.TimeDelta";
    const MANUAL_APPS_INCOMPLETE_HISTOGRAM: &str =
        "Arc.AppInstall.Manual.InitialSession.NumAppsIncomplete";
    const MANUAL_APPS_REQUESTED_HISTOGRAM: &str =
        "Arc.AppInstall.Manual.InitialSession.NumAppsRequested";

    const POLICY_TIME_DELTA_HISTOGRAM: &str = "Arc.AppInstall.Policy.InitialSession.TimeDelta";
    const POLICY_APPS_INCOMPLETE_HISTOGRAM: &str =
        "Arc.AppInstall.Policy.InitialSession.NumAppsIncomplete";
    const POLICY_APPS_REQUESTED_HISTOGRAM: &str =
        "Arc.AppInstall.Policy.InitialSession.NumAppsRequested";

    struct Fixture {
        histograms: Histograms,
        util: ArcAppMetricsUtil,
    }

    impl Fixture {
        fn new() -> Self {
            let histograms = Histograms::default();
            let util = ArcAppMetricsUtil::with_dependencies(
                Rc::new(TestClock::default()),
                histograms.clone(),
            );
            Self { histograms, util }
        }
    }

    #[test]
    fn record_time_after_policy_install() {
        let mut f = Fixture::new();
        f.util.record_app_install_start_time(PACKAGE_NAME, true);
        f.util.maybe_report_install_time_delta(PACKAGE_NAME, true);
        assert_eq!(1, f.histograms.total(POLICY_TIME_DELTA_HISTOGRAM));
        assert_eq!(0, f.histograms.total(MANUAL_TIME_DELTA_HISTOGRAM));
    }

    #[test]
    fn record_time_after_manual_install() {
        let mut f = Fixture::new();
        f.util.record_app_install_start_time(PACKAGE_NAME, false);
        f.util.maybe_report_install_time_delta(PACKAGE_NAME, false);
        assert_eq!(0, f.histograms.total(POLICY_TIME_DELTA_HISTOGRAM));
        assert_eq!(1, f.histograms.total(MANUAL_TIME_DELTA_HISTOGRAM));
    }

    #[test]
    fn record_install_counts_after_both_installs() {
        let mut f = Fixture::new();
        f.util.record_app_install_start_time(PACKAGE_NAME, true);
        f.util.maybe_report_install_time_delta(PACKAGE_NAME, true);

        f.util.record_app_install_start_time(PACKAGE_NAME2, false);
        f.util.maybe_report_install_time_delta(PACKAGE_NAME2, false);

        f.util.report_metrics();
        assert_eq!(1, f.histograms.total(POLICY_APPS_INCOMPLETE_HISTOGRAM));
        assert_eq!(1, f.histograms.total(POLICY_APPS_REQUESTED_HISTOGRAM));
        assert_eq!(1, f.histograms.total(MANUAL_APPS_INCOMPLETE_HISTOGRAM));
        assert_eq!(1, f.histograms.total(MANUAL_APPS_REQUESTED_HISTOGRAM));
    }
}
