// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/device_trust/core/common_types.{h,cc}`.

use super::device_trust_constants::errors;
use std::collections::BTreeSet;

/// `enterprise_connectors::DTCPolicyLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DtcPolicyLevel {
    /// For CBCM-managed browsers.
    Browser = 0,
    /// For managed users logged-in to the profile.
    User = 1,
}

/// `kMinValue` of `DTCPolicyLevel`.
pub const DTC_POLICY_LEVEL_MIN_VALUE: DtcPolicyLevel = DtcPolicyLevel::Browser;
/// `kMaxValue` of `DTCPolicyLevel`.
pub const DTC_POLICY_LEVEL_MAX_VALUE: DtcPolicyLevel = DtcPolicyLevel::User;

/// `enterprise_connectors::DTCPolicyLevelSet`. Kept as a `BTreeSet` in place of
/// `base::EnumSet`.
pub type DtcPolicyLevelSet = BTreeSet<DtcPolicyLevel>;

/// `enterprise_connectors::DTAttestationResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum DtAttestationResult {
    #[default]
    MissingCoreSignals = 0,
    MissingSigningKey = 1,
    BadChallengeFormat = 2,
    BadChallengeSource = 3,
    FailedToSerializeKeyInfo = 4,
    FailedToGenerateResponse = 5,
    FailedToSignResponse = 6,
    FailedToSerializeResponse = 7,
    EmptySerializedResponse = 8,
    Success = 9,
    FailedToSerializeSignals = 10,
    SuccessNoSignature = 11,
}

/// `kMaxValue` of `DTAttestationResult`.
pub const DT_ATTESTATION_RESULT_MAX_VALUE: DtAttestationResult =
    DtAttestationResult::SuccessNoSignature;

/// `enterprise_connectors::DeviceTrustError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DeviceTrustError {
    Unknown = 0,
    Timeout = 1,
    FailedToParseChallenge = 2,
    FailedToCreateResponse = 3,
    TooManyRequests = 4,
    UrlNotAllowed = 5,
    ServiceUnavailable = 6,
    InvalidOrigin = 7,
}

/// `enterprise_connectors::AttestationErrorToString`: the error text of an
/// attestation result, or the empty string for a success.
pub fn attestation_error_to_string(result: DtAttestationResult) -> &'static str {
    match result {
        DtAttestationResult::MissingCoreSignals => errors::MISSING_CORE_SIGNALS,
        DtAttestationResult::MissingSigningKey => errors::MISSING_SIGNING_KEY,
        DtAttestationResult::BadChallengeFormat => errors::BAD_CHALLENGE_FORMAT,
        DtAttestationResult::BadChallengeSource => errors::BAD_CHALLENGE_SOURCE,
        DtAttestationResult::FailedToSerializeKeyInfo => errors::FAILED_TO_SERIALIZE_KEY_INFO,
        DtAttestationResult::FailedToGenerateResponse => errors::FAILED_TO_GENERATE_RESPONSE,
        DtAttestationResult::FailedToSignResponse => errors::FAILED_TO_SIGN_RESPONSE,
        DtAttestationResult::FailedToSerializeResponse => errors::FAILED_TO_SERIALIZE_RESPONSE,
        DtAttestationResult::EmptySerializedResponse => errors::EMPTY_SERIALIZED_RESPONSE,
        DtAttestationResult::FailedToSerializeSignals => errors::FAILED_TO_SERIALIZE_SIGNALS,
        DtAttestationResult::Success | DtAttestationResult::SuccessNoSignature => "",
    }
}

/// `enterprise_connectors::IsSuccessAttestationResult`.
pub fn is_success_attestation_result(result: DtAttestationResult) -> bool {
    matches!(
        result,
        DtAttestationResult::Success | DtAttestationResult::SuccessNoSignature
    )
}

/// `enterprise_connectors::DeviceTrustErrorToString`.
pub fn device_trust_error_to_string(error: DeviceTrustError) -> &'static str {
    match error {
        DeviceTrustError::Unknown => errors::UNKNOWN,
        DeviceTrustError::Timeout => errors::TIMEOUT,
        DeviceTrustError::FailedToParseChallenge => errors::FAILED_TO_PARSE_CHALLENGE,
        DeviceTrustError::FailedToCreateResponse => errors::FAILED_TO_CREATE_RESPONSE,
        DeviceTrustError::TooManyRequests => errors::TOO_MANY_REQUESTS,
        DeviceTrustError::UrlNotAllowed => errors::URL_NOT_ALLOWED,
        DeviceTrustError::ServiceUnavailable => errors::SERVICE_UNAVAILABLE,
        DeviceTrustError::InvalidOrigin => errors::INVALID_ORIGIN,
    }
}

/// `enterprise_connectors::AttestationResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttestationResponse {
    /// `challenge_response`: the bytes of the response, which are not text.
    pub challenge_response: Vec<u8>,
    /// `result_code`.
    pub result_code: DtAttestationResult,
}

/// `enterprise_connectors::DeviceTrustResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceTrustResponse {
    /// `challenge_response`: the bytes of the response, which are not text.
    pub challenge_response: Vec<u8>,
    /// `error`.
    pub error: Option<DeviceTrustError>,
    /// `attestation_result`.
    pub attestation_result: Option<DtAttestationResult>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attestation_results() {
        let cases = [
            (DtAttestationResult::MissingCoreSignals, false),
            (DtAttestationResult::MissingSigningKey, false),
            (DtAttestationResult::BadChallengeFormat, false),
            (DtAttestationResult::BadChallengeSource, false),
            (DtAttestationResult::FailedToSerializeKeyInfo, false),
            (DtAttestationResult::FailedToGenerateResponse, false),
            (DtAttestationResult::FailedToSignResponse, false),
            (DtAttestationResult::FailedToSerializeResponse, false),
            (DtAttestationResult::EmptySerializedResponse, false),
            (DtAttestationResult::Success, true),
            (DtAttestationResult::FailedToSerializeSignals, false),
            (DtAttestationResult::SuccessNoSignature, true),
        ];
        for (result, is_success) in cases {
            assert_eq!(is_success, attestation_error_to_string(result).is_empty());
            assert_eq!(is_success, is_success_attestation_result(result));
        }
    }

    #[test]
    fn device_trust_errors() {
        assert_eq!(
            "unknown",
            device_trust_error_to_string(DeviceTrustError::Unknown)
        );
        assert_eq!(
            "timeout",
            device_trust_error_to_string(DeviceTrustError::Timeout)
        );
        assert_eq!(
            "failed_to_parse_challenge",
            device_trust_error_to_string(DeviceTrustError::FailedToParseChallenge)
        );
        assert_eq!(
            "failed_to_create_response",
            device_trust_error_to_string(DeviceTrustError::FailedToCreateResponse)
        );
        assert_eq!(
            "too_many_requests",
            device_trust_error_to_string(DeviceTrustError::TooManyRequests)
        );
        assert_eq!(
            "url_not_allowed",
            device_trust_error_to_string(DeviceTrustError::UrlNotAllowed)
        );
        assert_eq!(
            "service_unavailable",
            device_trust_error_to_string(DeviceTrustError::ServiceUnavailable)
        );
        assert_eq!(
            "invalid_origin",
            device_trust_error_to_string(DeviceTrustError::InvalidOrigin)
        );
    }
}
