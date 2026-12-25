// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Plain data types that the Floss GATT and LE scan layers pass around.
//!
//! These mirror the structs and enums of `floss_gatt_manager_client.h`,
//! `floss_lescan_client.h` and `bluetooth_gatt_service_floss.h` that the
//! ported files use. The C++ headers are not part of this slice, so only the
//! fields that the ported code reads or writes are listed.

use std::sync::atomic::{AtomicU32, Ordering};

/// Stand-in for `device::BluetoothUUID`.
///
/// The value is the canonical lowercase 128-bit form. The caller converts
/// short UUIDs before building a `Uuid`, so equality is string equality.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Uuid(String);

impl Uuid {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The canonical string form, as `BluetoothUUID::value()` returns it.
    pub fn value(&self) -> &str {
        &self.0
    }
}

/// The Client Characteristic Configuration descriptor (0x2902), in full form.
pub const CCCD_UUID: &str = "00002902-0000-1000-8000-00805f9b34fb";

/// Device-level characteristic properties (`device::BluetoothGattCharacteristic`).
pub type Properties = u32;

/// Device-level characteristic permissions (`device::BluetoothGattCharacteristic`).
pub type Permissions = u32;

/// Device-level property bits used by this slice.
pub mod device_props {
    pub const PROPERTY_AUTHENTICATED_SIGNED_WRITES: u32 = 1 << 6;
    pub const PROPERTY_WRITE_WITHOUT_RESPONSE: u32 = 1 << 2;
    pub const PROPERTY_NOTIFY: u32 = 1 << 4;
    pub const PROPERTY_INDICATE: u32 = 1 << 5;
    pub const PROPERTY_READ_ENCRYPTED: u32 = 1 << 10;
    pub const PROPERTY_WRITE_ENCRYPTED: u32 = 1 << 11;
    pub const PROPERTY_READ_ENCRYPTED_AUTHENTICATED: u32 = 1 << 12;
    pub const PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED: u32 = 1 << 13;
}

/// Device-level permission bits used by this slice.
pub mod device_perms {
    pub const PERMISSION_READ: u32 = 1 << 0;
}

/// Floss-level characteristic property bits (`GattCharacteristic::Property`).
pub mod floss_props {
    pub const GATT_CHAR_PROP_BIT_NOTIFY: i32 = 1 << 4;
    pub const GATT_CHAR_PROP_BIT_INDICATE: i32 = 1 << 5;
}

/// Status codes of a GATT operation (`floss::GattStatus`).
///
/// The values are the ones the C++ enum gets from its implicit numbering and
/// its explicit assignments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GattStatus {
    Success = 0,
    InvalidHandle = 1,
    ReadNotPermitted = 2,
    WriteNotPermitted = 3,
    InvalidPdu = 4,
    InsufficientAuthentication = 5,
    ReqNotSupported = 6,
    InvalidOffset = 7,
    InsufficientAuthorization = 8,
    PrepareQueueFull = 9,
    NotFound = 10,
    NotLong = 11,
    InsufficientKeySize = 12,
    InvalidAttributeLen = 13,
    UnlikelyError = 14,
    InsufficientEncryption = 15,
    UnsupportedGroupType = 16,
    InsufficientResources = 17,
    DatabaseOutOfSync = 18,
    ValueNotAllowed = 19,
    TooShort = 0x7f,
    NoResources = 0x80,
    InternalError = 0x81,
    WrongState = 0x82,
    DbFull = 0x83,
    Busy = 0x84,
    Error = 0x85,
    CommandStarted = 0x86,
    IllegalParameter = 0x87,
    Pending = 0x88,
    AuthFailed = 0x89,
    More = 0x8A,
    InvalidConfig = 0x8B,
    ServiceStarted = 0x8C,
    EncryptedNoMitm = 0x8D,
    NotEncrypted = 0x8E,
    Congested = 0x8F,
    DupReg = 0x90,
    AlreadyOpen = 0x91,
    Cancel = 0x92,
    CccCfgErr = 0xFD,
    PrcInProgress = 0xFE,
    OutOfRange = 0xFF,
}

/// Result of a write reported by the GATT manager (`GattWriteRequestStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GattWriteRequestStatus {
    Success = 0,
    Fail = 1,
    Busy = 2,
}

