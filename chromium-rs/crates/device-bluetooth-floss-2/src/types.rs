// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enums and plain data types used by the Floss device and GATT code.
//!
//! The values match the C++ enums they stand for. Floss enums come from
//! `floss_adapter_client.h`, `floss_dbus_client.h` and
//! `floss_gatt_manager_client.h`. Bluetooth enums come from the `device`
//! component's headers.

/// The result of a D-Bus call. The C++ error type carries a message used
/// for logging only, so this port keeps just the message.
pub type DbusResult<T> = Result<T, String>;

/// `floss::FlossDeviceId`: the address and name that identify a remote
/// device to Floss.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlossDeviceId {
    pub address: String,
    pub name: String,
}

/// `FlossDBusClient::BtifStatus`, from `bt_status_t` in Android's
/// `bluetooth.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtifStatus {
    Success,
    Fail,
    NotReady,
    Nomem,
    Busy,
    Done,
    Unsupported,
    ParmInvalid,
    Unhandled,
    AuthFailure,
    RmtDevDown,
    AuthRejected,
    JniEnvironmentError,
    JniThreadAttachError,
    WakelockError,
    Timeout,
    DeviceNotFound,
    UnexpectedState,
    SocketError,
}

/// `FlossDBusClient::BluetoothTransport`, the transport asked for when
/// creating a bond.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlossTransport {
    Auto,
    BrEdr,
    Le,
}

/// `FlossAdapterClient::BondState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BondState {
    NotBonded,
    BondingInProgress,
    Bonded,
}

impl BondState {
    /// Converts a raw bond state from D-Bus. Returns `None` for a value that
    /// is not one of the three states.
    pub fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::NotBonded),
            1 => Some(Self::BondingInProgress),
            2 => Some(Self::Bonded),
            _ => None,
        }
    }
}

/// `FlossAdapterClient::ConnectionState::kDisconnected`.
pub const CONNECTION_STATE_DISCONNECTED: u32 = 0;
/// `FlossAdapterClient::ConnectionState::kConnectedOnly`.
pub const CONNECTION_STATE_CONNECTED_ONLY: u32 = 1;

/// `FlossAdapterClient::BluetoothDeviceType`, the type of a remote device as
/// Floss reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlossDeviceType {
    Unknown,
    Bredr,
    Ble,
    Dual,
}

/// `FlossAdapterClient::BtAddressType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlossAddressType {
    Public,
    Random,
    PublicId,
    RandomId,
    Unknown,
    Anonymous,
}

/// `FlossAdapterClient::VendorProductInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VendorProductInfo {
    pub vendor_id_src: u8,
    pub vendor_id: u16,
    pub product_id: u16,
    pub version: u16,
}

impl Default for VendorProductInfo {
    fn default() -> Self {
        // The C++ constructor starts the source at VENDOR_ID_UNKNOWN.
        Self {
            vendor_id_src: VendorIdSource::Unknown as u8,
            vendor_id: 0,
            product_id: 0,
            version: 0,
        }
    }
}

/// `device::BluetoothDevice::VendorIDSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VendorIdSource {
    Unknown = 0,
    Bluetooth = 1,
    Usb = 2,
}

impl VendorIdSource {
    /// `VENDOR_ID_MAX_VALUE`. Sources above this are not valid.
    pub const MAX_VALUE: u8 = Self::Usb as u8;

    /// Converts a stored source. Any value above the maximum is unknown, as
    /// `OnGetRemoteVendorProductInfo` sanitizes it.
    pub fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::Bluetooth,
            2 => Self::Usb,
            _ => Self::Unknown,
        }
    }
}

/// `device::BluetoothDevice::AddressType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressType {
    Unknown,
    Public,
    Random,
}

/// `device::BluetoothTransport`. The C++ values form a bit set. A dual
/// device has both bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BluetoothTransport {
    Invalid = 0x00,
    Classic = 0x01,
    Le = 0x02,
    Dual = 0x03,
}

/// `device::BluetoothDevice::ConnectErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectErrorCode {
    AuthCanceled,
    AuthFailed,
    AuthRejected,
    AuthTimeout,
    Failed,
    InProgress,
    Unknown,
    UnsupportedDevice,
    DeviceNotReady,
    AlreadyConnected,
    DeviceAlreadyExists,
    DeviceUnconnected,
    DoesNotExist,
    InvalidArgs,
    NonAuthTimeout,
    NoMemory,
    JniEnvironment,
    JniThreadAttach,
    Wakelock,
    UnexpectedState,
    Socket,
}

/// `device::BluetoothDeviceType`, reduced to what `IsConnectable` checks.
/// Every other device type is connectable, so it is `Other` here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    Peripheral,
    Joystick,
    Keyboard,
    Mouse,
    KeyboardMouseCombo,
    Other,
}

/// `device::BluetoothDevice::ConnectionLatency`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionLatency {
    Low,
    Medium,
    High,
}

/// `device::BluetoothDevice::ConnectionInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionInfo {
    pub rssi: i32,
    pub transmit_power: i32,
    pub max_transmit_power: i32,
}

/// `floss::GattStatus`, from `floss_gatt_manager_client.h`. The values
/// follow the Bluetooth core specification and Android's GATT status codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GattStatus {
    Success,
    InvalidHandle,
    ReadNotPermitted,
    WriteNotPermitted,
    InvalidPdu,
    InsufficientAuthentication,
    ReqNotSupported,
    InvalidOffset,
    InsufficientAuthorization,
    PrepareQueueFull,
    NotFound,
    NotLong,
    InsufficientKeySize,
    InvalidAttributeLen,
    UnlikelyError,
    InsufficientEncryption,
    UnsupportedGroupType,
    InsufficientResources,
    DatabaseOutOfSync,
    ValueNotAllowed,
    TooShort,
    NoResources,
    InternalError,
    WrongState,
    DbFull,
    Busy,
    Error,
}
