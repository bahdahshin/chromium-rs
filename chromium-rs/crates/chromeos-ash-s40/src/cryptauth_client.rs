// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_client.h`. There is no
//! `.cc` file: the implementation is the HTTP client in another slice.
//!
//! The request and response protos are not in any crate in the same form, so
//! each one is an associated type of [`CryptAuthClient`]. The callbacks are
//! boxed `FnOnce` values, as the `base::OnceCallback`s are.

use net_log_s1::network_traffic_annotation::PartialNetworkTrafficAnnotationTag;

use chromeos_ash_s39::network_request_error::NetworkRequestError;

/// `CryptAuthClient::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(NetworkRequestError)>;

/// `CryptAuthClient`: the CryptAuth v1 and v2 RPCs.
pub trait CryptAuthClient {
    type GetMyDevicesRequest;
    type GetMyDevicesResponse;
    type FindEligibleUnlockDevicesRequest;
    type FindEligibleUnlockDevicesResponse;
    type FindEligibleForPromotionRequest;
    type FindEligibleForPromotionResponse;
    type SendDeviceSyncTickleRequest;
    type SendDeviceSyncTickleResponse;
    type ToggleEasyUnlockRequest;
    type ToggleEasyUnlockResponse;
    type SetupEnrollmentRequest;
    type SetupEnrollmentResponse;
    type FinishEnrollmentRequest;
    type FinishEnrollmentResponse;
    type SyncKeysRequest;
    type SyncKeysResponse;
    type EnrollKeysRequest;
    type EnrollKeysResponse;
    type SyncMetadataRequest;
    type SyncMetadataResponse;
    type ShareGroupPrivateKeyRequest;
    type ShareGroupPrivateKeyResponse;
    type BatchNotifyGroupDevicesRequest;
    type BatchNotifyGroupDevicesResponse;
    type BatchGetFeatureStatusesRequest;
    type BatchGetFeatureStatusesResponse;
    type BatchSetFeatureStatusesRequest;
    type BatchSetFeatureStatusesResponse;
    type GetDevicesActivityStatusRequest;
    type GetDevicesActivityStatusResponse;

    /// `CryptAuthClient::GetMyDevices()`.
    fn get_my_devices(
        &self,
        request: &Self::GetMyDevicesRequest,
        callback: Box<dyn FnOnce(Self::GetMyDevicesResponse)>,
        error_callback: ErrorCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    );

    /// `CryptAuthClient::FindEligibleUnlockDevices()`.
    fn find_eligible_unlock_devices(
        &self,
        request: &Self::FindEligibleUnlockDevicesRequest,
        callback: Box<dyn FnOnce(Self::FindEligibleUnlockDevicesResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::FindEligibleForPromotion()`.
    fn find_eligible_for_promotion(
        &self,
        request: &Self::FindEligibleForPromotionRequest,
        callback: Box<dyn FnOnce(Self::FindEligibleForPromotionResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::SendDeviceSyncTickle()`.
    fn send_device_sync_tickle(
        &self,
        request: &Self::SendDeviceSyncTickleRequest,
        callback: Box<dyn FnOnce(Self::SendDeviceSyncTickleResponse)>,
        error_callback: ErrorCallback,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    );

    /// `CryptAuthClient::ToggleEasyUnlock()`.
    fn toggle_easy_unlock(
        &self,
        request: &Self::ToggleEasyUnlockRequest,
        callback: Box<dyn FnOnce(Self::ToggleEasyUnlockResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::SetupEnrollment()`.
    fn setup_enrollment(
        &self,
        request: &Self::SetupEnrollmentRequest,
        callback: Box<dyn FnOnce(Self::SetupEnrollmentResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::FinishEnrollment()`.
    fn finish_enrollment(
        &self,
        request: &Self::FinishEnrollmentRequest,
        callback: Box<dyn FnOnce(Self::FinishEnrollmentResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::SyncKeys()`.
    fn sync_keys(
        &self,
        request: &Self::SyncKeysRequest,
        callback: Box<dyn FnOnce(Self::SyncKeysResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::EnrollKeys()`.
    fn enroll_keys(
        &self,
        request: &Self::EnrollKeysRequest,
        callback: Box<dyn FnOnce(Self::EnrollKeysResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::SyncMetadata()`.
    fn sync_metadata(
        &self,
        request: &Self::SyncMetadataRequest,
        callback: Box<dyn FnOnce(Self::SyncMetadataResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::ShareGroupPrivateKey()`.
    fn share_group_private_key(
        &self,
        request: &Self::ShareGroupPrivateKeyRequest,
        callback: Box<dyn FnOnce(Self::ShareGroupPrivateKeyResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::BatchNotifyGroupDevices()`.
    fn batch_notify_group_devices(
        &self,
        request: &Self::BatchNotifyGroupDevicesRequest,
        callback: Box<dyn FnOnce(Self::BatchNotifyGroupDevicesResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::BatchGetFeatureStatuses()`.
    fn batch_get_feature_statuses(
        &self,
        request: &Self::BatchGetFeatureStatusesRequest,
        callback: Box<dyn FnOnce(Self::BatchGetFeatureStatusesResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::BatchSetFeatureStatuses()`.
    fn batch_set_feature_statuses(
        &self,
        request: &Self::BatchSetFeatureStatusesRequest,
        callback: Box<dyn FnOnce(Self::BatchSetFeatureStatusesResponse)>,
        error_callback: ErrorCallback,
    );

    /// `CryptAuthClient::GetDevicesActivityStatus()`.
    fn get_devices_activity_status(
        &self,
        request: &Self::GetDevicesActivityStatusRequest,
        callback: Box<dyn FnOnce(Self::GetDevicesActivityStatusResponse)>,
        error_callback: ErrorCallback,
    );

    /// `GetAccessTokenUsed()`: the access token of the last call.
    fn get_access_token_used(&mut self) -> String;
}

/// `CryptAuthClientFactory`.
pub trait CryptAuthClientFactory {
    type Client: CryptAuthClient;

    /// `CreateInstance()`.
    fn create_instance(&self) -> Box<Self::Client>;
}
