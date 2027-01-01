// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Result of an installation, uninstallation or update of a web app, from
//! `components/webapps/browser/install_result_code.h` and `.cc`.

use std::fmt;

/// C++ `InstallResultCode`. The values are persisted to logs, and are not
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum InstallResultCode {
    SuccessNewInstall = 0,
    SuccessAlreadyInstalled = 1,
    GetWebAppInstallInfoFailed = 3,
    PreviouslyUninstalled = 4,
    WebContentsDestroyed = 5,
    WriteDataFailed = 6,
    UserInstallDeclined = 7,
    NotValidManifestForWebApp = 10,
    IntentToPlayStore = 11,
    WebAppDisabled = 12,
    InstallUrlRedirected = 13,
    InstallUrlLoadFailed = 14,
    ExpectedAppIdCheckFailed = 15,
    InstallUrlLoadTimeOut = 16,
    FailedPlaceholderUninstall = 17,
    NotInstallable = 18,
    ApkWebAppInstallFailed = 20,
    CancelledOnWebAppProviderShuttingDown = 21,
    WebAppProviderNotReady = 22,
    SuccessOfflineOnlyInstall = 23,
    SuccessOfflineFallbackInstall = 24,
    InstallTaskDestroyed = 25,
    UpdateTaskFailed = 26,
    AppNotInRegistrarAfterCommit = 27,
    HaltedBySyncUninstall = 28,
    InstallUrlInvalid = 29,
    IconDownloadingFailed = 30,
    CancelledDueToMainFrameNavigation = 31,
    NoValidIconsInManifest = 32,
    NoCustomManifestId = 33,
    ManifestIdMismatch = 34,
    FallbackInstallUsingTrustedIcons = 35,
    NoValidMigrationSource = 36,
    InvalidManifestId = 37,
    InstallAlreadyInProgress = 38,
}

impl InstallResultCode {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::InstallAlreadyInProgress;

    /// The C++ name of the code, as `operator<<` writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SuccessNewInstall => "kSuccessNewInstall",
            Self::SuccessAlreadyInstalled => "kSuccessAlreadyInstalled",
            Self::GetWebAppInstallInfoFailed => "kGetWebAppInstallInfoFailed",
            Self::PreviouslyUninstalled => "kPreviouslyUninstalled",
            Self::WebContentsDestroyed => "kWebContentsDestroyed",
            Self::WriteDataFailed => "kWriteDataFailed",
            Self::UserInstallDeclined => "kUserInstallDeclined",
            Self::NotValidManifestForWebApp => "kNotValidManifestForWebApp",
            Self::IntentToPlayStore => "kIntentToPlayStore",
            Self::WebAppDisabled => "kWebAppDisabled",
            Self::InstallUrlRedirected => "kInstallURLRedirected",
            Self::InstallUrlLoadFailed => "kInstallURLLoadFailed",
            Self::ExpectedAppIdCheckFailed => "kExpectedAppIdCheckFailed",
            Self::InstallUrlLoadTimeOut => "kInstallURLLoadTimeOut",
            Self::FailedPlaceholderUninstall => "kFailedPlaceholderUninstall",
            Self::NotInstallable => "kNotInstallable",
            Self::ApkWebAppInstallFailed => "kApkWebAppInstallFailed",
            Self::CancelledOnWebAppProviderShuttingDown => "kCancelledOnWebAppProviderShuttingDown",
            Self::WebAppProviderNotReady => "kWebAppProviderNotReady",
            Self::SuccessOfflineOnlyInstall => "kSuccessOfflineOnlyInstall",
            Self::SuccessOfflineFallbackInstall => "kSuccessOfflineFallbackInstall",
            Self::InstallTaskDestroyed => "kInstallTaskDestroyed",
            Self::UpdateTaskFailed => "kUpdateTaskFailed",
            Self::AppNotInRegistrarAfterCommit => "kAppNotInRegistrarAfterCommit",
            Self::HaltedBySyncUninstall => "kHaltedBySyncUninstall",
            Self::InstallUrlInvalid => "kInstallURLInvalid",
            Self::IconDownloadingFailed => "kIconDownloadingFailed",
            Self::CancelledDueToMainFrameNavigation => "kCancelledDueToMainFrameNavigation",
            Self::NoValidIconsInManifest => "kNoValidIconsInManifest",
            Self::NoCustomManifestId => "kNoCustomManifestId",
            Self::ManifestIdMismatch => "kManifestIdMismatch",
            Self::FallbackInstallUsingTrustedIcons => "kFallbackInstallUsingTrustedIcons",
            Self::NoValidMigrationSource => "kNoValidMigrationSource",
            Self::InvalidManifestId => "kInvalidManifestId",
            Self::InstallAlreadyInProgress => "kInstallAlreadyInProgress",
        }
    }
}

