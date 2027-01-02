// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/scheduler/web_app_install_from_migrate_from_field_result.{h,cc}`.

use std::fmt;

/// `WebAppInstallFromMigrateFromFieldResult`: how an install from the
/// manifest's `migrate_from` field ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebAppInstallFromMigrateFromFieldResult {
    /// The target app was already installed.
    AlreadyInstalled = 0,
    /// The target app was not installed, and it was successfully installed with
    /// the SUGGESTED_FROM_MIGRATION state.
    SuccessInstalled = 1,
    /// No migration source app from the manifest's migrate_from field is
    /// currently installed.
    NoSourceAppInstalled = 2,
    /// The manifest could not be converted to WebAppInstallInfo.
    ManifestToWebAppInstallInfoError = 3,
    /// The install from info job failed.
    InstallFromInfoFailed = 4,
    /// The manifest update job failed.
    UpdateFailed = 5,
    /// The web contents was destroyed before the command could complete.
    WebContentsWasDestroyed = 6,
    /// The user navigated away from the page before the command could complete.
    UserNavigated = 7,
    /// The system is shutting down.
    SystemShutdown = 8,
}

impl WebAppInstallFromMigrateFromFieldResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: WebAppInstallFromMigrateFromFieldResult =
        WebAppInstallFromMigrateFromFieldResult::SystemShutdown;

    /// The name of the value, as `operator<<` writes it, such as "kAlreadyInstalled".
    pub fn name(self) -> &'static str {
        match self {
            WebAppInstallFromMigrateFromFieldResult::AlreadyInstalled => "kAlreadyInstalled",
            WebAppInstallFromMigrateFromFieldResult::SuccessInstalled => "kSuccessInstalled",
            WebAppInstallFromMigrateFromFieldResult::NoSourceAppInstalled => {
                "kNoSourceAppInstalled"
            }
            WebAppInstallFromMigrateFromFieldResult::ManifestToWebAppInstallInfoError => {
                "kManifestToWebAppInstallInfoError"
            }
            WebAppInstallFromMigrateFromFieldResult::InstallFromInfoFailed => {
                "kInstallFromInfoFailed"
            }
            WebAppInstallFromMigrateFromFieldResult::UpdateFailed => "kUpdateFailed",
            WebAppInstallFromMigrateFromFieldResult::WebContentsWasDestroyed => {
                "kWebContentsWasDestroyed"
            }
            WebAppInstallFromMigrateFromFieldResult::UserNavigated => "kUserNavigated",
            WebAppInstallFromMigrateFromFieldResult::SystemShutdown => "kSystemShutdown",
        }
    }
}

impl fmt::Display for WebAppInstallFromMigrateFromFieldResult {
    /// `operator<<(std::ostream&, WebAppInstallFromMigrateFromFieldResult)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `WebAppInstallFromMigrateFromFieldCallback`.
pub type WebAppInstallFromMigrateFromFieldCallback =
    Box<dyn FnOnce(WebAppInstallFromMigrateFromFieldResult)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_max_value() {
        assert_eq!(
            WebAppInstallFromMigrateFromFieldResult::AlreadyInstalled.to_string(),
            "kAlreadyInstalled"
        );
        assert_eq!(
            WebAppInstallFromMigrateFromFieldResult::MAX_VALUE.name(),
            "kSystemShutdown"
        );
        assert_eq!(
            WebAppInstallFromMigrateFromFieldResult::NoSourceAppInstalled.name(),
            "kNoSourceAppInstalled"
        );
    }
}
