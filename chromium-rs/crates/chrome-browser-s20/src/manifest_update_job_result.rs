// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/web_applications/jobs/manifest_update_job_result.{h,cc}`:
//! the result of a manifest update job.

use std::fmt;

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};

use crate::base_support::{debug_string, time_format_as_iso8601};

/// `web_app::ManifestUpdateJobResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ManifestUpdateJobResult {
    NoUpdateNeeded,
    SilentlyUpdated,
    PendingUpdateRecordedAppOnlyHasSecurityUpdate,
    PendingUpdateRecordedAppHasSecurityUpdateDueToThrottle,
    PendingUpdateRecordedAppHasNonSecurityAndSecurityChanges,
    IconDownloadFailed,
    IconReadFromDiskFailed,
    IconWriteToDiskFailed,
    InstallFinalizeFailed,
    ManifestConversionFailed,
    AppNotAllowedToUpdate,
    WebContentsDestroyed,
    UserNavigated,
    SilentlyUpdatedDueToSmallIconComparison,
}

impl ManifestUpdateJobResult {
    /// The name that `operator<<` writes, which is the C++ name.
    pub fn name(self) -> &'static str {
        match self {
            Self::NoUpdateNeeded => "kNoUpdateNeeded",
            Self::SilentlyUpdated => "kSilentlyUpdated",
            Self::PendingUpdateRecordedAppOnlyHasSecurityUpdate => {
                "kPendingUpdateRecorded_AppOnlyHasSecurityUpdate"
            }
            Self::PendingUpdateRecordedAppHasSecurityUpdateDueToThrottle => {
                "kPendingUpdateRecorded_AppHasSecurityUpdateDueToThrottle"
            }
            Self::PendingUpdateRecordedAppHasNonSecurityAndSecurityChanges => {
                "kPendingUpdateRecorded_AppHasNonSecurityAndSecurityChanges"
            }
            Self::IconDownloadFailed => "kIconDownloadFailed",
            Self::IconReadFromDiskFailed => "kIconReadFromDiskFailed",
            Self::IconWriteToDiskFailed => "kIconWriteToDiskFailed",
            Self::InstallFinalizeFailed => "kInstallFinalizeFailed",
            Self::ManifestConversionFailed => "kManifestConversionFailed",
            Self::AppNotAllowedToUpdate => "kAppNotAllowedToUpdate",
            Self::WebContentsDestroyed => "kWebContentsDestroyed",
            Self::UserNavigated => "kUserNavigated",
            Self::SilentlyUpdatedDueToSmallIconComparison => {
                "kSilentlyUpdatedDueToSmallIconComparison"
            }
        }
    }
}

/// `operator<<(std::ostream&, ManifestUpdateJobResult)`.
impl fmt::Display for ManifestUpdateJobResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `web_app::ManifestUpdateJobResultWithTimestamp`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestUpdateJobResultWithTimestamp {
    result: ManifestUpdateJobResult,
    time_for_icon_diff_check: Option<Time>,
}

impl ManifestUpdateJobResultWithTimestamp {
    pub fn new(result: ManifestUpdateJobResult, time_for_icon_diff_check: Option<Time>) -> Self {
        Self {
            result,
            time_for_icon_diff_check,
        }
    }

    pub fn result(&self) -> ManifestUpdateJobResult {
        self.result
    }

    /// The current time, set if the job allowed an icon change to be silently
    /// applied due to a small visual difference. `None` otherwise.
    pub fn time_for_icon_diff_check(&self) -> Option<Time> {
        self.time_for_icon_diff_check
    }

    /// `ToString()`: the debug string of `ToValue()`.
    pub fn to_debug_string(&self) -> String {
        debug_string(&Value::Dict(self.to_value()))
    }

    /// `ToValue()`: the result and the time as an ISO 8601 string, or `"null"`.
    pub fn to_value(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "result".to_string(),
            Value::String(self.result.name().to_string()),
        );
        let time = match self.time_for_icon_diff_check {
            Some(time) => time_format_as_iso8601(time),
            None => "null".to_string(),
        };
        dict.insert("time_for_icon_diff_check".to_string(), Value::String(time));
        dict
    }
}

/// `web_app::ManifestUpdateJobCallback`.
pub type ManifestUpdateJobCallback = Box<dyn FnOnce(ManifestUpdateJobResultWithTimestamp)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_cpp_names() {
        assert_eq!(
            ManifestUpdateJobResult::PendingUpdateRecordedAppOnlyHasSecurityUpdate.to_string(),
            "kPendingUpdateRecorded_AppOnlyHasSecurityUpdate"
        );
        assert_eq!(
            ManifestUpdateJobResult::SilentlyUpdatedDueToSmallIconComparison.to_string(),
            "kSilentlyUpdatedDueToSmallIconComparison"
        );
    }

    #[test]
    fn value_without_time_has_null_string() {
        let result = ManifestUpdateJobResultWithTimestamp::new(
            ManifestUpdateJobResult::NoUpdateNeeded,
            None,
        );
        assert_eq!(result.result(), ManifestUpdateJobResult::NoUpdateNeeded);
        assert_eq!(result.time_for_icon_diff_check(), None);
        assert_eq!(
            result.to_debug_string(),
            "{\n   \"result\": \"kNoUpdateNeeded\",\n   \"time_for_icon_diff_check\": \"null\"\n}"
        );
    }

    #[test]
    fn value_with_time_is_iso8601() {
        let time = Time::UNIX_EPOCH + chromium_base::time::TimeDelta::from_secs(1);
        let result = ManifestUpdateJobResultWithTimestamp::new(
            ManifestUpdateJobResult::SilentlyUpdated,
            Some(time),
        );
        assert_eq!(
            result.to_value().get("time_for_icon_diff_check"),
            Some(&Value::String("1970-01-01T00:00:01.000Z".to_string()))
        );
    }
}
