// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/bluetooth/web_bluetooth_pairing_manager.h`.
//!
//! The `blink::mojom::WebBluetoothService` types are not in `chromium-mojom`.
//! The result type `R` is the mojom `WebBluetoothResult`, and `C` is the
//! associated remote of `WebBluetoothCharacteristicClient`, which the caller
//! supplies.

/// `blink::mojom::WebBluetoothWriteType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebBluetoothWriteType {
    WriteDefaultDeprecated,
    WriteWithResponse,
    WriteWithoutResponse,
}

/// `content::WebBluetoothPairingManager`: starts pairing on demand for an
/// in-flight read or write. Each operation reports through its callback.
pub trait WebBluetoothPairingManager<R, C> {
    /// Initiates pairing for the characteristic value specified by
    /// `characteristic_instance_id`. On success the value is read. The callback
    /// runs with the result and the value on success or failure.
    fn pair_for_characteristic_read_value(
        &mut self,
        characteristic_instance_id: &str,
        read_callback: Box<dyn FnOnce(R, Vec<u8>)>,
    );

    /// Initiates pairing for writing the characteristic `value`. On success the
    /// value is written. The callback runs with the status.
    fn pair_for_characteristic_write_value(
        &mut self,
        characteristic_instance_id: &str,
        value: &[u8],
        write_type: WebBluetoothWriteType,
        callback: Box<dyn FnOnce(R)>,
    );

    /// Initiates pairing for the descriptor value specified by
    /// `descriptor_instance_id`. On success the value is read.
    fn pair_for_descriptor_read_value(
        &mut self,
        descriptor_instance_id: &str,
        read_callback: Box<dyn FnOnce(R, Vec<u8>)>,
    );

    /// Initiates pairing for writing the descriptor `value`. On success the
    /// value is written.
    fn pair_for_descriptor_write_value(
        &mut self,
        descriptor_instance_id: &str,
        value: &[u8],
        callback: Box<dyn FnOnce(R)>,
    );

    /// Initiates pairing for the characteristic value specified by
    /// `characteristic_instance_id`. On success the attempt to start
    /// notifications is reattempted.
    fn pair_for_characteristic_start_notifications(
        &mut self,
        characteristic_instance_id: &str,
        client: C,
        callback: Box<dyn FnOnce(R)>,
    );

    /// Cancels any in-progress pairing operations.
    fn cancel_pending_pairings(&mut self);
}
