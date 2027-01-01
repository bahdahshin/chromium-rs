// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/web_applications/scheduler/manifest_silent_update_result.{h,cc}`:
//! the result of a silent manifest update check.

use std::fmt;

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};

use crate::base_support::debug_string;

/// `web_app::ManifestSilentUpdateCheckResult`. The values are stored in
/// histograms, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ManifestSilentUpdateCheckResult {
    AppUpdateFailedDuringInstall = 1,
    SystemShutdown = 2,
    AppSilentlyUpdated = 3,
    AppUpToDate = 4,
    IconReadFromDiskFailed = 5,
    WebContentsWasDestroyed = 6,
    AppOnlyHasSecurityUpdate = 7,
    AppHasNonSecurityAndSecurityChanges = 8,
    PendingIconWriteToDiskFailed = 9,
    InvalidManifest = 10,
    InvalidPendingUpdateInfo = 11,
    UserNavigated = 12,
    ManifestToWebAppInstallInfoError = 13,
    AppHasSecurityUpdateDueToThrottle = 14,
    AppNotAllowedToUpdate = 15,
    AppSilentlyUpdatedDueToSmallIconComparison = 16,
}

impl ManifestSilentUpdateCheckResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AppSilentlyUpdatedDueToSmallIconComparison;

    /// The name that `operator<<` writes, which is the C++ name.
    pub fn name(self) -> &'static str {
        match self {
            Self::AppUpdateFailedDuringInstall => "kAppUpdateFailedDuringInstall",
            Self::SystemShutdown => "kSystemShutdown",
            Self::AppSilentlyUpdated => "kAppSilentlyUpdated",
            Self::AppUpToDate => "kAppUpToDate",
            Self::IconReadFromDiskFailed => "kIconReadFromDiskFailed",
            Self::WebContentsWasDestroyed => "kWebContentsWasDestroyed",
            Self::AppOnlyHasSecurityUpdate => "kAppOnlyHasSecurityUpdate",
            Self::AppHasNonSecurityAndSecurityChanges => "kAppHasNonSecurityAndSecurityChanges",
            Self::PendingIconWriteToDiskFailed => "kPendingIconWriteToDiskFailed",
            Self::InvalidManifest => "kInvalidManifest",
            Self::InvalidPendingUpdateInfo => "kInvalidPendingUpdateInfo",
            Self::UserNavigated => "kUserNavigated",
            Self::ManifestToWebAppInstallInfoError => "kManifestToWebAppInstallInfoError",
            Self::AppHasSecurityUpdateDueToThrottle => "kAppHasSecurityUpdateDueToThrottle",
            Self::AppNotAllowedToUpdate => "kAppNotAllowedToUpdate",
            Self::AppSilentlyUpdatedDueToSmallIconComparison => {
                "kAppSilentlyUpdatedDueToSmallIconComparison"
            }
        }
    }
}

/// `operator<<(std::ostream&, ManifestSilentUpdateCheckResult)`.
impl fmt::Display for ManifestSilentUpdateCheckResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `web_app::IsAppUpdated`: true if the check changed the installed app.
pub fn is_app_updated(result: ManifestSilentUpdateCheckResult) -> bool {
    matches!(
        result,
        ManifestSilentUpdateCheckResult::AppSilentlyUpdated
            | ManifestSilentUpdateCheckResult::AppOnlyHasSecurityUpdate
            | ManifestSilentUpdateCheckResult::AppHasNonSecurityAndSecurityChanges
            | ManifestSilentUpdateCheckResult::AppHasSecurityUpdateDueToThrottle
            | ManifestSilentUpdateCheckResult::AppSilentlyUpdatedDueToSmallIconComparison
    )
}

/// `base::TimeFormatShortDateAndTime`. It formats with ICU in the locale of the
/// user, so the caller supplies it.
pub trait ShortDateAndTimeFormatter {
    fn format_short_date_and_time(&self, time: Time) -> String;
}

