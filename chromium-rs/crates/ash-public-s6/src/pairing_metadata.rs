// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/repository/fast_pair/pairing_metadata.h` and `.cc`.

/// `ash::quick_pair::PairingMetadata`. The device metadata is owned by the
/// repository, so this holds a borrow of it, and `None` where the C++ pointer
/// is null.
pub struct PairingMetadata<'a, M: ?Sized> {
    /// The device metadata, not owned.
    pub device_metadata: Option<&'a M>,
    /// The account key.
    pub account_key: Vec<u8>,
}

impl<'a, M: ?Sized> PairingMetadata<'a, M> {
    /// `PairingMetadata(DeviceMetadata*, std::vector<uint8_t>)`.
    pub fn new(device_metadata: Option<&'a M>, account_key: Vec<u8>) -> Self {
        Self {
            device_metadata,
            account_key,
        }
    }
}

impl<M: ?Sized> Clone for PairingMetadata<'_, M> {
    fn clone(&self) -> Self {
        Self {
            device_metadata: self.device_metadata,
            account_key: self.account_key.clone(),
        }
    }
}