/// C++ `IsSuccess`: whether the code is not a failure.
pub const fn is_success(code: InstallResultCode) -> bool {
    match code {
        InstallResultCode::SuccessNewInstall => true,
        InstallResultCode::SuccessAlreadyInstalled => true,
        InstallResultCode::GetWebAppInstallInfoFailed => false,
        InstallResultCode::PreviouslyUninstalled => false,
        InstallResultCode::WebContentsDestroyed => false,
        InstallResultCode::WriteDataFailed => false,
        InstallResultCode::UserInstallDeclined => false,
        InstallResultCode::NotValidManifestForWebApp => false,
        InstallResultCode::IntentToPlayStore => false,
        InstallResultCode::WebAppDisabled => false,
        InstallResultCode::InstallUrlRedirected => false,
        InstallResultCode::InstallUrlLoadFailed => false,
        InstallResultCode::ExpectedAppIdCheckFailed => false,
        InstallResultCode::InstallUrlLoadTimeOut => false,
        InstallResultCode::FailedPlaceholderUninstall => false,
        InstallResultCode::NotInstallable => false,
        InstallResultCode::ApkWebAppInstallFailed => false,
        InstallResultCode::CancelledOnWebAppProviderShuttingDown => false,
        InstallResultCode::WebAppProviderNotReady => false,
        InstallResultCode::SuccessOfflineOnlyInstall => true,
        InstallResultCode::SuccessOfflineFallbackInstall => true,
        InstallResultCode::InstallTaskDestroyed => false,
        InstallResultCode::UpdateTaskFailed => false,
        InstallResultCode::AppNotInRegistrarAfterCommit => false,
        InstallResultCode::HaltedBySyncUninstall => false,
        InstallResultCode::InstallUrlInvalid => false,
        InstallResultCode::IconDownloadingFailed => false,
        InstallResultCode::CancelledDueToMainFrameNavigation => false,
        InstallResultCode::NoValidIconsInManifest => false,
        InstallResultCode::NoCustomManifestId => false,
        InstallResultCode::ManifestIdMismatch => false,
        InstallResultCode::FallbackInstallUsingTrustedIcons => false,
        InstallResultCode::NoValidMigrationSource => false,
        InstallResultCode::InvalidManifestId => false,
        InstallResultCode::InstallAlreadyInProgress => false,
    }
}

/// C++ `IsNewInstall`: a success that is not `kSuccessAlreadyInstalled`.
pub const fn is_new_install(code: InstallResultCode) -> bool {
    is_success(code) && !matches!(code, InstallResultCode::SuccessAlreadyInstalled)
}

impl fmt::Display for InstallResultCode {
    /// C++ `operator<<`: writes the name of the code.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_success_matches_cpp() {
        assert!(is_success(InstallResultCode::SuccessNewInstall));
        assert!(is_success(InstallResultCode::SuccessAlreadyInstalled));
        assert!(is_success(InstallResultCode::SuccessOfflineOnlyInstall));
        assert!(is_success(InstallResultCode::SuccessOfflineFallbackInstall));
        assert!(!is_success(InstallResultCode::GetWebAppInstallInfoFailed));
        assert!(!is_success(InstallResultCode::PreviouslyUninstalled));
        assert!(!is_success(InstallResultCode::WebContentsDestroyed));
        assert!(!is_success(InstallResultCode::WriteDataFailed));
        assert!(!is_success(InstallResultCode::UserInstallDeclined));
        assert!(!is_success(InstallResultCode::NotValidManifestForWebApp));
        assert!(!is_success(InstallResultCode::IntentToPlayStore));
        assert!(!is_success(InstallResultCode::WebAppDisabled));
        assert!(!is_success(InstallResultCode::InstallUrlRedirected));
        assert!(!is_success(InstallResultCode::InstallUrlLoadFailed));
        assert!(!is_success(InstallResultCode::ExpectedAppIdCheckFailed));
        assert!(!is_success(InstallResultCode::InstallUrlLoadTimeOut));
        assert!(!is_success(InstallResultCode::FailedPlaceholderUninstall));
        assert!(!is_success(InstallResultCode::NotInstallable));
        assert!(!is_success(InstallResultCode::ApkWebAppInstallFailed));
        assert!(!is_success(
            InstallResultCode::CancelledOnWebAppProviderShuttingDown
        ));
        assert!(!is_success(InstallResultCode::WebAppProviderNotReady));
        assert!(!is_success(InstallResultCode::InstallTaskDestroyed));
        assert!(!is_success(InstallResultCode::UpdateTaskFailed));
        assert!(!is_success(InstallResultCode::AppNotInRegistrarAfterCommit));
        assert!(!is_success(InstallResultCode::HaltedBySyncUninstall));
        assert!(!is_success(InstallResultCode::InstallUrlInvalid));
        assert!(!is_success(InstallResultCode::IconDownloadingFailed));
        assert!(!is_success(
            InstallResultCode::CancelledDueToMainFrameNavigation
        ));
        assert!(!is_success(InstallResultCode::NoValidIconsInManifest));
        assert!(!is_success(InstallResultCode::NoCustomManifestId));
        assert!(!is_success(InstallResultCode::ManifestIdMismatch));
        assert!(!is_success(
            InstallResultCode::FallbackInstallUsingTrustedIcons
        ));
        assert!(!is_success(InstallResultCode::NoValidMigrationSource));
        assert!(!is_success(InstallResultCode::InvalidManifestId));
        assert!(!is_success(InstallResultCode::InstallAlreadyInProgress));
    }

    #[test]
    fn is_new_install_excludes_already_installed() {
        assert!(is_new_install(InstallResultCode::SuccessNewInstall));
        assert!(is_new_install(InstallResultCode::SuccessOfflineOnlyInstall));
        assert!(!is_new_install(InstallResultCode::SuccessAlreadyInstalled));
        assert!(!is_new_install(InstallResultCode::UserInstallDeclined));
    }

    #[test]
    fn display_writes_cpp_names() {
        assert_eq!(
            "kSuccessNewInstall",
            InstallResultCode::SuccessNewInstall.to_string()
        );
        assert_eq!(
            "kInstallURLLoadTimeOut",
            InstallResultCode::InstallUrlLoadTimeOut.to_string()
        );
        assert_eq!(38, InstallResultCode::MAX_VALUE as i32);
    }
}
