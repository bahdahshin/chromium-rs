// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/attestation/tpm_challenge_key_result.h` and
//! `.cc`.
//!
//! [`TpmChallengeKeyResult`] is the outcome of a TPM challenge. The keys and
//! the responses are binary, so they are `Vec<u8>`.

use chromium_base::strings::base64_encode;
use chromium_base::value::{Dict, Value};
use std::fmt;

/// Result codes. The numbers are persisted to logs, so they are not reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TpmChallengeKeyResultCode {
    /// Not an error. Convenient for UMA metrics.
    #[default]
    Success = 0,
    DevicePolicyDisabledError = 1,
    SignChallengeFailedError = 2,
    UserNotManagedError = 3,
    KeyRegistrationFailedError = 4,
    UserKeyNotAvailableError = 5,
    UserPolicyDisabledError = 6,
    NonEnterpriseDeviceError = 7,
    DbusError = 8,
    UserRejectedError = 9,
    GetCertificateFailedError = 10,
    ResetRequiredError = 11,
    AttestationUnsupportedError = 12,
    TimeoutError = 13,
    DeviceWebBasedAttestationUrlError = 14,
    ExtensionNotAllowedError = 15,
    ChallengeBadBase64Error = 16,
    DeviceWebBasedAttestationNotOobeError = 17,
    GetPublicKeyFailedError = 18,
    MarkCorporateKeyFailedError = 19,
    AttestationServiceInternalError = 20,
    UploadCertificateFailedError = 21,
    DeviceTrustUrlConflictError = 22,
    VerifiedAccessFlowUnsupportedError = 23,
}

impl TpmChallengeKeyResultCode {
    /// The last code.
    pub const MAX_VALUE: Self = Self::VerifiedAccessFlowUnsupportedError;
}

/// The outcome of a TPM challenge. If `result_code` is not success, the
/// `public_key` and `challenge_response` are empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TpmChallengeKeyResult {
    pub result_code: TpmChallengeKeyResultCode,
    pub public_key: Vec<u8>,
    pub challenge_response: Vec<u8>,
}

// These messages are exposed to the extensions that use the
// chrome.enterprise.platformKeys API. Someone can rely on exactly these
// strings. Change them carefully.
impl TpmChallengeKeyResult {
    pub const DEVICE_POLICY_DISABLED_ERROR_MSG: &'static str =
        "Remote attestation is not enabled for your device.";
    pub const SIGN_CHALLENGE_FAILED_ERROR_MSG: &'static str = "Failed to sign the challenge.";
    pub const USER_NOT_MANAGED_ERROR_MSG: &'static str =
        "The user account is not enterprise managed.";
    pub const KEY_REGISTRATION_FAILED_ERROR_MSG: &'static str = "Key registration failed.";
    pub const USER_POLICY_DISABLED_ERROR_MSG: &'static str =
        "Remote attestation is not enabled for your account.";
    pub const USER_KEY_NOT_AVAILABLE_ERROR_MSG: &'static str =
        "User keys cannot be challenged in this profile.";
    pub const NON_ENTERPRISE_DEVICE_ERROR_MSG: &'static str =
        "The device is not enterprise enrolled.";

    pub const DBUS_ERROR_MSG: &'static str = "Failed to get Enterprise certificate. Error code = 1";
    pub const USER_REJECTED_ERROR_MSG: &'static str =
        "Failed to get Enterprise certificate. Error code = 2";
    pub const GET_CERTIFICATE_FAILED_ERROR_MSG: &'static str =
        "Failed to get Enterprise certificate. Error code = 3";
    pub const RESET_REQUIRED_ERROR_MSG: &'static str =
        "Failed to get Enterprise certificate. Error code = 4";
    pub const ATTESTATION_UNSUPPORTED_ERROR_MSG: &'static str =
        "Failed to get Enterprise certificate. Error code = 5";

    pub const TIMEOUT_ERROR_MSG: &'static str =
        "Device web based attestation failed with timeout error.";
    pub const DEVICE_WEB_BASED_ATTESTATION_URL_ERROR_MSG: &'static str =
        "Device web based attestation is not enabled for the provided URL.";
    pub const EXTENSION_NOT_ALLOWED_ERROR_MSG: &'static str =
        "The extension does not have permission to call this function.";
    pub const CHALLENGE_BAD_BASE64_ERROR_MSG: &'static str = "Challenge is not base64 encoded.";
    pub const DEVICE_WEB_BASED_ATTESTATION_NOT_OOBE_ERROR_MSG: &'static str =
        "Device web based attestation is only available on the OOBE screen.";
    pub const GET_PUBLIC_KEY_FAILED_ERROR_MSG: &'static str = "Failed to get public key.";
    pub const MARK_CORPORATE_KEY_FAILED_ERROR_MSG: &'static str =
        "Failed to mark key as corporate.";
    pub const ATTESTATION_SERVICE_INTERNAL_ERROR_MSG: &'static str =
        "OS platform service internal error.";
    pub const UPLOAD_CERTIFICATE_FAILED_ERROR_MSG: &'static str =
        "Failed to upload machine certificate.";
    pub const DEVICE_TRUST_URL_CONFLICT_ERROR: &'static str =
        "Both policies DeviceContextAwareAccessSignalsAllowlist and \
         DeviceWebBasedAttestationAllowedUrls are enabled for this URL.";
    pub const VERIFIED_ACCESS_FLOW_UNSUPPORTED_ERROR_MSG: &'static str =
        "Verified Access flow type is not supported on ChromeOS.";

