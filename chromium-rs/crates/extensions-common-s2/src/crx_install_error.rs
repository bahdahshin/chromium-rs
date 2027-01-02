// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/install/crx_install_error.{h,cc}`: the typed
//! errors of the CRX installer.
//!
//! The C++ `std::u16string` message becomes a `String`. A `String` holds only
//! well-formed text, so a message with an unpaired surrogate cannot be
//! represented. Callers supply the message as text.
//!
//! The C++ constructors that differ in their arguments have separate names:
//! `new`, `without_message` and `from_sandbox_failure_reason`.
//!
//! Where C++ checks a precondition with `DCHECK` only, the Rust port uses
//! `debug_assert!`. `sandbox_failure_detail` returns `None` when no reason is
//! stored, where C++ reads the optional value.

use extensions_browser_s1::sandboxed_unpacker_failure_reason::SandboxedUnpackerFailureReason;

/// Typed errors that need to be handled specially by clients.
/// The order of the entries must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrxInstallErrorType {
    None = 0,
    /// Declined for situations when a .crx file seems to be OK, but there are
    /// some policy restrictions or unmet dependencies that prevent it from
    /// being installed.
    Declined = 1,
    /// A sandboxed unpacker error. `CrxInstallError::sandbox_failure_detail`
    /// gives more detail about the failure.
    SandboxedUnpackerFailure = 2,
    Other = 3,
}

/// Extended error code that may help explain the error type.
/// These values are persisted to logs. Entries must not be renumbered and
/// numeric values must never be reused.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrxInstallErrorDetail {
    None = 0,
    ConvertUserScriptToExtensionFailed = 1,
    UnexpectedId = 2,
    UnexpectedVersion = 3,
    MismatchedVersion = 4,
    ManifestInvalid = 5,
    InstallNotEnabled = 6,
    OffstoreInstallDisallowed = 7,
    IncorrectAppContentType = 8,
    NotInstalledFromGallery = 9,
    IncorrectInstallHost = 10,
    DependencyNotSharedModule = 11,
    DependencyOldVersion = 12,
    DependencyNotAllowlisted = 13,
    UnsupportedRequirements = 14,
    ExtensionIsBlocklisted = 15,
    DisallowedByPolicy = 16,
    KioskModeOnly = 17,
    OverlappingWebExtent = 18,
    CantDowngradeVersion = 19,
    MoveDirectoryToProfileFailed = 20,
    CantLoadExtension = 21,
    UserCanceled = 22,
    UserAborted = 23,
    UpdateNonExistingExtension = 24,
    ProfileShuttingDown = 25,
    ManifestMismatchAfterInstall = 26,
}

impl CrxInstallErrorDetail {
    /// The largest value, as `kMaxValue` of the histogram enum.
    pub const MAX_VALUE: CrxInstallErrorDetail =
        CrxInstallErrorDetail::ManifestMismatchAfterInstall;
}

/// The unpacker reasons that mean the CRX file itself failed verification.
const VERIFICATION_FAILURE_REASONS: [SandboxedUnpackerFailureReason; 15] = [
    SandboxedUnpackerFailureReason::CrxFileNotReadable,
    SandboxedUnpackerFailureReason::CrxHeaderInvalid,
    SandboxedUnpackerFailureReason::CrxMagicNumberInvalid,
    SandboxedUnpackerFailureReason::CrxVersionNumberInvalid,
    SandboxedUnpackerFailureReason::CrxExcessivelyLargeKeyOrSignature,
    SandboxedUnpackerFailureReason::CrxZeroKeyLength,
    SandboxedUnpackerFailureReason::CrxZeroSignatureLength,
    SandboxedUnpackerFailureReason::CrxPublicKeyInvalid,
    SandboxedUnpackerFailureReason::CrxSignatureInvalid,
    SandboxedUnpackerFailureReason::CrxSignatureVerificationInitializationFailed,
    SandboxedUnpackerFailureReason::CrxSignatureVerificationFailed,
    SandboxedUnpackerFailureReason::CrxHashVerificationFailed,
    SandboxedUnpackerFailureReason::CrxFileIsDeltaUpdate,
    SandboxedUnpackerFailureReason::CrxExpectedHashInvalid,
    SandboxedUnpackerFailureReason::CrxRequiredProofMissing,
];

/// Simple error class for CrxInstaller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrxInstallError {
    error_type: CrxInstallErrorType,
    detail: CrxInstallErrorDetail,
    sandbox_failure_detail: Option<SandboxedUnpackerFailureReason>,
    message: String,
}

