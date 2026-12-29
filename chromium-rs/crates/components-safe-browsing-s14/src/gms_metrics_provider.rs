// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/gms_metrics_provider.{h,cc}`.
//!
//! `base::android::device_info` is Android only and not in any crate, so the
//! version comes from a [`DeviceInfo`] trait. The C++ class is used only on
//! Android; the file has no preprocessor condition, so it is ported as is.

use chromium_base::metrics::Histograms;
use chromium_base::strings::string_to_int;
use components_metrics_s1::metrics_provider::MetricsProvider;

/// The part of `base::android::device_info` that the provider reads.
pub trait DeviceInfo {
    /// `gms_version_code()`: the version code of Google Play Services, as text.
    /// This is the C++ virtual `GetGMSVersion()`.
    fn gms_version_code(&self) -> String;
}

/// The values of the `Android.PlayServices.ShortVersion` histogram that are
/// not a version: not installed, not parsable, and out of range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GmsShortVersionCode {
    NotInstalled = 0,
    NotParsable = 1,
    OutOfRange = 2,
}

/// Minimum valid GMS Core version.
const MINIMUM_VERSION: i32 = 200302000;

/// Maximum valid GMS Core version.
const MAX_VALID_VERSION: i32 = 301200000;

/// `metrics::GmsMetricsProvider`: the version of Google Play Services.
pub struct GmsMetricsProvider {
    emitted: bool,
    device_info: Box<dyn DeviceInfo>,
    histograms: Histograms,
}

impl GmsMetricsProvider {
    /// Creates the provider. `device_info` gives the GMS version, and
    /// `histograms` receives `base::UmaHistogramSparse`.
    pub fn new(device_info: Box<dyn DeviceInfo>, histograms: Histograms) -> Self {
        Self {
            emitted: false,
            device_info,
            histograms,
        }
    }

    /// `RecordGMSCoreVersionCode`.
    fn record_gms_core_version_code(&self, version: i32) {
        self.histograms
            .record("Android.PlayServices.ShortVersion", i64::from(version));
    }

    fn record_code(&self, code: GmsShortVersionCode) {
        self.record_gms_core_version_code(code as i32);
    }
}

impl MetricsProvider for GmsMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    /// `ProvideHistograms()`. It always returns true.
    fn provide_histograms(&mut self) -> bool {
        let Some(current_gms_core_version) =
            string_to_int::<i32>(&self.device_info.gms_version_code())
        else {
            self.record_code(GmsShortVersionCode::NotParsable);
            return true;
        };

        if current_gms_core_version == 0 {
            self.record_code(GmsShortVersionCode::NotInstalled);
            return true;
        }

        // Get rid of old versions and garbage.
        if !(MINIMUM_VERSION..=MAX_VALID_VERSION).contains(&current_gms_core_version) {
            self.record_code(GmsShortVersionCode::OutOfRange);
            return true;
        }

        // The first four digits are the year and the week.
        let year_weak_code = current_gms_core_version / 100000;

        // The following two digits are the build version. A version of 12 or
        // more is a stable release.
        let is_stable_release = i32::from(((current_gms_core_version / 1000) % 100) >= 12);

        // Logs the version in a YYWWV format: 24031 is a 2024 week 03 stable
        // release.
        self.record_gms_core_version_code(year_weak_code * 10 + is_stable_release);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// A device info with a version that the test sets.
    #[derive(Clone, Default)]
    struct MockedGmsVersion(Rc<RefCell<String>>);

    impl DeviceInfo for MockedGmsVersion {
        fn gms_version_code(&self) -> String {
            self.0.borrow().clone()
        }
    }

    const HISTOGRAM: &str = "Android.PlayServices.ShortVersion";

    /// Sets the version and runs `provide_histograms`.
    fn provide(provider: &mut GmsMetricsProvider, version: &MockedGmsVersion, text: &str) -> bool {
        *version.0.borrow_mut() = text.to_owned();
        provider.provide_histograms()
    }

    fn setup() -> (GmsMetricsProvider, MockedGmsVersion, Histograms) {
        let version = MockedGmsVersion::default();
        let histograms = Histograms::default();
        let provider = GmsMetricsProvider::new(Box::new(version.clone()), histograms.clone());
        (provider, version, histograms)
    }

    #[test]
    fn test_metrics_reported_correctly() {
        let (mut provider, version, histograms) = setup();
        assert!(provide(&mut provider, &version, "234012000"));
        assert_eq!(histograms.count(HISTOGRAM, 23401), 1);
        assert_eq!(histograms.total(HISTOGRAM), 1);

        assert!(provide(&mut provider, &version, "234016000"));
        assert_eq!(histograms.count(HISTOGRAM, 23401), 2);

        assert!(provide(&mut provider, &version, "234082000"));
        assert_eq!(histograms.count(HISTOGRAM, 23401), 3);
        assert_eq!(histograms.total(HISTOGRAM), 3);
    }

    #[test]
    fn test_metrics_reported_correctly_for_beta() {
        let (mut provider, version, histograms) = setup();
        assert!(provide(&mut provider, &version, "234002000"));
        assert_eq!(histograms.count(HISTOGRAM, 23400), 1);

        assert!(provide(&mut provider, &version, "234008000"));
        assert_eq!(histograms.count(HISTOGRAM, 23400), 2);

        assert!(provide(&mut provider, &version, "234010000"));
        assert_eq!(histograms.count(HISTOGRAM, 23400), 3);
        assert_eq!(histograms.total(HISTOGRAM), 3);
    }

    #[test]
    fn test_gms_not_installed() {
        let (mut provider, version, histograms) = setup();
        assert!(provide(&mut provider, &version, "0"));
        assert_eq!(histograms.count(HISTOGRAM, 0), 1);
        assert_eq!(histograms.total(HISTOGRAM), 1);
    }

    #[test]
    fn test_gms_version_invalid() {
        let (mut provider, version, histograms) = setup();
        assert!(provide(&mut provider, &version, "aaaa"));
        assert_eq!(histograms.count(HISTOGRAM, 1), 1);
        assert_eq!(histograms.total(HISTOGRAM), 1);
    }

    #[test]
    fn test_gms_version_out_of_range() {
        let (mut provider, version, histograms) = setup();
        assert!(provide(&mut provider, &version, "11111"));
        assert_eq!(histograms.count(HISTOGRAM, 2), 1);

        assert!(provide(&mut provider, &version, "999999999"));
        assert_eq!(histograms.count(HISTOGRAM, 2), 2);
        assert_eq!(histograms.total(HISTOGRAM), 2);
    }
}
