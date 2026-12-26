// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/product_key_and_version.h` and `.cc`.

/// `ProductKeyAndVersion`: a per-product symmetric key with its version (also
/// called the product key epoch on the server).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProductKeyAndVersion {
    /// Raw product key bytes.
    pub key: Vec<u8>,
    /// Key version (epoch) assigned by the security domain service.
    pub version: i32,
}

impl ProductKeyAndVersion {
    /// The C++ constructor `ProductKeyAndVersion(std::vector<uint8_t> key,
    /// int version)`.
    pub fn new(key: Vec<u8>, version: i32) -> Self {
        Self { key, version }
    }
}
