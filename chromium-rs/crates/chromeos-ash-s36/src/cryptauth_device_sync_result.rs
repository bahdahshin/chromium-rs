// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_device_sync_result.{h,cc}`.
//!
//! The C++ class holds a `std::optional<cryptauthv2::ClientDirective>`. That
//! message type is not in `chromium-proto`, so the directive is a type
//! parameter `D`. C++ `operator==` compares the serialized directives; the
//! Rust compares them with `PartialEq` of `D`, which has the same meaning for
//! a message without floating point fields.

use std::fmt;

/// `CryptAuthDeviceSyncResult::ResultCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResultCode {
    Success = 0,
    FinishedWithNonFatalErrors = 1,
    ErrorClientAppMetadataFetchFailed = 2,
    ErrorMissingUserKeyPair = 3,
    ErrorCreatingGroupKey = 4,
    ErrorEncryptingDeviceMetadata = 5,
    ErrorEstablishingGroupPublicKey = 6,
    ErrorNoMetadataInResponse = 7,
    ErrorAllResponseMetadataInvalid = 8,
    ErrorNoLocalDeviceMetadataInResponse = 9,
    ErrorMissingLocalDeviceFeatureStatuses = 10,
    ErrorMissingLocalDeviceSyncBetterTogetherKey = 11,
    ErrorDecryptingGroupPrivateKey = 12,
    ErrorEncryptingGroupPrivateKey = 13,
    ErrorSyncMetadataApiCallOffline = 14,
    ErrorSyncMetadataApiCallEndpointNotFound = 15,
    ErrorSyncMetadataApiCallAuthenticationError = 16,
    ErrorSyncMetadataApiCallBadRequest = 17,
    ErrorSyncMetadataApiCallResponseMalformed = 18,
    ErrorSyncMetadataApiCallInternalServerError = 19,
    ErrorSyncMetadataApiCallUnknownError = 20,
    ErrorBatchGetFeatureStatusesApiCallOffline = 21,
    ErrorBatchGetFeatureStatusesApiCallEndpointNotFound = 22,
    ErrorBatchGetFeatureStatusesApiCallAuthenticationError = 23,
    ErrorBatchGetFeatureStatusesApiCallBadRequest = 24,
    ErrorBatchGetFeatureStatusesApiCallResponseMalformed = 25,
    ErrorBatchGetFeatureStatusesApiCallInternalServerError = 26,
    ErrorBatchGetFeatureStatusesApiCallUnknownError = 27,
    ErrorShareGroupPrivateKeyApiCallOffline = 28,
    ErrorShareGroupPrivateKeyApiCallEndpointNotFound = 29,
    ErrorShareGroupPrivateKeyApiCallAuthenticationError = 30,
    ErrorShareGroupPrivateKeyApiCallBadRequest = 31,
    ErrorShareGroupPrivateKeyApiCallResponseMalformed = 32,
    ErrorShareGroupPrivateKeyApiCallInternalServerError = 33,
    ErrorShareGroupPrivateKeyApiCallUnknownError = 34,
    ErrorTimeoutWaitingForGroupKeyCreation = 35,
    ErrorTimeoutWaitingForClientAppMetadata = 36,
    ErrorTimeoutWaitingForLocalDeviceMetadataEncryption = 37,
    ErrorTimeoutWaitingForFirstSyncMetadataResponse = 38,
    ErrorTimeoutWaitingForSecondSyncMetadataResponse = 39,
    ErrorTimeoutWaitingForGroupPrivateKeyDecryption = 40,
    ErrorTimeoutWaitingForDeviceMetadataDecryption = 41,
    ErrorTimeoutWaitingForBatchGetFeatureStatusesResponse = 42,
    ErrorTimeoutWaitingForGroupPrivateKeyEncryption = 43,
    ErrorTimeoutWaitingForShareGroupPrivateKeyResponse = 44,
}

impl ResultCode {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: ResultCode =
        ResultCode::ErrorTimeoutWaitingForShareGroupPrivateKeyResponse;
}

