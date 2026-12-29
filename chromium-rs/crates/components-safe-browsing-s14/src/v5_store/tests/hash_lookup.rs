// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `GetMatchingHashPrefix`.

use super::*;

#[test]
fn test_get_matching_hash_prefix_16_bytes() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(16, true, true);
    let prefix_16 = vec![b'x'; 16];
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, &prefix_16);

    assert_eq!(prefix_16, store.get_matching_hash_prefix(&prefix_16));

    let non_matching_full_hash_16 = vec![b'y'; 16];
    assert!(store
        .get_matching_hash_prefix(&non_matching_full_hash_16)
        .is_empty());
}

#[test]
fn test_get_matching_hash_prefix_32_bytes() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(32, true, false);
    let prefix_32 = vec![b'a'; 32];
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, &prefix_32);

    assert_eq!(prefix_32, store.get_matching_hash_prefix(&prefix_32));

    let non_matching_full_hash_32 = vec![b'b'; 32];
    assert!(store
        .get_matching_hash_prefix(&non_matching_full_hash_32)
        .is_empty());
}

#[test]
fn test_get_matching_hash_prefix_uninitialized() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    let full_hash = vec![b'a'; 32];
    assert!(store.get_matching_hash_prefix(&full_hash).is_empty());
}

/// A full hash that starts with `prefix`, followed by 28 bytes of `filler`.
fn full_hash_with_prefix(prefix: &str, filler: u8) -> Vec<u8> {
    let mut full_hash = prefix.as_bytes().to_vec();
    full_hash.extend(std::iter::repeat_n(filler, 28));
    full_hash
}

#[test]
fn test_hash_prefix_exists_at_the_beginning() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, b"111122223333");
    let full_hash = full_hash_with_prefix("1111", b'a');
    assert_eq!(
        b"1111",
        store.get_matching_hash_prefix(&full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_exists_in_the_middle() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, b"111122223333");
    let full_hash = full_hash_with_prefix("2222", b'a');
    assert_eq!(
        b"2222",
        store.get_matching_hash_prefix(&full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_exists_at_the_end() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, b"111122223333");
    let full_hash = full_hash_with_prefix("3333", b'a');
    assert_eq!(
        b"3333",
        store.get_matching_hash_prefix(&full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_exists_at_the_beginning_of_even() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, b"11112222");
    let full_hash = full_hash_with_prefix("1111", b'a');
    assert_eq!(
        b"1111",
        store.get_matching_hash_prefix(&full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_exists_at_the_end_of_even() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, b"11112222");
    let full_hash = full_hash_with_prefix("2222", b'a');
    assert_eq!(
        b"2222",
        store.get_matching_hash_prefix(&full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_does_not_exist_in_concatenated_list() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, b"11113333");
    let full_hash = full_hash_with_prefix("2222", b'a');
    assert!(store.get_matching_hash_prefix(&full_hash).is_empty());
}

#[test]
fn test_hash_prefix_does_not_match_overlapping_boundary() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    fixture.create_and_initialize_v5_store_with_prefixes(&mut store, b"111122223333");
    let full_hash = full_hash_with_prefix("1122", b'a');
    assert!(store.get_matching_hash_prefix(&full_hash).is_empty());
}
