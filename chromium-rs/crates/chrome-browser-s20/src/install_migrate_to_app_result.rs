// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/web_applications/scheduler/install_migrate_to_app_result.{h,cc}`:
//! the result of an install or migrate-to-app job of the web app scheduler.

use std::fmt;

/// `web_app::InstallMigrateToAppResult`. The values are stored in histograms,
/// so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum InstallMigrateToAppResult {
    SuccessNewInstall = 0,
    SuccessAlreadyInstalled = 1,
    InstallError = 2,
    WebContentsDestroyed = 3,
    Shutdown = 4,
    IconDownloadFailed = 5,
    IconReadFromDiskFailed = 6,
    IconWriteToDiskFailed = 7,
    InstallFinalizeFailed = 8,
    ManifestConversionFailed = 9,
    AppNotAllowedToUpdate = 10,
    UserNavigated = 11,
    ManifestToWebAppInstallInfoError = 12,
    InstallFromInfoFailed = 13,
    UpdateFailed = 14,
    UrlLoadFailed = 15,
    ManifestIdMismatch = 16,
    MigrateFromMismatch = 17,
}

impl InstallMigrateToAppResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MigrateFromMismatch;

    /// The name that `operator<<` writes: the C++ name without the `k`.
    pub fn name(self) -> &'static str {
        match self {
            Self::SuccessNewInstall => "SuccessNewInstall",
            Self::SuccessAlreadyInstalled => "SuccessAlreadyInstalled",
            Self::InstallError => "InstallError",
            Self::WebContentsDestroyed => "WebContentsDestroyed",
            Self::Shutdown => "Shutdown",
            Self::IconDownloadFailed => "IconDownloadFailed",
            Self::IconReadFromDiskFailed => "IconReadFromDiskFailed",
            Self::IconWriteToDiskFailed => "IconWriteToDiskFailed",
            Self::InstallFinalizeFailed => "InstallFinalizeFailed",
            Self::ManifestConversionFailed => "ManifestConversionFailed",
            Self::AppNotAllowedToUpdate => "AppNotAllowedToUpdate",
            Self::UserNavigated => "UserNavigated",
            Self::ManifestToWebAppInstallInfoError => "ManifestToWebAppInstallInfoError",
            Self::InstallFromInfoFailed => "InstallFromInfoFailed",
            Self::UpdateFailed => "UpdateFailed",
            Self::UrlLoadFailed => "UrlLoadFailed",
            Self::ManifestIdMismatch => "ManifestIdMismatch",
            Self::MigrateFromMismatch => "MigrateFromMismatch",
        }
    }
}

/// `operator<<(std::ostream&, InstallMigrateToAppResult)`.
impl fmt::Display for InstallMigrateToAppResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `InstallMigrateToAppResultCallback`.
pub type InstallMigrateToAppResultCallback = Box<dyn FnOnce(InstallMigrateToAppResult)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values() {
        assert_eq!(
            InstallMigrateToAppResult::SuccessNewInstall.to_string(),
            "SuccessNewInstall"
        );
        assert_eq!(
            InstallMigrateToAppResult::MigrateFromMismatch.to_string(),
            "MigrateFromMismatch"
        );
        assert_eq!(InstallMigrateToAppResult::SuccessAlreadyInstalled as i32, 1);
        assert_eq!(InstallMigrateToAppResult::MAX_VALUE as i32, 17);
    }

    #[test]
    fn callback_receives_the_result() {
        let seen = std::rc::Rc::new(std::cell::Cell::new(None));
        let seen_in_callback = std::rc::Rc::clone(&seen);
        let callback: InstallMigrateToAppResultCallback = Box::new(move |result| {
            seen_in_callback.set(Some(result));
        });
        callback(InstallMigrateToAppResult::Shutdown);
        assert_eq!(seen.get(), Some(InstallMigrateToAppResult::Shutdown));
    }
}
