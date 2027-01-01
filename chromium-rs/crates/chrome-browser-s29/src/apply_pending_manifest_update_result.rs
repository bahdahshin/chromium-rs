// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/scheduler/apply_pending_manifest_update_result.{h,cc}`.

use std::fmt;

/// `ApplyPendingManifestUpdateResult`: how applying a pending manifest update
/// ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ApplyPendingManifestUpdateResult {
    SystemShutdown = 0,
    AppNotInstalled = 1,
    IconChangeAppliedSuccessfully = 2,
    FailedToOverwriteIconsFromPendingIcons = 3,
    NoPendingUpdate = 4,
    FailedToRemovePendingIconsFromDisk = 5,
    AppNameUpdatedSuccessfully = 6,
    AppNameAndIconsUpdatedSuccessfully = 7,
}

impl ApplyPendingManifestUpdateResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: ApplyPendingManifestUpdateResult =
        ApplyPendingManifestUpdateResult::AppNameAndIconsUpdatedSuccessfully;

    /// The name of the value, as `operator<<` writes it, such as "kNoPendingUpdate".
    pub fn name(self) -> &'static str {
        match self {
            ApplyPendingManifestUpdateResult::SystemShutdown => "kSystemShutdown",
            ApplyPendingManifestUpdateResult::AppNotInstalled => "kAppNotInstalled",
            ApplyPendingManifestUpdateResult::IconChangeAppliedSuccessfully => {
                "kIconChangeAppliedSuccessfully"
            }
            ApplyPendingManifestUpdateResult::FailedToOverwriteIconsFromPendingIcons => {
                "kFailedToOverwriteIconsFromPendingIcons"
            }
            ApplyPendingManifestUpdateResult::NoPendingUpdate => "kNoPendingUpdate",
            ApplyPendingManifestUpdateResult::FailedToRemovePendingIconsFromDisk => {
                "kFailedToRemovePendingIconsFromDisk"
            }
            ApplyPendingManifestUpdateResult::AppNameUpdatedSuccessfully => {
                "kAppNameUpdatedSuccessfully"
            }
            ApplyPendingManifestUpdateResult::AppNameAndIconsUpdatedSuccessfully => {
                "kAppNameAndIconsUpdatedSuccessfully"
            }
        }
    }
}

impl fmt::Display for ApplyPendingManifestUpdateResult {
    /// `operator<<(std::ostream&, ApplyPendingManifestUpdateResult)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `ApplyPendingManifestUpdateCompletedCallback`.
pub type ApplyPendingManifestUpdateCompletedCallback =
    Box<dyn FnOnce(ApplyPendingManifestUpdateResult)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_max_value() {
        assert_eq!(
            ApplyPendingManifestUpdateResult::SystemShutdown.to_string(),
            "kSystemShutdown"
        );
        assert_eq!(
            ApplyPendingManifestUpdateResult::MAX_VALUE.to_string(),
            "kAppNameAndIconsUpdatedSuccessfully"
        );
        assert!(ApplyPendingManifestUpdateResult::NoPendingUpdate.name() == "kNoPendingUpdate");
    }
}
