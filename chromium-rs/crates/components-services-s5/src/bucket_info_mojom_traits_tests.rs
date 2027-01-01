// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `bucket_info_mojom_traits`. The C++ test serializes with the
//! generated code. Here the mojom struct is built from the getters, and `read`
//! takes it back. The storage key of each bucket has the origin of its URL text
//! (scheme, host and port, set by hand as `CreateFromStringForTesting` would
//! set them for a first-party key). The site fields are left at their defaults,
//! since the round trip compares the keys as they are.

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::components::services::storage::public::mojom::buckets::bucket_info::BucketInfo as BucketInfoMojom;
use chromium_mojom::third_party::blink::public::mojom::quota::quota_types::BucketDurability;
use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;
use chromium_mojom::url::mojom::origin::Origin;
use components_services_s1::storage::buckets::bucket_id::BucketId;
use components_services_s1::storage::buckets::bucket_info::BucketInfo;
use components_services_s1::storage::buckets::constants::DEFAULT_BUCKET_NAME;

use crate::bucket_info_mojom_traits::{
    durability, expiration, id, name, persistent, quota, read, storage_key,
};

/// The storage key of the first-party origin `http://<host>/`.
fn http_storage_key(host: &str) -> StorageKey {
    StorageKey {
        origin: Origin {
            scheme: "http".to_owned(),
            host: host.to_owned(),
            port: 80,
            nonce_if_opaque: None,
        },
        ..Default::default()
    }
}

/// `mojo::test::SerializeAndDeserialize` with the getters of the traits.
fn round_trip(original: &BucketInfo) -> BucketInfo {
    let data = BucketInfoMojom {
        id: id(original),
        storage_key: storage_key(original).clone(),
        name: String::from_utf8(name(original).to_vec()).expect("the name is UTF-8"),
        expiration: *expiration(original),
        quota: quota(original),
        persistent: persistent(original),
        durability: durability(original),
    };
    read(data)
}

fn assert_same(expected: &BucketInfo, actual: &BucketInfo) {
    // `PartialEq` of BucketInfo compares only the ID, as in C++. The other
    // fields are compared here as well.
    assert_eq!(expected, actual);
    assert_eq!(expected.name, actual.name);
    assert_eq!(expected.expiration, actual.expiration);
    assert_eq!(expected.quota, actual.quota);
    assert_eq!(expected.persistent, actual.persistent);
    assert_eq!(expected.durability, actual.durability);
    assert_eq!(expected.storage_key, actual.storage_key);
}

#[test]
fn serialize_and_deserialize() {
    let now = Time::from_time_t(1_767_225_600);
    let test_keys = [
        BucketInfo::new(
            BucketId::from_unsafe_value(1),
            http_storage_key("example"),
            DEFAULT_BUCKET_NAME.to_vec(),
            Time::default(),
            0,
            true,
            BucketDurability::kRelaxed,
        ),
        BucketInfo::new(
            BucketId::from_unsafe_value(123),
            http_storage_key("google.com"),
            b"inbox".to_vec(),
            now + TimeDelta::from_days(1),
            100,
            true,
            BucketDurability::kStrict,
        ),
        BucketInfo::new(
            BucketId::from_unsafe_value(1000),
            http_storage_key("test.com"),
            b"drafts".to_vec(),
            now - TimeDelta::from_days(1),
            1234,
            false,
            BucketDurability::kStrict,
        ),
    ];
    for original in &test_keys {
        let copied = round_trip(original);
        assert_same(original, &copied);
    }
}

#[test]
fn name_keeps_its_bytes() {
    let bucket = BucketInfo::new(
        BucketId::from_unsafe_value(7),
        StorageKey::default(),
        b"default".to_vec(),
        Time::default(),
        0,
        false,
        BucketDurability::kRelaxed,
    );
    assert_eq!(name(&bucket), b"default");
    assert_eq!(id(&bucket), 7);
    assert_eq!(quota(&bucket), 0);
}
