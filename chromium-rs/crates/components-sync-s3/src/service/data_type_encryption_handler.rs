// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/data_type_encryption_handler.h`.

use components_sync_base_2::data_type::DataTypeSet;

/// `DataTypeEncryptionHandler`.
pub trait DataTypeEncryptionHandler {
    /// `HasCryptoError`: whether an error prevents encryption or decryption. The
    /// UI does not necessarily show an error for it, as the error may be fixed
    /// without the user.
    fn has_crypto_error(&self) -> bool;

    /// `GetAllEncryptedDataTypes`: the current set of encrypted types.
    fn get_all_encrypted_data_types(&self) -> DataTypeSet;
}
