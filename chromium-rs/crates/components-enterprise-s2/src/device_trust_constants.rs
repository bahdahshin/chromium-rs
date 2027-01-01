// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/device_trust/core/device_trust_constants.{h,cc}`.

use chromium_base::time::TimeDelta;

/// `enterprise_connectors::errors`.
pub mod errors {
    /// `errors::kMissingCoreSignals`.
    pub const MISSING_CORE_SIGNALS: &str = "missing_core_signals";
    /// `errors::kMissingSigningKey`.
    pub const MISSING_SIGNING_KEY: &str = "missing_signing_key";
    /// `errors::kBadChallengeFormat`.
    pub const BAD_CHALLENGE_FORMAT: &str = "bad_challenge_format";
    /// `errors::kBadChallengeSource`.
    pub const BAD_CHALLENGE_SOURCE: &str = "bad_challenge_source";
    /// `errors::kFailedToSerializeKeyInfo`.
    pub const FAILED_TO_SERIALIZE_KEY_INFO: &str = "failed_to_serialize_keyinfo";
    /// `errors::kFailedToGenerateResponse`.
    pub const FAILED_TO_GENERATE_RESPONSE: &str = "failed_to_generate_response";
    /// `errors::kFailedToSignResponse`.
    pub const FAILED_TO_SIGN_RESPONSE: &str = "failed_to_sign_response";
    /// `errors::kFailedToSerializeResponse`.
    pub const FAILED_TO_SERIALIZE_RESPONSE: &str = "failed_to_serialize_response";
    /// `errors::kEmptySerializedResponse`.
    pub const EMPTY_SERIALIZED_RESPONSE: &str = "empty_response";
    /// `errors::kFailedToSerializeSignals`.
    pub const FAILED_TO_SERIALIZE_SIGNALS: &str = "failed_to_serialize_signals";
    /// `errors::kUnknown`.
    pub const UNKNOWN: &str = "unknown";
    /// `errors::kTimeout`.
    pub const TIMEOUT: &str = "timeout";
    /// `errors::kFailedToParseChallenge`.
    pub const FAILED_TO_PARSE_CHALLENGE: &str = "failed_to_parse_challenge";
    /// `errors::kFailedToCreateResponse`.
    pub const FAILED_TO_CREATE_RESPONSE: &str = "failed_to_create_response";
    /// `errors::kTooManyRequests`.
    pub const TOO_MANY_REQUESTS: &str = "too_many_requests";
    /// `errors::kUrlNotAllowed`.
    pub const URL_NOT_ALLOWED: &str = "url_not_allowed";
    /// `errors::kServiceUnavailable`.
    pub const SERVICE_UNAVAILABLE: &str = "service_unavailable";
    /// `errors::kInvalidOrigin`.
    pub const INVALID_ORIGIN: &str = "invalid_origin";
}

/// `enterprise_connectors::timeouts`.
pub mod timeouts {
    use super::TimeDelta;

    /// `timeouts::kHandshakeTimeout`: one minute.
    pub const HANDSHAKE_TIMEOUT: TimeDelta = TimeDelta::from_minutes(1);
    /// `timeouts::kProcessWaitTimeout`: 45 seconds.
    pub const PROCESS_WAIT_TIMEOUT: TimeDelta = TimeDelta::from_secs(45);
    /// `timeouts::kKeyUploadTimeout`: 30 seconds.
    pub const KEY_UPLOAD_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_strings() {
        assert_eq!("missing_core_signals", errors::MISSING_CORE_SIGNALS);
        assert_eq!("missing_signing_key", errors::MISSING_SIGNING_KEY);
        assert_eq!("bad_challenge_format", errors::BAD_CHALLENGE_FORMAT);
        assert_eq!("bad_challenge_source", errors::BAD_CHALLENGE_SOURCE);
        assert_eq!(
            "failed_to_serialize_keyinfo",
            errors::FAILED_TO_SERIALIZE_KEY_INFO
        );
        assert_eq!(
            "failed_to_generate_response",
            errors::FAILED_TO_GENERATE_RESPONSE
        );
        assert_eq!("failed_to_sign_response", errors::FAILED_TO_SIGN_RESPONSE);
        assert_eq!(
            "failed_to_serialize_response",
            errors::FAILED_TO_SERIALIZE_RESPONSE
        );
        assert_eq!("empty_response", errors::EMPTY_SERIALIZED_RESPONSE);
        assert_eq!(
            "failed_to_serialize_signals",
            errors::FAILED_TO_SERIALIZE_SIGNALS
        );
        assert_eq!("unknown", errors::UNKNOWN);
        assert_eq!("timeout", errors::TIMEOUT);
        assert_eq!(
            "failed_to_parse_challenge",
            errors::FAILED_TO_PARSE_CHALLENGE
        );
        assert_eq!(
            "failed_to_create_response",
            errors::FAILED_TO_CREATE_RESPONSE
        );
        assert_eq!("too_many_requests", errors::TOO_MANY_REQUESTS);
        assert_eq!("url_not_allowed", errors::URL_NOT_ALLOWED);
        assert_eq!("service_unavailable", errors::SERVICE_UNAVAILABLE);
        assert_eq!("invalid_origin", errors::INVALID_ORIGIN);
    }

    #[test]
    fn timeouts_values() {
        assert_eq!(TimeDelta::from_secs(60), timeouts::HANDSHAKE_TIMEOUT);
        assert_eq!(TimeDelta::from_secs(45), timeouts::PROCESS_WAIT_TIMEOUT);
        assert_eq!(TimeDelta::from_secs(30), timeouts::KEY_UPLOAD_TIMEOUT);
    }
}