/// `CryptAuthDeviceSyncResult::ResultType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResultType {
    Success = 0,
    NonFatalError = 1,
    FatalError = 2,
}

impl ResultType {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: ResultType = ResultType::FatalError;
}

impl fmt::Display for ResultCode {
    /// C++ `operator<<`: the text in brackets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ResultCode::Success => "[Success]",
            ResultCode::FinishedWithNonFatalErrors => "[Finished with non-fatal errors]",
            ResultCode::ErrorClientAppMetadataFetchFailed => {
                "[Error: Could not retrieve ClientAppMetadata from ClientAppMetadataProvider]"
            }
            ResultCode::ErrorMissingUserKeyPair => "[Error: No user key pair in registry]",
            ResultCode::ErrorCreatingGroupKey => "[Error: Could not create group key]",
            ResultCode::ErrorEncryptingDeviceMetadata => {
                "[Error: Could not encrypt local device metadata]"
            }
            ResultCode::ErrorEstablishingGroupPublicKey => {
                "[Error: Could not establish group public key]"
            }
            ResultCode::ErrorNoMetadataInResponse => {
                "[Error: No encrypted metadata in SyncMetadata response]"
            }
            ResultCode::ErrorAllResponseMetadataInvalid => {
                "[Error: All DeviceMetadataPackets in SyncMetadata response are invalid]"
            }
            ResultCode::ErrorNoLocalDeviceMetadataInResponse => {
                "[Error: No local device metadata in SyncMetadata response]"
            }
            ResultCode::ErrorMissingLocalDeviceFeatureStatuses => {
                "[Error: No local device feature statuses]"
            }
            ResultCode::ErrorMissingLocalDeviceSyncBetterTogetherKey => {
                "[Error: No DeviceSync:BetterTogether key in registry]"
            }
            ResultCode::ErrorDecryptingGroupPrivateKey => {
                "[Error: Could not decrypt group private key]"
            }
            ResultCode::ErrorEncryptingGroupPrivateKey => {
                "[Error: Could not encrypt group private key]"
            }
            ResultCode::ErrorSyncMetadataApiCallOffline => {
                "[SyncMetadata API call failed: Offline]"
            }
            ResultCode::ErrorSyncMetadataApiCallEndpointNotFound => {
                "[SyncMetadata API call failed: Endpoint not found]"
            }
            ResultCode::ErrorSyncMetadataApiCallAuthenticationError => {
                "[SyncMetadata API call failed: Authentication error]"
            }
            ResultCode::ErrorSyncMetadataApiCallBadRequest => {
                "[SyncMetadata API call failed: Bad request]"
            }
            ResultCode::ErrorSyncMetadataApiCallResponseMalformed => {
                "[SyncMetadata API call failed: Response malformed]"
            }
            ResultCode::ErrorSyncMetadataApiCallInternalServerError => {
                "[SyncMetadata API call failed: Internal server error]"
            }
            ResultCode::ErrorSyncMetadataApiCallUnknownError => {
                "[SyncMetadata API call failed: Unknown error]"
            }
            ResultCode::ErrorBatchGetFeatureStatusesApiCallOffline => {
                "[BatchGetFeatureStatuses API call failed: Offline]"
            }
            ResultCode::ErrorBatchGetFeatureStatusesApiCallEndpointNotFound => {
                "[BatchGetFeatureStatuses API call failed: Endpoint not found]"
            }
            ResultCode::ErrorBatchGetFeatureStatusesApiCallAuthenticationError => {
                "[BatchGetFeatureStatuses API call failed: Authentication error]"
            }
            ResultCode::ErrorBatchGetFeatureStatusesApiCallBadRequest => {
                "[BatchGetFeatureStatuses API call failed: Bad request]"
            }
            ResultCode::ErrorBatchGetFeatureStatusesApiCallResponseMalformed => {
                "[BatchGetFeatureStatuses API call failed: Response malformed]"
            }
            ResultCode::ErrorBatchGetFeatureStatusesApiCallInternalServerError => {
                "[BatchGetFeatureStatuses API call failed: Internal server error]"
            }
            ResultCode::ErrorBatchGetFeatureStatusesApiCallUnknownError => {
                "[BatchGetFeatureStatuses API call failed: Unknown error]"
            }
            ResultCode::ErrorShareGroupPrivateKeyApiCallOffline => {
                "[ShareGroupPrivateKey API call failed: Offline]"
            }
            ResultCode::ErrorShareGroupPrivateKeyApiCallEndpointNotFound => {
                "[ShareGroupPrivateKey API call failed: Endpoint not found]"
            }
            ResultCode::ErrorShareGroupPrivateKeyApiCallAuthenticationError => {
                "[ShareGroupPrivateKey API call failed: Authentication error]"
            }
            ResultCode::ErrorShareGroupPrivateKeyApiCallBadRequest => {
                "[ShareGroupPrivateKey API call failed: Bad request]"
            }
            ResultCode::ErrorShareGroupPrivateKeyApiCallResponseMalformed => {
                "[ShareGroupPrivateKey API call failed: Response malformed]"
            }
            ResultCode::ErrorShareGroupPrivateKeyApiCallInternalServerError => {
                "[ShareGroupPrivateKey API call failed: Internal server error]"
            }
            ResultCode::ErrorShareGroupPrivateKeyApiCallUnknownError => {
                "[ShareGroupPrivateKey API call failed: Unknown error]"
            }
            ResultCode::ErrorTimeoutWaitingForClientAppMetadata => {
                "[Error: Timeout waiting for ClientAppMetadata]"
            }
            ResultCode::ErrorTimeoutWaitingForGroupKeyCreation => {
                "[Error: Timeout waiting for group key creation]"
            }
            ResultCode::ErrorTimeoutWaitingForLocalDeviceMetadataEncryption => {
                "[Error: Timeout waiting for local device metadata encryption]"
            }
            ResultCode::ErrorTimeoutWaitingForFirstSyncMetadataResponse => {
                "[Error: Timeout waiting for first SyncMetadata response]"
            }
            ResultCode::ErrorTimeoutWaitingForSecondSyncMetadataResponse => {
                "[Error: Timeout waiting for second SyncMetadata response]"
            }
            ResultCode::ErrorTimeoutWaitingForGroupPrivateKeyDecryption => {
                "[Error: Timeout waiting for group private key decryption]"
            }
            ResultCode::ErrorTimeoutWaitingForDeviceMetadataDecryption => {
                "[Error: Timeout waiting for remote device metadata decryption]"
            }
            ResultCode::ErrorTimeoutWaitingForBatchGetFeatureStatusesResponse => {
                "[Error: Timeout waiting for BatchGetFeatureStatuses response]"
            }
            ResultCode::ErrorTimeoutWaitingForGroupPrivateKeyEncryption => {
                "[Error: Timeout waiting for group private key encryption]"
            }
            ResultCode::ErrorTimeoutWaitingForShareGroupPrivateKeyResponse => {
                "[Error: Timeout waiting for ShareGroupPrivateKey response]"
            }
        };
        f.write_str(text)
    }
}