impl CrxInstallError {
    /// Creates an error of a type other than `SandboxedUnpackerFailure`.
    pub fn new(
        error_type: CrxInstallErrorType,
        detail: CrxInstallErrorDetail,
        message: &str,
    ) -> CrxInstallError {
        debug_assert_ne!(CrxInstallErrorType::None, error_type);
        debug_assert_ne!(CrxInstallErrorType::SandboxedUnpackerFailure, error_type);
        CrxInstallError {
            error_type,
            detail,
            sandbox_failure_detail: None,
            message: message.to_string(),
        }
    }

    /// Creates an error with an empty message.
    pub fn without_message(
        error_type: CrxInstallErrorType,
        detail: CrxInstallErrorDetail,
    ) -> CrxInstallError {
        CrxInstallError::new(error_type, detail, "")
    }

    /// Creates a `SandboxedUnpackerFailure` error for the given reason.
    pub fn from_sandbox_failure_reason(
        reason: SandboxedUnpackerFailureReason,
        message: &str,
    ) -> CrxInstallError {
        CrxInstallError {
            error_type: CrxInstallErrorType::SandboxedUnpackerFailure,
            detail: CrxInstallErrorDetail::None,
            sandbox_failure_detail: Some(reason),
            message: message.to_string(),
        }
    }

    /// The type of the error.
    pub fn error_type(&self) -> CrxInstallErrorType {
        self.error_type
    }

    /// The message of the error.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The extended detail. Use `sandbox_failure_detail` for a
    /// `SandboxedUnpackerFailure` error.
    pub fn detail(&self) -> CrxInstallErrorDetail {
        debug_assert_ne!(
            CrxInstallErrorType::SandboxedUnpackerFailure,
            self.error_type
        );
        self.detail
    }

    /// The reason of a `SandboxedUnpackerFailure` error. Returns `None` if no
    /// reason is stored.
    pub fn sandbox_failure_detail(&self) -> Option<SandboxedUnpackerFailureReason> {
        debug_assert_eq!(
            CrxInstallErrorType::SandboxedUnpackerFailure,
            self.error_type
        );
        self.sandbox_failure_detail
    }

    /// Returns true if the error occurred during CRX file verification. Only
    /// `SandboxedUnpackerFailure` errors can be verification errors.
    pub fn is_crx_verification_failed_error(&self) -> bool {
        if self.error_type != CrxInstallErrorType::SandboxedUnpackerFailure {
            return false;
        }
        match self.sandbox_failure_detail() {
            Some(reason) => VERIFICATION_FAILURE_REASONS.contains(&reason),
            None => false,
        }
    }

