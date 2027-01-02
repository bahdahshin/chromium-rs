// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#![allow(non_camel_case_types)]

//! Stand-ins for the `cryptauthv2` messages that `cryptauth_logging.cc` reads.
//!
//! The messages are in `cryptauth_common.proto`, `cryptauth_devicesync.proto`
//! and `cryptauth_directive.proto`. `chromium-proto` does not generate them
//! yet, so this module has them written out by hand with the same field names,
//! types and presence as the protos. Each message field that has presence in
//! proto2 or proto3 is an `Option`, and the C++ getters that return a default
//! instance are the `unwrap_or_default` of the caller.
//!
//! Enums are numbers with named constants, as in `chromium-proto`. The
//! `cryptauthv2` messages that `cryptauth_logging.cc` does not read are left out.
//! Replace this module with the generated types when `chromium-proto` has them.

/// `cryptauthv2::TargetService`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TargetService(pub i32);

impl TargetService {
    pub const TARGET_SERVICE_UNSPECIFIED: Self = Self(0);
    pub const ENROLLMENT: Self = Self(1);
    pub const DEVICE_SYNC: Self = Self(2);
}

/// `cryptauthv2::ConnectivityStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ConnectivityStatus(pub i32);

impl ConnectivityStatus {
    pub const UNKNOWN_CONNECTIVITY: Self = Self(0);
    pub const OFFLINE: Self = Self(1);
    pub const ONLINE: Self = Self(2);
}

/// `cryptauthv2::ClientMetadata::InvocationReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClientMetadata_InvocationReason(pub i32);

impl ClientMetadata_InvocationReason {
    pub const INVOCATION_REASON_UNSPECIFIED: Self = Self(0);
    pub const INITIALIZATION: Self = Self(1);
    pub const PERIODIC: Self = Self(2);
    pub const SLOW_PERIODIC: Self = Self(3);
    pub const FAST_PERIODIC: Self = Self(4);
    pub const EXPIRATION: Self = Self(5);
    pub const FAILURE_RECOVERY: Self = Self(6);
    pub const NEW_ACCOUNT: Self = Self(7);
    pub const CHANGED_ACCOUNT: Self = Self(8);
    pub const FEATURE_TOGGLED: Self = Self(9);
    pub const SERVER_INITIATED: Self = Self(10);
    pub const ADDRESS_CHANGE: Self = Self(11);
    pub const SOFTWARE_UPDATE: Self = Self(12);
    pub const MANUAL: Self = Self(13);
    pub const CUSTOM_KEY_INVALIDATION: Self = Self(14);
    pub const PROXIMITY_PERIODIC: Self = Self(15);
}

/// `cryptauthv2::PolicyReference`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PolicyReference {
    pub name: String,
    pub version: i64,
}

/// `cryptauthv2::InvokeNext`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InvokeNext {
    pub service: TargetService,
    pub key_name: String,
}

/// `cryptauthv2::ClientDirective`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientDirective {
    pub policy_reference: Option<PolicyReference>,
    pub checkin_delay_millis: i64,
    pub retry_attempts: i32,
    pub retry_period_millis: i64,
    pub create_time_millis: i64,
    pub invoke_next: Vec<InvokeNext>,
}

/// `cryptauthv2::DeviceMetadataPacket`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceMetadataPacket {
    pub device_id: String,
    pub encrypted_metadata: Vec<u8>,
    pub need_group_private_key: bool,
    pub device_public_key: Vec<u8>,
    pub device_name: String,
}

/// `cryptauthv2::EncryptedGroupPrivateKey`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncryptedGroupPrivateKey {
    pub recipient_device_id: String,
    pub sender_device_id: String,
    pub encrypted_private_key: Vec<u8>,
    pub group_public_key_hash: i64,
}

/// `cryptauthv2::SyncMetadataResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncMetadataResponse {
    pub encrypted_metadata: Vec<DeviceMetadataPacket>,
    pub group_public_key: Vec<u8>,
    pub encrypted_group_private_key: Option<EncryptedGroupPrivateKey>,
    pub freshness_token: Vec<u8>,
    pub client_directive: Option<ClientDirective>,
}

/// `cryptauthv2::DeviceFeatureStatus::FeatureStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceFeatureStatus_FeatureStatus {
    pub feature_type: String,
    pub enabled: bool,
    pub last_modified_time_millis: i64,
    pub enable_exclusively: bool,
}

/// `cryptauthv2::DeviceFeatureStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceFeatureStatus {
    pub device_id: String,
    pub feature_statuses: Vec<DeviceFeatureStatus_FeatureStatus>,
}

/// `cryptauthv2::BatchGetFeatureStatusesResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchGetFeatureStatusesResponse {
    pub device_feature_statuses: Vec<DeviceFeatureStatus>,
}

/// `cryptauthv2::Timestamp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timestamp {
    pub seconds: i64,
    pub nanos: i32,
}

/// `cryptauthv2::DeviceActivityStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceActivityStatus {
    pub device_id: String,
    pub last_activity_time_sec: i64,
    pub connectivity_status: ConnectivityStatus,
    pub last_update_time: Option<Timestamp>,
}

/// `cryptauthv2::GetDevicesActivityStatusResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GetDevicesActivityStatusResponse {
    pub device_activity_statuses: Vec<DeviceActivityStatus>,
}
