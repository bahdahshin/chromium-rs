// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/commands/fetch_manifest_and_update_result.{h,cc}`.

use std::fmt;

use chromium_base::time::Time;

/// `FetchManifestAndUpdateResult`: how a manifest fetch and update ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FetchManifestAndUpdateResult {
    #[default]
    Success = 0,
    SuccessNoUpdateDetected = 1,
    Shutdown = 2,
    AppNotInstalled = 3,
    UrlLoadingError = 4,
    ManifestRetrievalError = 5,
    InvalidManifest = 6,
    IconDownloadError = 7,
    InstallationError = 8,
    PrimaryPageChanged = 9,
    ManifestToWebAppInstallInfoFailed = 10,
}

impl FetchManifestAndUpdateResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: FetchManifestAndUpdateResult =
        FetchManifestAndUpdateResult::ManifestToWebAppInstallInfoFailed;

    /// The name of the value, as `operator<<` writes it, such as "kSuccess".
    pub fn name(self) -> &'static str {
        match self {
            FetchManifestAndUpdateResult::Success => "kSuccess",
            FetchManifestAndUpdateResult::SuccessNoUpdateDetected => "kSuccessNoUpdateDetected",
            FetchManifestAndUpdateResult::Shutdown => "kShutdown",
            FetchManifestAndUpdateResult::AppNotInstalled => "kAppNotInstalled",
            FetchManifestAndUpdateResult::UrlLoadingError => "kUrlLoadingError",
            FetchManifestAndUpdateResult::ManifestRetrievalError => "kManifestRetrievalError",
            FetchManifestAndUpdateResult::InvalidManifest => "kInvalidManifest",
            FetchManifestAndUpdateResult::IconDownloadError => "kIconDownloadError",
            FetchManifestAndUpdateResult::InstallationError => "kInstallationError",
            FetchManifestAndUpdateResult::PrimaryPageChanged => "kPrimaryPageChanged",
            FetchManifestAndUpdateResult::ManifestToWebAppInstallInfoFailed => {
                "kManifestToWebAppInstallInfoFailed"
            }
        }
    }
}

impl fmt::Display for FetchManifestAndUpdateResult {
    /// `operator<<(std::ostream&, FetchManifestAndUpdateResult)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `FetchManifestAndUpdateCompletionInfo`: the result, and the time for the
/// icon difference check if there is one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FetchManifestAndUpdateCompletionInfo {
    pub result: FetchManifestAndUpdateResult,
    pub time_for_icon_diff_check: Option<Time>,
}

/// `FetchManifestAndUpdateCallback`.
pub type FetchManifestAndUpdateCallback = Box<dyn FnOnce(FetchManifestAndUpdateCompletionInfo)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_default() {
        assert_eq!(FetchManifestAndUpdateResult::default().name(), "kSuccess");
        assert_eq!(
            FetchManifestAndUpdateResult::MAX_VALUE.to_string(),
            "kManifestToWebAppInstallInfoFailed"
        );
        assert_eq!(
            FetchManifestAndUpdateCompletionInfo::default(),
            FetchManifestAndUpdateCompletionInfo {
                result: FetchManifestAndUpdateResult::Success,
                time_for_icon_diff_check: None,
            }
        );
    }
}
