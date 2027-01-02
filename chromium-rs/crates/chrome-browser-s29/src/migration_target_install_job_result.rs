// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/jobs/migration_target_install_job_result.{h,cc}`.

use std::fmt;

/// `MigrationTargetInstallJobResult`: how the install of a migration target
/// ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MigrationTargetInstallJobResult {
    /// The target app was already installed.
    AlreadyInstalled,
    /// The target app was not installed, and it was successfully installed with
    /// the SUGGESTED_FROM_MIGRATION state.
    SuccessInstalled,
    /// The manifest could not be converted to WebAppInstallInfo.
    ManifestToWebAppInstallInfoError,
    /// The install from info job failed.
    InstallFromInfoFailed,
    /// The manifest update job failed.
    UpdateFailed,
    /// The web contents was destroyed before the job could complete.
    WebContentsWasDestroyed,
    /// The user navigated away from the page before the job could complete.
    UserNavigated,
}

impl MigrationTargetInstallJobResult {
    /// The name of the value, as `operator<<` writes it, such as "kSuccessInstalled".
    pub fn name(self) -> &'static str {
        match self {
            MigrationTargetInstallJobResult::AlreadyInstalled => "kAlreadyInstalled",
            MigrationTargetInstallJobResult::SuccessInstalled => "kSuccessInstalled",
            MigrationTargetInstallJobResult::ManifestToWebAppInstallInfoError => {
                "kManifestToWebAppInstallInfoError"
            }
            MigrationTargetInstallJobResult::InstallFromInfoFailed => "kInstallFromInfoFailed",
            MigrationTargetInstallJobResult::UpdateFailed => "kUpdateFailed",
            MigrationTargetInstallJobResult::WebContentsWasDestroyed => "kWebContentsWasDestroyed",
            MigrationTargetInstallJobResult::UserNavigated => "kUserNavigated",
        }
    }
}

impl fmt::Display for MigrationTargetInstallJobResult {
    /// `operator<<(std::ostream&, MigrationTargetInstallJobResult)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `MigrationTargetInstallCallback`.
pub type MigrationTargetInstallCallback = Box<dyn FnOnce(MigrationTargetInstallJobResult)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_all_results() {
        assert_eq!(
            MigrationTargetInstallJobResult::AlreadyInstalled.to_string(),
            "kAlreadyInstalled"
        );
        assert_eq!(
            MigrationTargetInstallJobResult::UserNavigated.to_string(),
            "kUserNavigated"
        );
        assert_eq!(
            MigrationTargetInstallJobResult::ManifestToWebAppInstallInfoError.name(),
            "kManifestToWebAppInstallInfoError"
        );
    }
}