/// Authentication needed for a remote read or write (`floss::AuthRequired`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthRequired {
    NoAuth,
    NoMitm,
    ReqMitm,
    SignedNoMitm,
    SignedReqMitm,
}

/// Write type sent to the GATT manager (`floss::WriteType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteType {
    Invalid,
    WriteNoResponse,
    Write,
    WritePrepare,
}

/// Error codes reported to the device layer (`device::BluetoothGattService::GattErrorCode`).
///
/// Only the codes this slice produces are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GattErrorCode {
    Unknown,
    Failed,
    InProgress,
}

/// Failure of a D-Bus call. The C++ error carries a message that this slice
/// never reads, so the port keeps no payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbusError;

/// Result of a D-Bus call (`DBusResult<T>`).
pub type DbusResult<T> = Result<T, DbusError>;

/// Service type of a GATT service (`GattService::ServiceType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceType {
    Primary,
    Secondary,
}

/// A GATT descriptor as the Floss GATT manager reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GattDescriptor {
    pub uuid: Uuid,
    pub instance_id: i32,
    pub permissions: i32,
}

/// A GATT characteristic as the Floss GATT manager reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GattCharacteristic {
    pub uuid: Uuid,
    pub instance_id: i32,
    pub properties: i32,
    pub permissions: i32,
    pub key_size: i32,
    pub write_type: Option<WriteType>,
    pub descriptors: Vec<GattDescriptor>,
}

/// A GATT service as the Floss GATT manager reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GattService {
    pub uuid: Uuid,
    pub instance_id: i32,
    pub service_type: Option<ServiceType>,
    pub characteristics: Vec<GattCharacteristic>,
    pub included_services: Vec<GattService>,
}

/// A request from a remote device that is waiting for a response
/// (`floss::GattRequest`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GattRequest {
    pub address: String,
    pub request_id: i32,
    pub offset: i32,
}

/// Identifies a local attribute when it is handed to the delegate.
///
/// The C++ delegate receives a pointer to the attribute. The port passes its
/// two ids instead, because the attribute stays owned by its service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttrId {
    pub client_instance_id: u32,
    pub floss_instance_id: i32,
}

/// Notification type of a CCCD write (`device::BluetoothGattCharacteristic::NotificationType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationType {
    None = 0,
    Notification = 1,
    Indication = 2,
}

/// Next client instance id. The C++ `instance_id_tracker_` starts at 1000 and
/// is a uint32 that wraps on overflow.
#[cfg(not(test))]
static INSTANCE_ID_TRACKER: AtomicU32 = AtomicU32::new(1000);

// Tests run in parallel threads, and one of them expects consecutive ids, so
// in tests each thread has its own counter.
#[cfg(test)]
thread_local! {
    static INSTANCE_ID_TRACKER: AtomicU32 = const { AtomicU32::new(1000) };
}

/// Returns a new client instance id, unique within the process.
///
/// Like the C++ `NewInstanceId()`, the value is returned and then advanced.
pub fn new_instance_id() -> u32 {
    let next = |tracker: &AtomicU32| tracker.fetch_add(1, Ordering::Relaxed);
    #[cfg(not(test))]
    return next(&INSTANCE_ID_TRACKER);
    #[cfg(test)]
    INSTANCE_ID_TRACKER.with(next)
}

/// Returns the id that the next call to [`new_instance_id`] will return.
///
/// Tests use it to find the first id of a test without consuming one.
#[cfg(test)]
pub fn peek_next_instance_id() -> u32 {
    INSTANCE_ID_TRACKER.with(|tracker| tracker.load(Ordering::Relaxed))
}

/// A scan filter pattern sent to the LE scanner (`floss::ScanFilterPattern`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanFilterPattern {
    pub start_position: u8,
    pub ad_type: u8,
    pub content: Vec<u8>,
}

/// The pattern list of a scan filter (`floss::ScanFilterCondition`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanFilterCondition {
    pub patterns: Vec<ScanFilterPattern>,
}

/// An LE scan filter in the form the Floss scanner takes (`floss::ScanFilter`).
///
/// The fields are `uint8_t` in C++, so the values wrap when they are stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanFilter {
    pub rssi_high_threshold: u8,
    pub rssi_low_threshold: u8,
    pub rssi_low_timeout: u8,
    pub rssi_sampling_period: u8,
    pub condition: ScanFilterCondition,
}
