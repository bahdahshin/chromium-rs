// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/webauthn_request_outcome_enums.h`:
//! the request outcome, result and mode enums. The numeric values are the ones
//! that the metrics histograms record, so they must not change.

/// `webauthn::GetAssertionOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum GetAssertionOutcome {
    Success = 0,
    SecurityError = 1,
    UserCancellation = 2,
    CredentialNotRecognized = 3,
    UnknownResponseFromAuthenticator = 4,
    RkNotSupported = 5,
    UvNotSupported = 6,
    SoftPinBlock = 7,
    HardPinBlock = 8,
    PlatformNotAllowed = 9,
    HybridTransportError = 10,
    FilterBlock = 11,
    EnclaveError = 12,
    UiTimeout = 13,
    OtherFailure = 14,
    BlockedByEmbedder = 15,
    CrossDeviceFallback = 16,
}

/// `webauthn::MakeCredentialOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MakeCredentialOutcome {
    Success = 0,
    SecurityError = 1,
    UserCancellation = 2,
    CredentialExcluded = 3,
    UnknownResponseFromAuthenticator = 4,
    RkNotSupported = 5,
    UvNotSupported = 6,
    LargeBlobNotSupported = 7,
    AlgorithmNotSupported = 8,
    SoftPinBlock = 9,
    HardPinBlock = 10,
    StorageFull = 11,
    PlatformNotAllowed = 12,
    HybridTransportError = 13,
    FilterBlock = 14,
    EnclaveError = 15,
    UiTimeout = 16,
    OtherFailure = 17,
    ConditionalCreateFailure = 18,
    BlockedByEmbedder = 19,
}

/// `webauthn::AuthenticationRequestMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AuthenticationRequestMode {
    ModalWebAuthn = 0,
    Conditional = 1,
    Payment = 2,
    PasskeyUpgrade = 3,
    Immediate = 4,
}

/// `webauthn::CredentialRequestResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CredentialRequestResult {
    Timeout = 0,
    UserCancelled = 1,
    WinNativeSuccess = 2,
    WinNativeError = 3,
    TouchIdSuccess = 4,
    TouchIdError = 5,
    ChromeOsSuccess = 6,
    ChromeOsError = 7,
    PhoneSuccess = 8,
    PhoneError = 9,
    ICloudKeychainSuccess = 10,
    ICloudKeychainError = 11,
    EnclaveSuccess = 12,
    EnclaveError = 13,
    OtherSuccess = 14,
    OtherError = 15,
    AndroidFido2Success = 16,
    AndroidFido2Error = 17,
    AndroidCredManSuccess = 18,
    AndroidCredManError = 19,
    AndroidFido2HybridSuccess = 20,
    AndroidFido2HybridError = 21,
    AndroidFido2LegacySuccess = 22,
    AndroidFido2LegacyError = 23,
    AndroidIdentityCredentialsSuccess = 24,
    AndroidIdentityCredentialsError = 25,
    IosGpmSuccess = 26,
    IosGpmError = 27,
    IosPassthroughGpmSuccess = 28,
    IosPassthroughNonGpmSuccess = 29,
    IosPassthroughError = 30,
}

impl CredentialRequestResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: CredentialRequestResult = CredentialRequestResult::IosPassthroughError;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_assertion_outcome_values() {
        assert_eq!(0, GetAssertionOutcome::Success as i32);
        assert_eq!(1, GetAssertionOutcome::SecurityError as i32);
        assert_eq!(8, GetAssertionOutcome::HardPinBlock as i32);
        assert_eq!(14, GetAssertionOutcome::OtherFailure as i32);
        assert_eq!(15, GetAssertionOutcome::BlockedByEmbedder as i32);
        assert_eq!(16, GetAssertionOutcome::CrossDeviceFallback as i32);
    }

    #[test]
    fn make_credential_outcome_values() {
        assert_eq!(0, MakeCredentialOutcome::Success as i32);
        assert_eq!(3, MakeCredentialOutcome::CredentialExcluded as i32);
        assert_eq!(8, MakeCredentialOutcome::AlgorithmNotSupported as i32);
        assert_eq!(11, MakeCredentialOutcome::StorageFull as i32);
        assert_eq!(18, MakeCredentialOutcome::ConditionalCreateFailure as i32);
        assert_eq!(19, MakeCredentialOutcome::BlockedByEmbedder as i32);
    }

    #[test]
    fn authentication_request_mode_values() {
        assert_eq!(0, AuthenticationRequestMode::ModalWebAuthn as i32);
        assert_eq!(1, AuthenticationRequestMode::Conditional as i32);
        assert_eq!(2, AuthenticationRequestMode::Payment as i32);
        assert_eq!(3, AuthenticationRequestMode::PasskeyUpgrade as i32);
        assert_eq!(4, AuthenticationRequestMode::Immediate as i32);
    }

    #[test]
    fn credential_request_result_values() {
        assert_eq!(0, CredentialRequestResult::Timeout as i32);
        assert_eq!(2, CredentialRequestResult::WinNativeSuccess as i32);
        assert_eq!(4, CredentialRequestResult::TouchIdSuccess as i32);
        assert_eq!(10, CredentialRequestResult::ICloudKeychainSuccess as i32);
        assert_eq!(16, CredentialRequestResult::AndroidFido2Success as i32);
        assert_eq!(
            24,
            CredentialRequestResult::AndroidIdentityCredentialsSuccess as i32
        );
        assert_eq!(26, CredentialRequestResult::IosGpmSuccess as i32);
        assert_eq!(28, CredentialRequestResult::IosPassthroughGpmSuccess as i32);
        assert_eq!(30, CredentialRequestResult::IosPassthroughError as i32);
        assert_eq!(30, CredentialRequestResult::MAX_VALUE as i32);
    }
}
