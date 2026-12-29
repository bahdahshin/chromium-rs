// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_common.h`.

/// `BluetoothTransport`: a bit set. `Dual` is `Classic | Le`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BluetoothTransport {
    #[default]
    Invalid = 0x00,
    Classic = 0x01,
    Le = 0x02,
    Dual = 0x03,
}

/// `BluetoothDeviceType`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BluetoothDeviceType {
    #[default]
    Unknown = 0,
    Computer = 1,
    Phone = 2,
    Modem = 3,
    Audio = 4,
    CarAudio = 5,
    Video = 6,
    Peripheral = 7,
    Joystick = 8,
    Gamepad = 9,
    Keyboard = 10,
    Mouse = 11,
    Tablet = 12,
    KeyboardMouseCombo = 13,
}

/// `BluetoothDeviceType::kMaxValue`.
pub const BLUETOOTH_DEVICE_TYPE_MAX_VALUE: BluetoothDeviceType =
    BluetoothDeviceType::KeyboardMouseCombo;
