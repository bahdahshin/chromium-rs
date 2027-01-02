// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_enrollment_result.{h,cc}`.
//!
//! The C++ class holds a `std::optional<cryptauthv2::ClientDirective>`. That
//! message type is not in `chromium-proto`, so the directive is a type
//! parameter `D`, as in `cryptauth_device_sync_result`.

use std::fmt;

/// `CryptAuthEnrollmentResult::ResultCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResultCode {
    SuccessNoNewKeysNeeded = 0,
    SuccessNewKeysEnrolled = 1,
    ErrorSyncKeysApiCallOffline = 2,
    ErrorSyncKeysApiCallEndpointNotFound = 3,
    ErrorSyncKeysApiCallAuthenticationError = 4,
    ErrorSyncKeysApiCallBadRequest = 5,
    ErrorSyncKeysApiCallResponseMalformed = 6,
    ErrorSyncKeysApiCallInternalServerError = 7,
    ErrorSyncKeysApiCallUnknownError = 8,
    ErrorEnrollKeysApiCallOffline = 9,
    ErrorEnrollKeysApiCallEndpointNotFound = 10,
    ErrorEnrollKeysApiCallAuthenticationError = 11,
    ErrorEnrollKeysApiCallBadRequest = 12,
    ErrorEnrollKeysApiCallResponseMalformed = 13,
    ErrorEnrollKeysApiCallInternalServerError = 14,
    ErrorEnrollKeysApiCallUnknownError = 15,
    ErrorCryptAuthServerOverloaded = 16,
    ErrorSyncKeysResponseMissingRandomSessionId = 17,
    ErrorSyncKeysResponseInvalidClientDirective = 18,
    ErrorWrongNumberOfSyncSingleKeyResponses = 19,
    ErrorWrongNumberOfKeyActions = 20,
    ErrorInvalidKeyActionEnumValue = 21,
    ErrorKeyActionsSpecifyMultipleActiveKeys = 22,
    ErrorKeyActionsDoNotSpecifyAnActiveKey = 23,
    ErrorKeyCreationKeyTypeNotSupported = 24,
    ErrorUserKeyPairCreationInstructionsInvalid = 25,
    ErrorSymmetricKeyCreationMissingServerDiffieHellman = 26,
    ErrorKeyProofComputationFailed = 27,
    ErrorTimeoutWaitingForSyncKeysResponse = 28,
    ErrorTimeoutWaitingForKeyCreation = 29,
    ErrorTimeoutWaitingForEnrollKeysResponse = 30,
    ErrorGcmRegistrationFailed = 31,
    ErrorClientAppMetadataFetchFailed = 32,
    ErrorTimeoutWaitingForGcmRegistration = 33,
    ErrorTimeoutWaitingForClientAppMetadata = 34,
    ErrorUserKeyPairCreationFailed = 35,
    ErrorLegacyAuthzenKeyCreationFailed = 36,
    ErrorDeviceSyncBetterTogetherKeyCreationFailed = 37,
}

impl ResultCode {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: ResultCode = ResultCode::ErrorDeviceSyncBetterTogetherKeyCreationFailed;
}