    /// A result with the challenge response.
    pub fn make_challenge_response(challenge_response: Vec<u8>) -> Self {
        Self {
            result_code: TpmChallengeKeyResultCode::Success,
            public_key: Vec::new(),
            challenge_response,
        }
    }

    /// A result with the public key.
    pub fn make_public_key(public_key: Vec<u8>) -> Self {
        Self {
            result_code: TpmChallengeKeyResultCode::Success,
            public_key,
            challenge_response: Vec::new(),
        }
    }

    /// A success result with no data.
    pub fn make_success() -> Self {
        Self::default()
    }

    /// An error result.
    ///
    /// # Panics
    ///
    /// Panics if `error_code` is success. The C++ checks this with `CHECK_NE`.
    pub fn make_error(error_code: TpmChallengeKeyResultCode) -> Self {
        assert_ne!(
            error_code,
            TpmChallengeKeyResultCode::Success,
            "make_error needs an error code"
        );
        Self {
            result_code: error_code,
            public_key: Vec::new(),
            challenge_response: Vec::new(),
        }
    }

    /// The message of the error. Returns `None` for a success result, which
    /// has no message. The C++ hits `NOTREACHED` there.
    pub fn get_error_message(&self) -> Option<&'static str> {
        use TpmChallengeKeyResultCode as Code;
        let message = match self.result_code {
            Code::DevicePolicyDisabledError => Self::DEVICE_POLICY_DISABLED_ERROR_MSG,
            Code::SignChallengeFailedError => Self::SIGN_CHALLENGE_FAILED_ERROR_MSG,
            Code::UserNotManagedError => Self::USER_NOT_MANAGED_ERROR_MSG,
            Code::KeyRegistrationFailedError => Self::KEY_REGISTRATION_FAILED_ERROR_MSG,
            Code::UserKeyNotAvailableError => Self::USER_KEY_NOT_AVAILABLE_ERROR_MSG,
            Code::UserPolicyDisabledError => Self::USER_POLICY_DISABLED_ERROR_MSG,
            Code::NonEnterpriseDeviceError => Self::NON_ENTERPRISE_DEVICE_ERROR_MSG,
            Code::DbusError => Self::DBUS_ERROR_MSG,
            Code::UserRejectedError => Self::USER_REJECTED_ERROR_MSG,
            Code::GetCertificateFailedError => Self::GET_CERTIFICATE_FAILED_ERROR_MSG,
            Code::ResetRequiredError => Self::RESET_REQUIRED_ERROR_MSG,
            Code::AttestationUnsupportedError => Self::ATTESTATION_UNSUPPORTED_ERROR_MSG,
            Code::TimeoutError => Self::TIMEOUT_ERROR_MSG,
            Code::DeviceWebBasedAttestationUrlError => {
                Self::DEVICE_WEB_BASED_ATTESTATION_URL_ERROR_MSG
            }
            Code::ExtensionNotAllowedError => Self::EXTENSION_NOT_ALLOWED_ERROR_MSG,
            Code::ChallengeBadBase64Error => Self::CHALLENGE_BAD_BASE64_ERROR_MSG,
            Code::DeviceWebBasedAttestationNotOobeError => {
                Self::DEVICE_WEB_BASED_ATTESTATION_NOT_OOBE_ERROR_MSG
            }
            Code::GetPublicKeyFailedError => Self::GET_PUBLIC_KEY_FAILED_ERROR_MSG,
            Code::MarkCorporateKeyFailedError => Self::MARK_CORPORATE_KEY_FAILED_ERROR_MSG,
            Code::AttestationServiceInternalError => Self::ATTESTATION_SERVICE_INTERNAL_ERROR_MSG,
            Code::UploadCertificateFailedError => Self::UPLOAD_CERTIFICATE_FAILED_ERROR_MSG,
            Code::DeviceTrustUrlConflictError => Self::DEVICE_TRUST_URL_CONFLICT_ERROR,
            Code::VerifiedAccessFlowUnsupportedError => {
                Self::VERIFIED_ACCESS_FLOW_UNSUPPORTED_ERROR_MSG
            }
            Code::Success => return None,
        };
        Some(message)
    }

    /// True if the result is a success.
    pub fn is_success(&self) -> bool {
        self.result_code == TpmChallengeKeyResultCode::Success
    }

    /// The result as a dictionary. The byte fields are base64 encoded, and the
    /// message is set for an error only.
    pub fn to_dict(&self) -> Dict {
        let mut value = Dict::new();
        value.insert(
            "result_code".to_string(),
            Value::Int(self.result_code as i32),
        );
        if !self.is_success() {
            let message = self.get_error_message().unwrap_or("");
            value.insert(
                "error_message".to_string(),
                Value::String(message.to_string()),
            );
        }
        value.insert(
            "public_key".to_string(),
            Value::String(base64_encode(&self.public_key)),
        );
        value.insert(
            "challenge_response".to_string(),
            Value::String(base64_encode(&self.challenge_response)),
        );
        value
    }
}

