// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `device/bluetooth/floss/floss_adapter_client.h` that
//! `floss_dbus_client` reads from D-Bus. The adapter client itself is not
//! ported, and no crate has it, so only these types are here.
//!
//! The C++ enums are `enum class` with values that the D-Bus reader casts from
//! a `uint32_t` without a check. A value that is not listed is still kept, as C++
//! keeps it. So the types are wrappers around the raw value, with the listed
//! values as constants.

use crate::bluetooth_device::VendorIdSource;

/// `FlossAdapterClient::BluetoothDeviceType`. The raw value is kept as read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BluetoothDeviceType(pub u32);

impl BluetoothDeviceType {
    /// `kUnknown`.
    pub const UNKNOWN: Self = Self(0);
    /// `kBredr`.
    pub const BREDR: Self = Self(1);
    /// `kBle`.
    pub const BLE: Self = Self(2);
    /// `kDual`.
    pub const DUAL: Self = Self(3);
}

/// `FlossAdapterClient::BtAddressType`. The raw value is kept as read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BtAddressType(pub u32);

impl BtAddressType {
    /// `kPublic`.
    pub const PUBLIC: Self = Self(0);
    /// `kRandom`.
    pub const RANDOM: Self = Self(1);
    /// `kPublicId`.
    pub const PUBLIC_ID: Self = Self(2);
    /// `kRandomId`.
    pub const RANDOM_ID: Self = Self(3);
    /// `kUnknown`.
    pub const UNKNOWN: Self = Self(0xfe);
    /// `kAnonymous`.
    pub const ANONYMOUS: Self = Self(0xff);
}

/// `FlossAdapterClient::BtAdapterRole`. The raw value is kept as read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BtAdapterRole(pub u32);

impl BtAdapterRole {
    /// `kCentral`.
    pub const CENTRAL: Self = Self(0);
    /// `kPeripheral`.
    pub const PERIPHERAL: Self = Self(1);
    /// `kCentralPeripheral`.
    pub const CENTRAL_PERIPHERAL: Self = Self(2);
}

/// `FlossAdapterClient::VendorProductInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VendorProductInfo {
    /// `vendorIdSrc`: a `VendorIDSource`, as the raw byte that was read.
    pub vendor_id_src: u8,
    /// `vendorId`.
    pub vendor_id: u16,
    /// `productId`.
    pub product_id: u16,
    /// `version`.
    pub version: u16,
}

impl Default for VendorProductInfo {
    /// The C++ constructor starts the source at `VENDOR_ID_UNKNOWN` and the
    /// other fields at zero.
    fn default() -> Self {
        Self {
            vendor_id_src: VendorIdSource::Unknown as u8,
            vendor_id: 0,
            product_id: 0,
            version: 0,
        }
    }
}