impl fmt::Display for ResultCode {
    /// C++ `operator<<`: the text in brackets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ResultCode::SuccessNoNewKeysNeeded => "[Success: No new keys needed]",
            ResultCode::SuccessNewKeysEnrolled => "[Success: New keys enrolled]",
            ResultCode::ErrorSyncKeysApiCallOffline => "[SyncKeys API call failed: Offline]",
            ResultCode::ErrorSyncKeysApiCallEndpointNotFound => {
                "[SyncKeys API call failed: Endpoint not found]"
            }
            ResultCode::ErrorSyncKeysApiCallAuthenticationError => {
                "[SyncKeys API call failed: Authentication error]"
            }
            ResultCode::ErrorSyncKeysApiCallBadRequest => "[SyncKeys API call failed: Bad request]",
            ResultCode::ErrorSyncKeysApiCallResponseMalformed => {
                "[SyncKeys API call failed: Response malformed]"
            }
            ResultCode::ErrorSyncKeysApiCallInternalServerError => {
                "[SyncKeys API call failed: Internal server error]"
            }
            ResultCode::ErrorSyncKeysApiCallUnknownError => {
                "[SyncKeys API call failed: Unknown error]"
            }
            ResultCode::ErrorEnrollKeysApiCallOffline => "[EnrollKeys API call failed: Offline]",
            ResultCode::ErrorEnrollKeysApiCallEndpointNotFound => {
                "[EnrollKeys API call failed: Endpoint not found]"
            }
            ResultCode::ErrorEnrollKeysApiCallAuthenticationError => {
                "[EnrollKeys API call failed: Authentication error]"
            }
            ResultCode::ErrorEnrollKeysApiCallBadRequest => {
                "[EnrollKeys API call failed: Bad request]"
            }
            ResultCode::ErrorEnrollKeysApiCallResponseMalformed => {
                "[EnrollKeys API call failed: Response malformed]"
            }
            ResultCode::ErrorEnrollKeysApiCallInternalServerError => {
                "[EnrollKeys API call failed: Internal server error]"
            }
            ResultCode::ErrorEnrollKeysApiCallUnknownError => {
                "[EnrollKeys API call failed: Unknown error]"
            }
            ResultCode::ErrorCryptAuthServerOverloaded => "[Error: CryptAuth server overloaded]",
            ResultCode::ErrorSyncKeysResponseMissingRandomSessionId => {
                "[Error: SyncKeysResponse missing session ID]"
            }
            ResultCode::ErrorSyncKeysResponseInvalidClientDirective => {
                "[Error: Missing/invalid ClientDirective in SyncKeysResponse]"
            }
            ResultCode::ErrorWrongNumberOfSyncSingleKeyResponses => {
                "[Error: Wrong number of SyncSingleKeyResponses]"
            }
            ResultCode::ErrorWrongNumberOfKeyActions => "[Error: Wrong number of key actions]",
            ResultCode::ErrorInvalidKeyActionEnumValue => "[Error: Invalid KeyAction enum value]",
            ResultCode::ErrorKeyActionsSpecifyMultipleActiveKeys => {
                "[Error: KeyActions specify multiple active keys]"
            }
            ResultCode::ErrorKeyActionsDoNotSpecifyAnActiveKey => {
                "[Error: KeyActions do not specify an active key]"
            }
            ResultCode::ErrorKeyCreationKeyTypeNotSupported => {
                "[Error: Key-creation instructions specify unsupported KeyType]"
            }
            ResultCode::ErrorUserKeyPairCreationInstructionsInvalid => {
                "[Error: Key-creation instructions for user key pair invalid]"
            }
            ResultCode::ErrorSymmetricKeyCreationMissingServerDiffieHellman => {
                "[Error: Cannot create symmetric key; missing server Diffie-Hellman key]"
            }
            ResultCode::ErrorKeyProofComputationFailed => {
                "[Error: Failed to compute valid key proof]"
            }
            ResultCode::ErrorTimeoutWaitingForSyncKeysResponse => {
                "[Error: Timeout waiting for SyncKeys response]"
            }
            ResultCode::ErrorTimeoutWaitingForKeyCreation => {
                "[Error: Timeout waiting for key creation]"
            }
            ResultCode::ErrorTimeoutWaitingForEnrollKeysResponse => {
                "[Error: Timeout waiting for EnrollKeys response]"
            }
            ResultCode::ErrorGcmRegistrationFailed => "[Error: GCM registration failed]",
            ResultCode::ErrorClientAppMetadataFetchFailed => {
                "[Error: Could not retrieve ClientAppMetadata from ClientAppMetadataProvider]"
            }
            ResultCode::ErrorTimeoutWaitingForGcmRegistration => {
                "[Error: Timeout waiting for GCM registration]"
            }
            ResultCode::ErrorTimeoutWaitingForClientAppMetadata => {
                "[Error: Timeout waiting for ClientAppMetadata]"
            }
            ResultCode::ErrorUserKeyPairCreationFailed => "[Error: Failed to create user key pair]",
            ResultCode::ErrorLegacyAuthzenKeyCreationFailed => {
                "[Error: Failed to create legacy authzen key]"
            }
            ResultCode::ErrorDeviceSyncBetterTogetherKeyCreationFailed => {
                "[Error: Failed to create DeviceSync:BetterTogether key pair]"
            }
        };
        f.write_str(text)
    }
}

/// `CryptAuthEnrollmentResult`: the outcome of a key enrollment attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct CryptAuthEnrollmentResult<D> {
    result_code: ResultCode,
    client_directive: Option<D>,
}

impl<D: Clone> CryptAuthEnrollmentResult<D> {
    /// The constructor of the C++ class.
    pub fn new(result_code: ResultCode, client_directive: Option<D>) -> Self {
        Self {
            result_code,
            client_directive,
        }
    }

    pub fn result_code(&self) -> ResultCode {
        self.result_code
    }

    pub fn client_directive(&self) -> Option<&D> {
        self.client_directive.as_ref()
    }

    pub fn is_success(&self) -> bool {
        matches!(
            self.result_code,
            ResultCode::SuccessNewKeysEnrolled | ResultCode::SuccessNoNewKeysNeeded
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Enroll = CryptAuthEnrollmentResult<String>;

    #[test]
    fn success_codes() {
        assert!(Enroll::new(ResultCode::SuccessNoNewKeysNeeded, None).is_success());
        assert!(Enroll::new(ResultCode::SuccessNewKeysEnrolled, None).is_success());
        assert!(!Enroll::new(ResultCode::ErrorGcmRegistrationFailed, None).is_success());
        assert!(!Enroll::new(ResultCode::ErrorKeyProofComputationFailed, None).is_success());
    }

    #[test]
    fn equality_compares_code_and_directive() {
        let a = Enroll::new(ResultCode::SuccessNewKeysEnrolled, Some("d".to_owned()));
        assert_eq!(
            a,
            Enroll::new(ResultCode::SuccessNewKeysEnrolled, Some("d".to_owned()))
        );
        assert_ne!(a, Enroll::new(ResultCode::SuccessNewKeysEnrolled, None));
        assert_ne!(
            a,
            Enroll::new(ResultCode::SuccessNoNewKeysNeeded, Some("d".to_owned()))
        );
        assert_ne!(
            a,
            Enroll::new(ResultCode::SuccessNewKeysEnrolled, Some("e".to_owned()))
        );
    }

    #[test]
    fn accessors_and_text() {
        let r = Enroll::new(ResultCode::ErrorCryptAuthServerOverloaded, None);
        assert_eq!(r.result_code(), ResultCode::ErrorCryptAuthServerOverloaded);
        assert_eq!(r.client_directive(), None);
        assert_eq!(
            ResultCode::SuccessNewKeysEnrolled.to_string(),
            "[Success: New keys enrolled]"
        );
        assert_eq!(
            ResultCode::ErrorDeviceSyncBetterTogetherKeyCreationFailed.to_string(),
            "[Error: Failed to create DeviceSync:BetterTogether key pair]"
        );
        assert_eq!(ResultCode::MAX_VALUE as i32, 37);
    }
}