/// `CryptAuthDeviceSyncResult`: the outcome of a device sync attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct CryptAuthDeviceSyncResult<D> {
    result_code: ResultCode,
    did_device_registry_change: bool,
    client_directive: Option<D>,
}

impl<D: Clone> CryptAuthDeviceSyncResult<D> {
    /// The constructor of the C++ class.
    pub fn new(
        result_code: ResultCode,
        did_device_registry_change: bool,
        client_directive: Option<D>,
    ) -> Self {
        Self {
            result_code,
            did_device_registry_change,
            client_directive,
        }
    }

    pub fn result_code(&self) -> ResultCode {
        self.result_code
    }

    pub fn client_directive(&self) -> Option<&D> {
        self.client_directive.as_ref()
    }

    pub fn did_device_registry_change(&self) -> bool {
        self.did_device_registry_change
    }

    /// The static `GetResultType(ResultCode)`.
    pub fn get_result_type_for_code(result_code: ResultCode) -> ResultType {
        match result_code {
            ResultCode::Success => ResultType::Success,
            ResultCode::FinishedWithNonFatalErrors => ResultType::NonFatalError,
            _ => ResultType::FatalError,
        }
    }

    /// The member `GetResultType()`.
    pub fn get_result_type(&self) -> ResultType {
        Self::get_result_type_for_code(self.result_code)
    }

