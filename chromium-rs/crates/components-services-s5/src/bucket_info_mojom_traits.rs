// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/public/mojom/buckets/bucket_info_mojom_traits.{h,cc}`:
//! `StructTraits<storage::mojom::BucketInfoDataView, storage::BucketInfo>`.
//!
//! The generated mojom struct is `BucketInfoMojom`. Its nested values (the
//! storage key, the name and the expiration) are read by the generated
//! deserializer, so `read` cannot fail here.

use chromium_base::time::Time;
use chromium_mojom::components::services::storage::public::mojom::buckets::bucket_info::BucketInfo as BucketInfoMojom;
use chromium_mojom::third_party::blink::public::mojom::quota::quota_types::BucketDurability;
use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;
use components_services_s1::storage::buckets::bucket_id::BucketId;
use components_services_s1::storage::buckets::bucket_info::BucketInfo;

/// `StructTraits::id`.
pub fn id(bucket: &BucketInfo) -> i64 {
    bucket.id.get_unsafe_value() as i64
}

/// `StructTraits::storage_key`.
pub fn storage_key(bucket: &BucketInfo) -> &StorageKey {
    &bucket.storage_key
}

/// `StructTraits::name`: the bytes of the name.
pub fn name(bucket: &BucketInfo) -> &[u8] {
    &bucket.name
}

/// `StructTraits::expiration`.
pub fn expiration(bucket: &BucketInfo) -> &Time {
    &bucket.expiration
}

/// `StructTraits::quota`. The quota is an `int64_t` that is sent as a
/// `uint64_t`, as the C++ implicit conversion does.
pub fn quota(bucket: &BucketInfo) -> u64 {
    bucket.quota as u64
}

/// `StructTraits::persistent`.
pub fn persistent(bucket: &BucketInfo) -> bool {
    bucket.persistent
}

/// `StructTraits::durability`.
pub fn durability(bucket: &BucketInfo) -> BucketDurability {
    bucket.durability
}

/// `StructTraits::Read`. The mojom `quota` is read as the bucket's `int64_t`
/// quota, and the `id` as the bucket ID.
pub fn read(data: BucketInfoMojom) -> BucketInfo {
    BucketInfo::new(
        BucketId::from_unsafe_value(data.id as u64),
        data.storage_key,
        data.name.into_bytes(),
        data.expiration,
        data.quota as i64,
        data.persistent,
        data.durability,
    )
}
