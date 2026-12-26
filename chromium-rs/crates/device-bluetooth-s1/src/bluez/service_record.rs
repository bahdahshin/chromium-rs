// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluez/bluetooth_service_record_bluez.h` and `.cc`.
//!
//! `GetAttributeValue` has a `CHECK` that the attribute exists. Here it returns
//! `None` for a missing attribute.

use std::collections::BTreeMap;

use super::service_attribute_value::BluetoothServiceAttributeValueBlueZ;

/// `BluetoothServiceRecordBlueZ::ErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    AdapterNotReady,
    RecordAlreadyExists,
    RecordDoesNotExist,
    DeviceDisconnected,
    InvalidArguments,
    Unknown,
}

/// `BluetoothServiceRecordBlueZ`: the attributes of a service record, by id.
#[derive(Clone, Debug, Default)]
pub struct BluetoothServiceRecordBlueZ {
    /// `attributes_`. Ordered by id, as the C++ `std::map` is.
    attributes: BTreeMap<u16, BluetoothServiceAttributeValueBlueZ>,
}

impl BluetoothServiceRecordBlueZ {
    /// `GetAttributeIds()`: the ids in ascending order.
    pub fn get_attribute_ids(&self) -> Vec<u16> {
        self.attributes.keys().copied().collect()
    }

    /// `GetAttributeValue(attribute_id)`: `None` where the C++ `CHECK` fails.
    pub fn get_attribute_value(
        &self,
        attribute_id: u16,
    ) -> Option<&BluetoothServiceAttributeValueBlueZ> {
        self.attributes.get(&attribute_id)
    }

    /// `AddRecordEntry(id, value)`: replaces an existing entry with the same id.
    pub fn add_record_entry(&mut self, id: u16, value: BluetoothServiceAttributeValueBlueZ) {
        self.attributes.insert(id, value);
    }

    /// `IsAttributePresented(id)`.
    pub fn is_attribute_presented(&self, id: u16) -> bool {
        self.attributes.contains_key(&id)
    }
}
