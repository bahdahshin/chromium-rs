// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_low_energy_scan_session.h` and `.cc`.
//!
//! The session has no methods of its own in the header, so only the delegate
//! is ported. The `.cc` file defines the base constructor and destructor only.

use crate::not_in_slice::BluetoothDevice;

/// `BluetoothLowEnergyScanSession::ErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    Failed,
}

/// `BluetoothLowEnergyScanSession::Delegate`.
pub trait Delegate {
    /// `OnSessionStarted`: `error_code` is `None` when the session started.
    fn on_session_started(
        &mut self,
        scan_session: &mut dyn BluetoothLowEnergyScanSession,
        error_code: Option<ErrorCode>,
    );

    /// `OnDeviceFound`.
    fn on_device_found(
        &mut self,
        scan_session: &mut dyn BluetoothLowEnergyScanSession,
        device: &mut dyn BluetoothDevice,
    );

    /// `OnDeviceLost`.
    fn on_device_lost(
        &mut self,
        scan_session: &mut dyn BluetoothLowEnergyScanSession,
        device: &mut dyn BluetoothDevice,
    );

    /// `OnSessionInvalidated`.
    fn on_session_invalidated(&mut self, scan_session: &mut dyn BluetoothLowEnergyScanSession);
}

/// `BluetoothLowEnergyScanSession`: the handle of a scan. Its implementation
/// is in the platform code, so this is only the interface.
pub trait BluetoothLowEnergyScanSession {}
