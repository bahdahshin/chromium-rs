// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/policy/reporting/arc_app_install_policy_data.{h,cc}`.
//!
//! The C++ reads `base::TimeTicks::Now()` in one place. Here the caller passes
//! the current time as `now`, so that tests can choose it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::sync::Mutex;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};

/// The histogram for the success rate of a policy.
pub const SUCCESS_RATE_HISTOGRAM: &str = "Arc.AppInstall.PolicySuccessRate";

/// A policy that gives up waiting for its packages after this time.
const TIMEOUT: TimeDelta = TimeDelta::from_minutes(30);

/// Guards the success-rate recording, as in C++.
static DATA_MUTEX: Mutex<()> = Mutex::new(());

/// The install state of one ARC app policy.
#[derive(Clone, Debug)]
pub struct ArcAppInstallPolicyData {
    /// Time this data was created. Unique across policies of one device.
    time_created: TimeTicks,
    /// Requested apps that are not installed yet.
    requested_apps_pending: RefCell<BTreeSet<String>>,
    /// Number of apps of this policy that have been installed.
    success_count: Cell<i64>,
    /// Total number of requested apps of this policy.
    requested_apps_total: i64,
    /// Whether the success rate has been recorded.
    is_success_rate_recorded: Cell<bool>,
}

impl ArcAppInstallPolicyData {
    /// # Panics
    ///
    /// Panics if the number of apps is zero, as the C++ CHECK does.
    pub fn new(
        time_created: TimeTicks,
        requested_apps_pending: &BTreeSet<String>,
        success_count: i64,
    ) -> Self {
        let num_total_apps = success_count + requested_apps_pending.len() as i64;
        assert!(num_total_apps != 0, "ArcAppInstallPolicyData without apps");
        Self {
            time_created,
            requested_apps_pending: RefCell::new(requested_apps_pending.clone()),
            success_count: Cell::new(success_count),
            requested_apps_total: num_total_apps,
            is_success_rate_recorded: Cell::new(false),
        }
    }

    /// `operator<`: compares the creation times, which are unique.
    pub fn less_than(&self, other: &Self) -> bool {
        self.time_created < other.time_created
    }

    /// Updates the data with the result of one package install. Returns true
    /// when the success rate was recorded.
    pub fn update_package_install_result(
        &self,
        histograms: &Histograms,
        now: TimeTicks,
        package: &str,
        success: bool,
    ) -> bool {
        if self.requested_apps_pending.borrow_mut().remove(package) && success {
            self.success_count.set(self.success_count.get() + 1);
        }
        self.maybe_record_success_rate(histograms, now)
    }

    /// Records the success rate if no package is pending or the data has timed
    /// out. Returns true when the metric was recorded (now or before).
    pub fn maybe_record_success_rate(&self, histograms: &Histograms, now: TimeTicks) -> bool {
        // A poisoned lock only means that another thread panicked while it held
        // the lock; the guard carries no data.
        let _lock = DATA_MUTEX
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.requested_apps_pending.borrow().is_empty() || now - self.time_created >= TIMEOUT {
            if !self.is_success_rate_recorded.get() {
                // The C++ casts the double quotient to an integer, which truncates.
                let rate = (self.success_count.get() as f64 / self.requested_apps_total as f64
                    * 100.0) as i64;
                histograms.record(SUCCESS_RATE_HISTOGRAM, rate);
                self.is_success_rate_recorded.set(true);
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKAGE_NAME: &str = "com.example.app";
    const PACKAGE_NAME2: &str = "com.example.app2";

    /// The reference time of the tests: `base::TimeTicks::Now()` of the C++.
    fn now() -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_hours(1)
    }

    /// `base::TimeTicks::Now() - base::Minutes(45)`.
    fn forty_five_minutes_ago() -> TimeTicks {
        now() - TimeDelta::from_minutes(45)
    }

    fn apps(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    /// `ArcAppInstallPolicyDataTest.InvalidConstruction`: the CHECK fails for no
    /// app at all.
    #[test]
    #[should_panic]
    fn invalid_construction() {
        ArcAppInstallPolicyData::new(now(), &BTreeSet::new(), 0);
    }

    /// `UpdatePackageInstallResult_HundredPercent`.
    #[test]
    fn update_package_install_result_hundred_percent() {
        let histograms = Histograms::default();
        let data = ArcAppInstallPolicyData::new(now(), &apps(&[PACKAGE_NAME, PACKAGE_NAME2]), 0);
        assert!(!data.update_package_install_result(&histograms, now(), PACKAGE_NAME, true));
        assert!(data.update_package_install_result(&histograms, now(), PACKAGE_NAME2, true));
        assert_eq!(vec![100], histograms.samples(SUCCESS_RATE_HISTOGRAM));
    }

    /// `UpdatePackageInstallResult_FiftyPercent`.
    #[test]
    fn update_package_install_result_fifty_percent() {
        let histograms = Histograms::default();
        let data = ArcAppInstallPolicyData::new(now(), &apps(&[PACKAGE_NAME, PACKAGE_NAME2]), 0);
        assert!(!data.update_package_install_result(&histograms, now(), PACKAGE_NAME, true));
        assert!(data.update_package_install_result(&histograms, now(), PACKAGE_NAME2, false));
        assert_eq!(vec![50], histograms.samples(SUCCESS_RATE_HISTOGRAM));
    }

    /// `UpdatePackageInstallResult_Timeout`.
    #[test]
    fn update_package_install_result_timeout() {
        let histograms = Histograms::default();
        let data =
            ArcAppInstallPolicyData::new(forty_five_minutes_ago(), &apps(&[PACKAGE_NAME]), 1);
        assert!(data.update_package_install_result(&histograms, now(), "not_pending", false));
        assert_eq!(vec![50], histograms.samples(SUCCESS_RATE_HISTOGRAM));
    }

    /// `MaybeRecordSuccessRate_Timeout`.
    #[test]
    fn maybe_record_success_rate_timeout() {
        let histograms = Histograms::default();
        let data = ArcAppInstallPolicyData::new(
            forty_five_minutes_ago(),
            &apps(&[PACKAGE_NAME, PACKAGE_NAME2]),
            0,
        );
        assert!(data.maybe_record_success_rate(&histograms, now()));
        assert_eq!(vec![0], histograms.samples(SUCCESS_RATE_HISTOGRAM));
    }

    /// `MaybeRecordSuccessRate_NoTimeout`.
    #[test]
    fn maybe_record_success_rate_no_timeout() {
        let histograms = Histograms::default();
        let data = ArcAppInstallPolicyData::new(now(), &apps(&[PACKAGE_NAME, PACKAGE_NAME2]), 0);
        assert!(!data.maybe_record_success_rate(&histograms, now()));
        assert_eq!(0, histograms.total(SUCCESS_RATE_HISTOGRAM));
    }

    #[test]
    fn less_than_uses_creation_time() {
        let a = ArcAppInstallPolicyData::new(now(), &apps(&["a"]), 0);
        let b = ArcAppInstallPolicyData::new(now() + TimeDelta::from_secs(1), &apps(&["a"]), 0);
        assert!(a.less_than(&b));
        assert!(!b.less_than(&a));
    }

    #[test]
    fn failed_install_does_not_count() {
        let histograms = Histograms::default();
        let data = ArcAppInstallPolicyData::new(now(), &apps(&["a", "b"]), 0);
        data.update_package_install_result(&histograms, now(), "a", false);
        data.update_package_install_result(&histograms, now(), "b", true);
        assert_eq!(vec![50], histograms.samples(SUCCESS_RATE_HISTOGRAM));
    }
}