/// `ManifestSilentUpdateCallback`.
pub type ManifestSilentUpdateCallback = Box<dyn FnOnce(ManifestSilentUpdateCompletionInfo)>;

/// `web_app::ManifestSilentUpdateCompletionInfo`.
///
/// The C++ class also has a default constructor, which leaves `result`
/// uninitialized. The port has no default value for `result`, so it has no
/// default constructor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManifestSilentUpdateCompletionInfo {
    pub result: ManifestSilentUpdateCheckResult,
    pub time_for_icon_diff_check: Option<Time>,
}

impl ManifestSilentUpdateCompletionInfo {
    /// The constructor that takes `result`. `time_for_icon_diff_check` is unset.
    pub fn new(result: ManifestSilentUpdateCheckResult) -> Self {
        Self {
            result,
            time_for_icon_diff_check: None,
        }
    }

    /// `ToDebugValue()`. The time is formatted with `formatter`, or is empty if
    /// it is not set.
    pub fn to_debug_value(&self, formatter: &dyn ShortDateAndTimeFormatter) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "result".to_string(),
            Value::String(self.result.name().to_string()),
        );
        let time = match self.time_for_icon_diff_check {
            Some(time) => formatter.format_short_date_and_time(time),
            None => String::new(),
        };
        dict.insert("time_for_icon_diff_check".to_string(), Value::String(time));
        dict
    }

    /// `ToString()`: the debug string of `ToDebugValue()`.
    pub fn to_debug_string(&self, formatter: &dyn ShortDateAndTimeFormatter) -> String {
        debug_string(&Value::Dict(self.to_debug_value(formatter)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedFormatter;

    impl ShortDateAndTimeFormatter for FixedFormatter {
        fn format_short_date_and_time(&self, _time: Time) -> String {
            "1/1/70 12:00 AM".to_string()
        }
    }

    #[test]
    fn is_app_updated_for_each_result() {
        use ManifestSilentUpdateCheckResult as R;
        let updated = [
            R::AppSilentlyUpdated,
            R::AppOnlyHasSecurityUpdate,
            R::AppHasNonSecurityAndSecurityChanges,
            R::AppHasSecurityUpdateDueToThrottle,
            R::AppSilentlyUpdatedDueToSmallIconComparison,
        ];
        for result in updated {
            assert!(is_app_updated(result), "{result}");
        }
        let not_updated = [
            R::AppUpdateFailedDuringInstall,
            R::SystemShutdown,
            R::AppUpToDate,
            R::IconReadFromDiskFailed,
            R::WebContentsWasDestroyed,
            R::PendingIconWriteToDiskFailed,
            R::InvalidManifest,
            R::InvalidPendingUpdateInfo,
            R::UserNavigated,
            R::ManifestToWebAppInstallInfoError,
            R::AppNotAllowedToUpdate,
        ];
        for result in not_updated {
            assert!(!is_app_updated(result), "{result}");
        }
    }

    #[test]
    fn debug_value_has_name_and_formatted_time() {
        let info = ManifestSilentUpdateCompletionInfo::new(R::AppUpToDate);
        let dict = info.to_debug_value(&FixedFormatter);
        assert_eq!(
            dict.get("result"),
            Some(&Value::String("kAppUpToDate".to_string()))
        );
        assert_eq!(
            dict.get("time_for_icon_diff_check"),
            Some(&Value::String(String::new()))
        );

        let with_time = ManifestSilentUpdateCompletionInfo {
            time_for_icon_diff_check: Some(Time::UNIX_EPOCH),
            ..info
        };
        assert_eq!(
            with_time
                .to_debug_value(&FixedFormatter)
                .get("time_for_icon_diff_check"),
            Some(&Value::String("1/1/70 12:00 AM".to_string()))
        );
    }

    use ManifestSilentUpdateCheckResult as R;
}
