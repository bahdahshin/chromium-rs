// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/public/cpp/buckets/bucket_init_params.{h,cc}`.

use chromium_base::time::Time;
use chromium_mojom::third_party::blink::public::mojom::quota::quota_types::BucketDurability;
use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;

use super::constants::DEFAULT_BUCKET_NAME;

/// The attributes used to create a bucket in the database.
#[derive(Clone, Debug, PartialEq)]
pub struct BucketInitParams {
    pub storage_key: StorageKey,
    /// Bytes, as in the C++ `std::string`.
    pub name: Vec<u8>,
    /// Null when not specified.
    pub expiration: Time,
    /// Zero when not specified.
    pub quota: i64,
    /// `None` when not specified.
    pub persistent: Option<bool>,
    /// `None` when not specified.
    pub durability: Option<BucketDurability>,
}

impl BucketInitParams {
    /// `BucketInitParams(StorageKey, const std::string&)`.
    pub fn new(storage_key: StorageKey, name: &[u8]) -> Self {
        Self {
            storage_key,
            name: name.to_vec(),
            expiration: Time::default(),
            quota: 0,
            persistent: None,
            durability: None,
        }
    }

    /// `ForDefaultBucket`: the default bucket for a storage key.
    pub fn for_default_bucket(storage_key: &StorageKey) -> Self {
        Self::new(storage_key.clone(), DEFAULT_BUCKET_NAME)
    }
}