    /// Returns true if the error occurred during CRX installation because the
    /// expectations from the manifest did not match.
    pub fn is_crx_expectations_failed_error(&self) -> bool {
        if self.error_type != CrxInstallErrorType::Other {
            return false;
        }
        let failure_reason = self.detail();
        failure_reason == CrxInstallErrorDetail::UnexpectedId
            || failure_reason == CrxInstallErrorDetail::MismatchedVersion
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_values_are_persisted_numbers() {
        assert_eq!(0, CrxInstallErrorDetail::None as i32);
        assert_eq!(
            1,
            CrxInstallErrorDetail::ConvertUserScriptToExtensionFailed as i32
        );
        assert_eq!(2, CrxInstallErrorDetail::UnexpectedId as i32);
        assert_eq!(4, CrxInstallErrorDetail::MismatchedVersion as i32);
        assert_eq!(16, CrxInstallErrorDetail::DisallowedByPolicy as i32);
        assert_eq!(22, CrxInstallErrorDetail::UserCanceled as i32);
        assert_eq!(
            26,
            CrxInstallErrorDetail::ManifestMismatchAfterInstall as i32
        );
    }

    #[test]
    fn max_value_is_the_last_detail() {
        assert_eq!(
            CrxInstallErrorDetail::MAX_VALUE,
            CrxInstallErrorDetail::ManifestMismatchAfterInstall
        );
        assert_eq!(26, CrxInstallErrorDetail::MAX_VALUE as i32);
    }

    #[test]
    fn type_values_are_in_order() {
        assert_eq!(0, CrxInstallErrorType::None as i32);
        assert_eq!(1, CrxInstallErrorType::Declined as i32);
        assert_eq!(2, CrxInstallErrorType::SandboxedUnpackerFailure as i32);
        assert_eq!(3, CrxInstallErrorType::Other as i32);
    }

    #[test]
    fn new_keeps_type_detail_and_message() {
        let error = CrxInstallError::new(
            CrxInstallErrorType::Declined,
            CrxInstallErrorDetail::DisallowedByPolicy,
            "blocked",
        );
        assert_eq!(CrxInstallErrorType::Declined, error.error_type());
        assert_eq!(CrxInstallErrorDetail::DisallowedByPolicy, error.detail());
        assert_eq!("blocked", error.message());
        assert_eq!(None, error.sandbox_failure_detail);
    }

    #[test]
    fn without_message_has_empty_message() {
        let error = CrxInstallError::without_message(
            CrxInstallErrorType::Other,
            CrxInstallErrorDetail::KioskModeOnly,
        );
        assert_eq!(CrxInstallErrorType::Other, error.error_type());
        assert_eq!(CrxInstallErrorDetail::KioskModeOnly, error.detail());
        assert_eq!("", error.message());
    }

    #[test]
    fn sandbox_constructor_sets_type_and_reason() {
        let error = CrxInstallError::from_sandbox_failure_reason(
            SandboxedUnpackerFailureReason::CrxHeaderInvalid,
            "bad header",
        );
        assert_eq!(
            CrxInstallErrorType::SandboxedUnpackerFailure,
            error.error_type()
        );
        assert_eq!(
            Some(SandboxedUnpackerFailureReason::CrxHeaderInvalid),
            error.sandbox_failure_detail()
        );
        assert_eq!("bad header", error.message());
    }

    #[test]
    fn verification_failures_are_the_crx_reasons() {
        let verification = [
            SandboxedUnpackerFailureReason::CrxFileNotReadable,
            SandboxedUnpackerFailureReason::CrxHeaderInvalid,
            SandboxedUnpackerFailureReason::CrxMagicNumberInvalid,
            SandboxedUnpackerFailureReason::CrxVersionNumberInvalid,
            SandboxedUnpackerFailureReason::CrxExcessivelyLargeKeyOrSignature,
            SandboxedUnpackerFailureReason::CrxZeroKeyLength,
            SandboxedUnpackerFailureReason::CrxZeroSignatureLength,
            SandboxedUnpackerFailureReason::CrxPublicKeyInvalid,
            SandboxedUnpackerFailureReason::CrxSignatureInvalid,
            SandboxedUnpackerFailureReason::CrxSignatureVerificationInitializationFailed,
            SandboxedUnpackerFailureReason::CrxSignatureVerificationFailed,
            SandboxedUnpackerFailureReason::CrxHashVerificationFailed,
            SandboxedUnpackerFailureReason::CrxFileIsDeltaUpdate,
            SandboxedUnpackerFailureReason::CrxExpectedHashInvalid,
            SandboxedUnpackerFailureReason::CrxRequiredProofMissing,
        ];
        for reason in verification {
            let error = CrxInstallError::from_sandbox_failure_reason(reason, "");
            assert!(error.is_crx_verification_failed_error(), "{reason:?}");
        }
        let others = [
            SandboxedUnpackerFailureReason::InvalidManifest,
            SandboxedUnpackerFailureReason::UnzipFailed,
            SandboxedUnpackerFailureReason::DirectoryMoveFailed,
            SandboxedUnpackerFailureReason::CouldNotGetTempDirectory,
        ];
        for reason in others {
            let error = CrxInstallError::from_sandbox_failure_reason(reason, "");
            assert!(!error.is_crx_verification_failed_error(), "{reason:?}");
        }
    }

    #[test]
    fn verification_check_is_false_for_other_types() {
        let error = CrxInstallError::without_message(
            CrxInstallErrorType::Other,
            CrxInstallErrorDetail::UnexpectedId,
        );
        assert!(!error.is_crx_verification_failed_error());
    }

    #[test]
    fn expectations_failures_are_other_type_with_id_or_version() {
        let unexpected_id = CrxInstallError::without_message(
            CrxInstallErrorType::Other,
            CrxInstallErrorDetail::UnexpectedId,
        );
        let mismatched = CrxInstallError::without_message(
            CrxInstallErrorType::Other,
            CrxInstallErrorDetail::MismatchedVersion,
        );
        let manifest = CrxInstallError::without_message(
            CrxInstallErrorType::Other,
            CrxInstallErrorDetail::ManifestInvalid,
        );
        let declined = CrxInstallError::without_message(
            CrxInstallErrorType::Declined,
            CrxInstallErrorDetail::UnexpectedId,
        );
        assert!(unexpected_id.is_crx_expectations_failed_error());
        assert!(mismatched.is_crx_expectations_failed_error());
        assert!(!manifest.is_crx_expectations_failed_error());
        assert!(!declined.is_crx_expectations_failed_error());
    }

    #[test]
    fn sandbox_errors_are_not_expectation_failures() {
        let error = CrxInstallError::from_sandbox_failure_reason(
            SandboxedUnpackerFailureReason::CrxSignatureInvalid,
            "",
        );
        assert!(!error.is_crx_expectations_failed_error());
    }
}