/// For unit tests and debugging: the result as JSON, as the C++ writes the
/// dictionary. The keys are sorted and the output is compact.
impl fmt::Display for TpmChallengeKeyResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&Value::Dict(self.to_dict()).to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten bytes with NUL and high bytes.
    fn challenge_response() -> Vec<u8> {
        vec![0x0, 0x1, 0x2, b'r', b'e', b's', b'p', 0xfd, 0xfe, 0xff]
    }

    fn public_key() -> Vec<u8> {
        vec![0x0, 0x1, 0x2, b'p', b'u', b'b', b'k', 0xfd, 0xfe, 0xff]
    }

    fn public_key2() -> Vec<u8> {
        vec![
            0x0, 0x1, 0x2, b'p', b'u', b'b', b'k', b'2', 0xfd, 0xfe, 0xff,
        ]
    }

    #[test]
    fn make_challenge_response_test() {
        let result = TpmChallengeKeyResult::make_challenge_response(challenge_response());
        assert!(result.is_success());
        assert_eq!(result.result_code, TpmChallengeKeyResultCode::Success);
        assert_eq!(result.challenge_response, challenge_response());
        assert!(result.public_key.is_empty());
    }

    #[test]
    fn make_public_key_test() {
        let result = TpmChallengeKeyResult::make_public_key(public_key());
        assert!(result.is_success());
        assert_eq!(result.result_code, TpmChallengeKeyResultCode::Success);
        assert!(result.challenge_response.is_empty());
        assert_eq!(result.public_key, public_key());
    }

    #[test]
    fn make_success_test() {
        let result = TpmChallengeKeyResult::make_success();
        assert!(result.is_success());
        assert_eq!(result.result_code, TpmChallengeKeyResultCode::Success);
        assert!(result.challenge_response.is_empty());
        assert!(result.public_key.is_empty());
    }

    #[test]
    fn make_error_test() {
        let result =
            TpmChallengeKeyResult::make_error(TpmChallengeKeyResultCode::GetPublicKeyFailedError);
        assert!(!result.is_success());
        assert_eq!(
            result.result_code,
            TpmChallengeKeyResultCode::GetPublicKeyFailedError
        );
        assert!(result.challenge_response.is_empty());
        assert!(result.public_key.is_empty());
        assert_eq!(
            result.get_error_message(),
            Some(TpmChallengeKeyResult::GET_PUBLIC_KEY_FAILED_ERROR_MSG)
        );
    }

    #[test]
    fn success_has_no_error_message() {
        assert_eq!(
            TpmChallengeKeyResult::make_success().get_error_message(),
            None
        );
    }

    #[test]
    fn operator_equal_test() {
        let result1 = TpmChallengeKeyResult::make_error(TpmChallengeKeyResultCode::DbusError);
        let result2 = TpmChallengeKeyResult::make_public_key(public_key());
        let result3 = TpmChallengeKeyResult::make_public_key(public_key2());

        assert!(result1 == result1);
        assert_eq!(
            result1,
            TpmChallengeKeyResult::make_error(TpmChallengeKeyResultCode::DbusError)
        );
        assert!(result1 != result2);
        assert!(result2 != result3);
    }

    #[test]
    fn display_writes_sorted_json() {
        let result = TpmChallengeKeyResult::make_error(TpmChallengeKeyResultCode::DbusError);
        assert_eq!(
            result.to_string(),
            "{\"challenge_response\":\"\",\"error_message\":\"Failed to get Enterprise \
certificate. Error code = 1\",\"public_key\":\"\",\"result_code\":8}"
        );
    }

    #[test]
    #[should_panic]
    fn make_error_refuses_success() {
        let _ = TpmChallengeKeyResult::make_error(TpmChallengeKeyResultCode::Success);
    }
}
