// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/fast_pair_handshake/fast_pair_gatt_service_client.h`.
//!
//! The class is a `device::BluetoothAdapter::Observer` in C++. The Bluetooth
//! types it uses are not in a crate of this slice, so they are associated types.

use ash_constants_s3::account_key_failure::AccountKeyFailure;
use ash_constants_s3::pair_failure::PairFailure;

/// `kBlockByteSize`.
pub const BLOCK_BYTE_SIZE: usize = 16;

/// The callback of `read_model_id_async`: the error code, and the model id.
pub type ReadModelIdCallback<E> = Box<dyn FnOnce(Option<E>, &[u8])>;

/// `ash::quick_pair::FastPairGattServiceClient`.
pub trait FastPairGattServiceClient {
    /// `device::BluetoothRemoteGattService`.
    type GattService: ?Sized;
    /// `device::BluetoothGattService::GattErrorCode`.
    type GattErrorCode;
    /// `ash::quick_pair::FastPairDataEncryptor`.
    type DataEncryptor: ?Sized;

    /// The GATT service of the device, or `None`.
    fn gatt_service(&self) -> Option<&Self::GattService>;

    /// Gets the model id from the model id characteristic. On success the
    /// error code is `None` and `value` may be used. On failure the error code
    /// is set and `value` must be ignored.
    fn read_model_id_async(&self, callback: ReadModelIdCallback<Self::GattErrorCode>);

    /// Constructs a message from the message type, flags, provider address and
    /// seeker address, starts a notify session for key based pairing, and writes
    /// the message to the key based characteristic once the session has started.
    fn write_request_async(
        &self,
        message_type: u8,
        flags: u8,
        provider_address: &str,
        seekers_address: &str,
        fast_pair_data_encryptor: Option<&Self::DataEncryptor>,
        write_response_callback: Box<dyn FnOnce(Vec<u8>, Option<PairFailure>)>,
    );

    /// Constructs a message from the message type and passkey, starts a notify
    /// session for the passkey, and writes the passkey once the session has
    /// started.
    fn write_passkey_async(
        &self,
        message_type: u8,
        passkey: u32,
        fast_pair_data_encryptor: Option<&Self::DataEncryptor>,
        write_response_callback: Box<dyn FnOnce(Vec<u8>, Option<PairFailure>)>,
    );

    /// Writes the account key to the account key characteristic.
    fn write_account_key(
        &self,
        account_key: [u8; BLOCK_BYTE_SIZE],
        fast_pair_data_encryptor: Option<&Self::DataEncryptor>,
        write_account_key_callback: Box<dyn FnOnce(Option<AccountKeyFailure>)>,
    );

    /// Writes `name` to the Additional Data characteristic as a personalized
    /// name.
    fn write_personalized_name(
        &self,
        name: &str,
        provider_address: &str,
        fast_pair_data_encryptor: Option<&Self::DataEncryptor>,
        write_additional_data_callback: Box<dyn FnOnce(Option<PairFailure>)>,
    );

    /// Whether this client has an active GATT connection.
    fn is_connected(&self) -> bool;
}
