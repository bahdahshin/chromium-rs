// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/bluetooth/bluetooth_utils.h` and `.cc`.

use std::sync::OnceLock;

use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `device::GetSerialPortProfileUUID()`: the Serial Port Profile UUID, 1101.
pub fn get_serial_port_profile_uuid() -> &'static BluetoothUuid {
    static VALUE: OnceLock<BluetoothUuid> = OnceLock::new();
    VALUE.get_or_init(|| BluetoothUuid::new("1101"))
}
