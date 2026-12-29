// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/public/cpp/buckets/bucket_info.{h,cc}`.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use chromium_base::time::Time;
use chromium_mojom::third_party::blink::public::mojom::quota::quota_types::BucketDurability;
use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;

use super::bucket_id::BucketId;
use super::bucket_locator::BucketLocator;
use super::constants::DEFAULT_BUCKET_NAME;

/// Snapshot of a bucket's information in the quota database.
///
/// Properties that the Storage Buckets API can update, like `expiration` and
/// `quota`, may get out of sync with the database. The database is the source
/// of truth.
///
/// Equality and ordering compare only `id`, as in C++.
#[derive(Clone, Debug)]
pub struct BucketInfo {
    pub id: BucketId,
    pub storage_key: StorageKey,
    /// Bucket names are bytes, as in the C++ `std::string`.
    pub name: Vec<u8>,
    pub expiration: Time,
    pub quota: i64,
    pub persistent: bool,
    pub durability: BucketDurability,
}

impl BucketInfo {
    /// `BucketInfo(BucketId, StorageKey, std::string, Time, int64_t, bool,
    /// BucketDurability)`.
    pub fn new(
        id: BucketId,
        storage_key: StorageKey,
        name: Vec<u8>,
        expiration: Time,
        quota: i64,
        persistent: bool,
        durability: BucketDurability,
    ) -> Self {
        Self {
            id,
            storage_key,
            name,
            expiration,
            quota,
            persistent,
            durability,
        }
    }

    /// `ToBucketLocator`.
    pub fn to_bucket_locator(&self) -> BucketLocator {
        BucketLocator::new(
            self.id,
            self.storage_key.clone(),
            self.name == DEFAULT_BUCKET_NAME,
        )
    }

    pub fn is_default(&self) -> bool {
        self.name == DEFAULT_BUCKET_NAME
    }

    pub fn is_null(&self) -> bool {
        self.id.is_null()
    }
}

impl Default for BucketInfo {
    fn default() -> Self {
        Self {
            id: BucketId::default(),
            storage_key: StorageKey::default(),
            name: Vec::new(),
            expiration: Time::default(),
            quota: 0,
            persistent: false,
            durability: BucketDurability::kRelaxed,
        }
    }
}

impl PartialEq for BucketInfo {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for BucketInfo {}

impl PartialOrd for BucketInfo {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BucketInfo {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

/// `BucketInfosToBucketLocators`. The result uses the plain ordering of
/// [`BucketLocator`], not [`CompareBucketLocators`].
pub fn bucket_infos_to_bucket_locators(
    bucket_infos: &BTreeSet<BucketInfo>,
) -> BTreeSet<BucketLocator> {
    bucket_infos
        .iter()
        .map(BucketInfo::to_bucket_locator)
        .collect()
}
