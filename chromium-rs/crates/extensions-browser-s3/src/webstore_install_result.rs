// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/webstore_install_result.{h,cc}`.
//!
//! The C++ enum is in the namespace `webstore_install` and is called `Result`.
//! It is called [`WebstoreInstallResult`] here, so that it does not hide
//! `std::result::Result`.

pub const INVALID_WEBSTORE_ITEM_ID: &str = "Invalid Chrome Web Store item ID";
pub const WEBSTORE_REQUEST_ERROR: &str = "Could not fetch data from the Chrome Web Store";
pub const INVALID_WEBSTORE_RESPONSE_ERROR: &str = "Invalid Chrome Web Store reponse";
pub const INVALID_MANIFEST_ERROR: &str = "Invalid manifest";
pub const USER_CANCELLED_ERROR: &str = "User cancelled install";
pub const EXTENSION_IS_BLOCKLISTED: &str = "Extension is blocklisted";
pub const INSTALL_IN_PROGRESS_ERROR: &str = "An install is already in progress";

/// Result codes returned by the standalone web store installer and its
/// subclasses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebstoreInstallResult {
    /// Successful operation.
    Success,
    /// Unknown error.
    OtherError,
    /// The operation was aborted because the requestor is no longer alive.
    Aborted,
    /// An installation of the same extension is in progress.
    InstallInProgress,
    /// The installation is not permitted.
    NotPermitted,
    /// Invalid Chrome Web Store item ID.
    InvalidId,
    /// Failed to retrieve extension metadata from the Web Store.
    WebstoreRequestError,
    /// The extension metadata retrieved from the Web Store was invalid.
    InvalidWebstoreResponse,
    /// An error occurred while parsing the extension manifest from the Web
    /// Store.
    InvalidManifest,
    /// Failed to retrieve the extension's icon from the Web Store, or the icon
    /// was invalid.
    IconError,
    /// The user cancelled the operation.
    UserCancelled,
    /// The extension is blocklisted.
    Blocklisted,
    /// Unsatisfied dependencies, such as shared modules.
    MissingDependencies,
    /// Unsatisfied requirements, such as WebGL.
    RequirementViolations,
    /// The extension is blocked by management policies.
    BlockedByPolicy,
    /// The launch feature is not available.
    LaunchFeatureDisabled,
    /// The launch feature is not supported for the extension type.
    LaunchUnsupportedExtensionType,
    /// A launch of the same extension is in progress.
    LaunchInProgress,
}

/// All results in the order of the C++ enum.
pub const ALL_WEBSTORE_INSTALL_RESULTS: [WebstoreInstallResult; 18] = [
    WebstoreInstallResult::Success,
    WebstoreInstallResult::OtherError,
    WebstoreInstallResult::Aborted,
    WebstoreInstallResult::InstallInProgress,
    WebstoreInstallResult::NotPermitted,
    WebstoreInstallResult::InvalidId,
    WebstoreInstallResult::WebstoreRequestError,
    WebstoreInstallResult::InvalidWebstoreResponse,
    WebstoreInstallResult::InvalidManifest,
    WebstoreInstallResult::IconError,
    WebstoreInstallResult::UserCancelled,
    WebstoreInstallResult::Blocklisted,
    WebstoreInstallResult::MissingDependencies,
    WebstoreInstallResult::RequirementViolations,
    WebstoreInstallResult::BlockedByPolicy,
    WebstoreInstallResult::LaunchFeatureDisabled,
    WebstoreInstallResult::LaunchUnsupportedExtensionType,
    WebstoreInstallResult::LaunchInProgress,
];

/// `RESULT_LAST`: the last entry of the enum.
pub const RESULT_LAST: WebstoreInstallResult = WebstoreInstallResult::LaunchInProgress;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_cpp_order() {
        for (index, result) in ALL_WEBSTORE_INSTALL_RESULTS.iter().enumerate() {
            let position = ALL_WEBSTORE_INSTALL_RESULTS
                .iter()
                .position(|other| other == result);
            assert_eq!(Some(index), position);
        }
        assert_eq!(
            WebstoreInstallResult::Success,
            ALL_WEBSTORE_INSTALL_RESULTS[0]
        );
        assert_eq!(RESULT_LAST, ALL_WEBSTORE_INSTALL_RESULTS[17]);
    }

    #[test]
    fn messages_have_the_cpp_text() {
        assert_eq!("Invalid manifest", INVALID_MANIFEST_ERROR);
        assert_eq!(
            "An install is already in progress",
            INSTALL_IN_PROGRESS_ERROR
        );
    }
}