    pub fn is_success(&self) -> bool {
        Self::get_result_type_for_code(self.result_code) == ResultType::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Result = CryptAuthDeviceSyncResult<String>;

    #[test]
    fn result_type_of_each_code() {
        assert_eq!(
            Result::get_result_type_for_code(ResultCode::Success),
            ResultType::Success
        );
        assert_eq!(
            Result::get_result_type_for_code(ResultCode::FinishedWithNonFatalErrors),
            ResultType::NonFatalError
        );
        assert_eq!(
            Result::get_result_type_for_code(ResultCode::ErrorMissingUserKeyPair),
            ResultType::FatalError
        );
        assert_eq!(
            Result::get_result_type_for_code(
                ResultCode::ErrorTimeoutWaitingForShareGroupPrivateKeyResponse
            ),
            ResultType::FatalError
        );
    }

    #[test]
    fn is_success_follows_result_type() {
        let ok = Result::new(ResultCode::Success, true, None);
        assert!(ok.is_success());
        assert_eq!(ok.get_result_type(), ResultType::Success);
        let non_fatal = Result::new(ResultCode::FinishedWithNonFatalErrors, false, None);
        assert!(!non_fatal.is_success());
        assert_eq!(non_fatal.get_result_type(), ResultType::NonFatalError);
    }

    #[test]
    fn equality_compares_code_flag_and_directive() {
        let a = Result::new(ResultCode::Success, true, Some("d".to_owned()));
        let b = Result::new(ResultCode::Success, true, Some("d".to_owned()));
        assert_eq!(a, b);
        assert!(!(a != b));
        assert_ne!(
            a,
            Result::new(ResultCode::Success, false, Some("d".to_owned()))
        );
        assert_ne!(a, Result::new(ResultCode::Success, true, None));
        assert_ne!(
            a,
            Result::new(
                ResultCode::FinishedWithNonFatalErrors,
                true,
                Some("d".to_owned())
            )
        );
    }

    #[test]
    fn accessors_return_constructor_values() {
        let r = Result::new(
            ResultCode::ErrorCreatingGroupKey,
            true,
            Some("x".to_owned()),
        );
        assert_eq!(r.result_code(), ResultCode::ErrorCreatingGroupKey);
        assert!(r.did_device_registry_change());
        assert_eq!(r.client_directive(), Some(&"x".to_owned()));
        assert_eq!(r.clone(), r);
    }

    #[test]
    fn display_text_matches_cpp_stream_output() {
        assert_eq!(ResultCode::Success.to_string(), "[Success]");
        assert_eq!(
            ResultCode::ErrorClientAppMetadataFetchFailed.to_string(),
            "[Error: Could not retrieve ClientAppMetadata from ClientAppMetadataProvider]"
        );
        assert_eq!(
            ResultCode::ErrorSyncMetadataApiCallOffline.to_string(),
            "[SyncMetadata API call failed: Offline]"
        );
        assert_eq!(
            ResultCode::ErrorBatchGetFeatureStatusesApiCallAuthenticationError.to_string(),
            "[BatchGetFeatureStatuses API call failed: Authentication error]"
        );
        assert_eq!(
            ResultCode::ErrorTimeoutWaitingForDeviceMetadataDecryption.to_string(),
            "[Error: Timeout waiting for remote device metadata decryption]"
        );
    }

    #[test]
    fn max_values_are_last_entries() {
        assert_eq!(ResultCode::MAX_VALUE as i32, 44);
        assert_eq!(ResultType::MAX_VALUE as i32, 2);
    }
}
