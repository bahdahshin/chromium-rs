// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/isolated_web_apps/types/update_check_and_prepare_result.h`
//! and `.cc`.

use std::fmt;

/// `web_app::IwaUpdateCheckAndPrepareSuccess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IwaUpdateCheckAndPrepareSuccess {
    NoUpdateFound,
    UpdateAlreadyPending,
    /// The update to the pinned version was successful. This type of update can
    /// happen only once, right after the app is pinned. After that, no update
    /// should happen.
    PinnedVersionUpdateFoundAndSavedInDatabase,
    DowngradeVersionFoundAndSavedInDatabase,
    UpdateFoundAndSavedInDatabase,
    UpdateFound,
}

/// `web_app::IwaUpdateCheckAndPrepareError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IwaUpdateCheckAndPrepareError {
    // Update Manifest errors.
    UpdateManifestDownloadFailed,
    UpdateManifestInvalidJson,
    UpdateManifestInvalidManifest,
    UpdateManifestNoApplicableVersion,
    IwaNotInstalled,
    // Version pinning errors.
    PinnedVersionNotFoundInUpdateManifest,
    // Version downgrade errors.
    DowngradeNotAllowed,
    // Signed Web Bundle download errors.
    DownloadPathCreationFailed,
    BundleDownloadError,
    // Update dry run errors.
    UpdateDryRunFailed,
    SystemShutdown,
}

/// `web_app::IwaUpdateCheckAndPrepareResult`.
pub type IwaUpdateCheckAndPrepareResult =
    Result<IwaUpdateCheckAndPrepareSuccess, IwaUpdateCheckAndPrepareError>;

/// `IwaUpdateCheckAndPrepareSuccessToString`. The text of
/// `kUpdateFoundAndSavedInDatabase` is "Success::kUpdateFoundAndDryRunSuccessful",
/// as in the C++.
pub fn iwa_update_check_and_prepare_success_to_string(
    success: IwaUpdateCheckAndPrepareSuccess,
) -> &'static str {
    match success {
        IwaUpdateCheckAndPrepareSuccess::NoUpdateFound => "Success::kNoUpdateFound",
        IwaUpdateCheckAndPrepareSuccess::UpdateAlreadyPending => "Success::kUpdateAlreadyPending",
        IwaUpdateCheckAndPrepareSuccess::PinnedVersionUpdateFoundAndSavedInDatabase => {
            "Success::kPinnedVersionUpdateFoundAndSavedInDatabase"
        }
        IwaUpdateCheckAndPrepareSuccess::DowngradeVersionFoundAndSavedInDatabase => {
            "Success::kDowngradeVersionFoundAndSavedInDatabase"
        }
        IwaUpdateCheckAndPrepareSuccess::UpdateFoundAndSavedInDatabase => {
            "Success::kUpdateFoundAndDryRunSuccessful"
        }
        IwaUpdateCheckAndPrepareSuccess::UpdateFound => "Success::kUpdateFound",
    }
}

/// `IwaUpdateCheckAndPrepareErrorToString`.
pub fn iwa_update_check_and_prepare_error_to_string(
    error: IwaUpdateCheckAndPrepareError,
) -> &'static str {
    match error {
        IwaUpdateCheckAndPrepareError::UpdateManifestDownloadFailed => {
            "Failed to download update manifest."
        }
        IwaUpdateCheckAndPrepareError::UpdateManifestInvalidJson => {
            "Update manifest contains invalid JSON."
        }
        IwaUpdateCheckAndPrepareError::UpdateManifestInvalidManifest => {
            "Invalid update manifest format."
        }
        IwaUpdateCheckAndPrepareError::UpdateManifestNoApplicableVersion => {
            "No applicable version found in update manifest."
        }
        IwaUpdateCheckAndPrepareError::IwaNotInstalled => "App not found.",
        IwaUpdateCheckAndPrepareError::PinnedVersionNotFoundInUpdateManifest => {
            "Pinned version not found in update manifest."
        }
        IwaUpdateCheckAndPrepareError::DowngradeNotAllowed => "Version downgrade is not allowed.",
        IwaUpdateCheckAndPrepareError::DownloadPathCreationFailed => {
            "Failed to create download path."
        }
        IwaUpdateCheckAndPrepareError::BundleDownloadError => "Failed to download web bundle.",
        IwaUpdateCheckAndPrepareError::UpdateDryRunFailed => "Update dry run failed.",
        IwaUpdateCheckAndPrepareError::SystemShutdown => "Operation aborted.",
    }
}

impl fmt::Display for IwaUpdateCheckAndPrepareSuccess {
    /// `operator<<` for the success value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(iwa_update_check_and_prepare_success_to_string(*self))
    }
}

impl fmt::Display for IwaUpdateCheckAndPrepareError {
    /// `operator<<` for the error value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(iwa_update_check_and_prepare_error_to_string(*self))
    }
}
