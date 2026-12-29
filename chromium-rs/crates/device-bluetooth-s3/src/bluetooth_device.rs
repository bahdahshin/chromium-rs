// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `device/bluetooth/bluetooth_device.h` that
//! `device/bluetooth/floss/floss_dbus_client.{h,cc}` uses: the
//! `BluetoothDevice::ConnectErrorCode` and `VendorIDSource` enums. The rest of
//! the class is in no crate, so it is not here.

/// `device::BluetoothDevice::ConnectErrorCode`. The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectErrorCode {
    /// `ERROR_AUTH_CANCELED`.
    AuthCanceled = 0,
    /// `ERROR_AUTH_FAILED`.
    AuthFailed = 1,
    /// `ERROR_AUTH_REJECTED`.
    AuthRejected = 2,
    /// `ERROR_AUTH_TIMEOUT`.
    AuthTimeout = 3,
    /// `ERROR_FAILED`.
    Failed = 4,
    /// `ERROR_INPROGRESS`.
    InProgress = 5,
    /// `ERROR_UNKNOWN`.
    Unknown = 6,
    /// `ERROR_UNSUPPORTED_DEVICE`.
    UnsupportedDevice = 7,
    /// `ERROR_DEVICE_NOT_READY`.
    DeviceNotReady = 8,
    /// `ERROR_ALREADY_CONNECTED`.
    AlreadyConnected = 9,
    /// `ERROR_DEVICE_ALREADY_EXISTS`.
    DeviceAlreadyExists = 10,
    /// `ERROR_DEVICE_UNCONNECTED`.
    DeviceUnconnected = 11,
    /// `ERROR_DOES_NOT_EXIST`.
    DoesNotExist = 12,
    /// `ERROR_INVALID_ARGS`.
    InvalidArgs = 13,
    /// `ERROR_NON_AUTH_TIMEOUT`.
    NonAuthTimeout = 14,
    /// `ERROR_NO_MEMORY`.
    NoMemory = 15,
    /// `ERROR_JNI_ENVIRONMENT`.
    JniEnvironment = 16,
    /// `ERROR_JNI_THREAD_ATTACH`.
    JniThreadAttach = 17,
    /// `ERROR_WAKELOCK`.
    Wakelock = 18,
    /// `ERROR_UNEXPECTED_STATE`.
    UnexpectedState = 19,
    /// `ERROR_SOCKET`.
    Socket = 20,
}

/// `device::BluetoothDevice::VendorIDSource`. The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VendorIdSource {
    /// `VENDOR_ID_UNKNOWN`.
    Unknown = 0,
    /// `VENDOR_ID_BLUETOOTH`.
    Bluetooth = 1,
    /// `VENDOR_ID_USB`.
    Usb = 2,
}

impl VendorIdSource {
    /// `VENDOR_ID_MAX_VALUE`, the largest source.
    pub const MAX_VALUE: VendorIdSource = VendorIdSource::Usb;
}
