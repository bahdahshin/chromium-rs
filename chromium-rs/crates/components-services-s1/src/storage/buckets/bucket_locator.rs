// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/public/cpp/buckets/bucket_locator.{h,cc}`.

use std::cmp::Ordering;

use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;

use super::bucket_id::BucketId;

/// Information used to locate a bucket's data on disk or in databases. It does
/// not change during the bucket's lifetime.
///
/// Equality and ordering are the derived ones over `id`, `storage_key` and
/// `is_default`, in that order, as the C++ defaulted operators are. Use
/// [`CompareBucketLocators`] for maps where default buckets match with or
/// without an id.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct BucketLocator {
    /// Only positive ids are valid. A default bucket without a specified id can
    /// be represented with `id` zero.
    pub id: BucketId,
    pub storage_key: StorageKey,
    pub is_default: bool,
}

impl BucketLocator {
    /// `BucketLocator(BucketId, StorageKey, bool)`.
    pub fn new(id: BucketId, storage_key: StorageKey, is_default: bool) -> Self {
        Self {
            id,
            storage_key,
            is_default,
        }
    }

    /// `ForDefaultBucket`: a default bucket with no id.
    pub fn for_default_bucket(storage_key: StorageKey) -> Self {
        Self {
            id: BucketId::default(),
            storage_key,
            is_default: true,
        }
    }

    /// True for the null locator, which is the default one.
    pub fn is_null(&self) -> bool {
        *self == BucketLocator::default()
    }

    /// Returns true if `self` and `other` refer to the same bucket.
    pub fn is_equivalent_to(&self, other: &BucketLocator) -> bool {
        *self == *other
            || (self.is_default
                && (self.storage_key == other.storage_key && self.is_default == other.is_default))
    }
}

/// A comparator for maps that take into account that default buckets can be
/// represented with or without a bucket id.
#[derive(Clone, Copy, Debug, Default)]
pub struct CompareBucketLocators;

impl CompareBucketLocators {
    /// `operator()`. Returns true if `a` sorts before `b`. Equivalent locators
    /// are never less than each other.
    pub fn compare(&self, a: &BucketLocator, b: &BucketLocator) -> bool {
        // Default buckets match regardless of id, since the id can be blank.
        if a.is_equivalent_to(b) {
            return false;
        }
        // The plain operator< does not give a strict weak ordering here.
        let key_a = (&a.storage_key, a.is_default, a.id);
        let key_b = (&b.storage_key, b.is_default, b.id);
        key_a.partial_cmp(&key_b) == Some(Ordering::Less)
    }
}
