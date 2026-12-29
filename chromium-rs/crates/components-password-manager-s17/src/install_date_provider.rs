// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/install_date_provider.{h,cc}`.
//!
//! The install date is kept in Local State and is set by the
//! `MetricsStateManager`. This provider only copies it into the system profile.

use chromium_base::time::TimeDelta;
use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_metrics_s4::early_safe_metrics_provider::EarlySafeMetricsProvider;
use components_prefs_s2::pref_service::PrefService;

/// `metrics::prefs::kInstallDate`.
pub const INSTALL_DATE_PREF: &str = "uninstall_metrics.installation_date2";

/// Granularity to round the install date down to before recording it in
/// `SystemProfileProto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Granularity {
    /// Round down to the start of the UTC hour.
    Hour,
    /// Round down to the start of the UTC day.
    Day,
}

/// The part of Local State that the provider reads.
pub trait InstallDatePrefs {
    /// `PrefService::GetInt64`.
    fn get_int64(&self, path: &str) -> i64;
}

impl InstallDatePrefs for PrefService {
    fn get_int64(&self, path: &str) -> i64 {
        PrefService::get_int64(self, path)
    }
}

/// Provides the install date.
pub struct InstallDateProvider<'a, P: InstallDatePrefs = PrefService> {
    local_state: &'a P,
    granularity: Granularity,
    /// The C++ `emitted_` member of `MetricsProvider`.
    emitted: bool,
}

impl<'a, P: InstallDatePrefs> InstallDateProvider<'a, P> {
    pub fn new(local_state: &'a P, granularity: Granularity) -> Self {
        Self {
            local_state,
            granularity,
            emitted: false,
        }
    }
}

/// Rounds a timestamp measured in seconds since epoch down to the given
/// granularity in seconds.
fn round_seconds_to_granularity(time_in_seconds: i64, granularity_seconds: i64) -> i64 {
    time_in_seconds - (time_in_seconds % granularity_seconds)
}

impl<P: InstallDatePrefs> MetricsProvider for InstallDateProvider<'_, P> {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    fn provide_system_profile_metrics(&mut self, system_profile_proto: &mut SystemProfileProto) {
        let install_date = self.local_state.get_int64(INSTALL_DATE_PREF);
        // Negative timestamps are invalid (pre-1970) and C++ `%` truncates toward
        // zero instead of flooring, so omit them rather than recording bogus values.
        if install_date < 0 {
            return;
        }
        let granularity_seconds = match self.granularity {
            Granularity::Hour => TimeDelta::from_hours(1).in_secs(),
            Granularity::Day => TimeDelta::from_days(1).in_secs(),
        };
        system_profile_proto.install_date = Some(round_seconds_to_granularity(
            install_date,
            granularity_seconds,
        ));
    }
}

impl<P: InstallDatePrefs> EarlySafeMetricsProvider for InstallDateProvider<'_, P> {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Local State with only the install date.
    #[derive(Default)]
    struct FakePrefs {
        install_date: Cell<i64>,
    }

    impl InstallDatePrefs for FakePrefs {
        fn get_int64(&self, path: &str) -> i64 {
            assert_eq!(path, INSTALL_DATE_PREF);
            self.install_date.get()
        }
    }

    fn provide(
        prefs: &FakePrefs,
        granularity: Granularity,
        install_date: i64,
    ) -> SystemProfileProto {
        prefs.install_date.set(install_date);
        let mut provider = InstallDateProvider::new(prefs, granularity);
        let mut system_profile = SystemProfileProto::default();
        provider.provide_system_profile_metrics(&mut system_profile);
        system_profile
    }

    #[test]
    fn rounds_down_to_hour() {
        let prefs = FakePrefs::default();
        assert_eq!(
            provide(&prefs, Granularity::Hour, 123456).install_date,
            Some(122400)
        );
        assert_eq!(
            provide(&prefs, Granularity::Hour, 7200).install_date,
            Some(7200)
        );
        assert_eq!(provide(&prefs, Granularity::Hour, 0).install_date, Some(0));
    }

    #[test]
    fn rounds_down_to_utc_day() {
        let prefs = FakePrefs::default();
        assert_eq!(
            provide(&prefs, Granularity::Day, 123456).install_date,
            Some(86400)
        );
        // One second before the next UTC day boundary.
        assert_eq!(
            provide(&prefs, Granularity::Day, 172799).install_date,
            Some(86400)
        );
        // Exact UTC day boundary.
        assert_eq!(
            provide(&prefs, Granularity::Day, 172800).install_date,
            Some(172800)
        );
        assert_eq!(provide(&prefs, Granularity::Day, 0).install_date, Some(0));
    }

    #[test]
    fn omits_negative_timestamp() {
        let prefs = FakePrefs::default();
        for granularity in [Granularity::Hour, Granularity::Day] {
            for negative in [-1, -3600, -86400] {
                assert_eq!(provide(&prefs, granularity, negative).install_date, None);
            }
        }
    }
}
