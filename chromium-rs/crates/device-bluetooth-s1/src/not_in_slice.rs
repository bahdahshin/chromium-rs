// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Classes that the files of this slice refer to, and that are not in this
//! slice. Each is a marker trait: the files use it only as the type of an
//! argument or a result, and its methods are in another slice.

/// `device::BluetoothDevice` (`device/bluetooth/bluetooth_device.h`).
pub trait BluetoothDevice {}

/// `device::BluetoothLocalGattCharacteristic`.
pub trait BluetoothLocalGattCharacteristic {}

/// `device::BluetoothLocalGattDescriptor`.
pub trait BluetoothLocalGattDescriptor {}

/// `device::BluetoothRemoteGattCharacteristic`.
pub trait BluetoothRemoteGattCharacteristic {}
