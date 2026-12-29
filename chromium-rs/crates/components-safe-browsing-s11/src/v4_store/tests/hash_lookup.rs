// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

/// A hash prefix map of the given prefix sizes, written to the disk of the
/// store, as the C++ tests do with `HashPrefixMap map(store_path_)`.
fn map_with(fixture: &V4StoreTest, entries: &[(PrefixSize, &[u8])]) -> HashPrefixMap {
    let mut map = HashPrefixMap::new(
        &fixture.store_path,
        None,
        components_safe_browsing_s6::hash_prefix_container::DEFAULT_BUFFER_SIZE,
    );
    for (prefix_size, data) in entries {
        map.append(*prefix_size, data);
    }
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(map.write_to_disk(&mut sb_file_format).is_some());
    map
}

/// A store with the given prefix sizes in its hash prefix map, written to disk.
fn store_with(fixture: &V4StoreTest, entries: &[(PrefixSize, &[u8])]) -> V4Store {
    let mut store = fixture.store(4, true, false);
    for (prefix_size, data) in entries {
        store.hash_prefix_map.append(*prefix_size, data);
    }
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(store
        .hash_prefix_map
        .write_to_disk(&mut sb_file_format)
        .is_some());
    store
}

#[test]
fn test_hash_prefix_exists_at_the_beginning() {
    let fixture = V4StoreTest::new();
    let mut map = map_with(&fixture, &[(5, b"abcdebbbbbccccc")]);
    let hash_prefix = b"abcde".to_vec();
    assert_eq!(hash_prefix, map.get_matching_hash_prefix(&hash_prefix));
}

#[test]
fn test_hash_prefix_exists_in_the_middle() {
    let fixture = V4StoreTest::new();
    let mut map = map_with(&fixture, &[(5, b"abcdebbbbbccccc")]);
    let hash_prefix = b"bbbbb".to_vec();
    assert_eq!(hash_prefix, map.get_matching_hash_prefix(&hash_prefix));
}

#[test]
fn test_hash_prefix_exists_at_the_end() {
    let fixture = V4StoreTest::new();
    let mut map = map_with(&fixture, &[(5, b"abcdebbbbbccccc")]);
    let hash_prefix = b"ccccc".to_vec();
    assert_eq!(hash_prefix, map.get_matching_hash_prefix(&hash_prefix));
}

#[test]
fn test_hash_prefix_exists_at_the_beginning_of_even() {
    let fixture = V4StoreTest::new();
    let mut map = map_with(&fixture, &[(5, b"abcdebbbbb")]);
    let hash_prefix = b"abcde".to_vec();
    assert_eq!(hash_prefix, map.get_matching_hash_prefix(&hash_prefix));
}

#[test]
fn test_hash_prefix_exists_at_the_end_of_even() {
    let fixture = V4StoreTest::new();
    let mut map = map_with(&fixture, &[(5, b"abcdebbbbb")]);
    let hash_prefix = b"bbbbb".to_vec();
    assert_eq!(hash_prefix, map.get_matching_hash_prefix(&hash_prefix));
}

#[test]
fn test_hash_prefix_does_not_exist_in_concatenated_list() {
    let fixture = V4StoreTest::new();
    let mut map = map_with(&fixture, &[(5, b"abcdebbbbb")]);
    let hash_prefix = b"bbbbc".to_vec();
    assert!(map.get_matching_hash_prefix(&hash_prefix).is_empty());
}

#[test]
fn test_full_hash_exists_in_map_with_single_size() {
    let fixture = V4StoreTest::new();
    let mut store = store_with(
        &fixture,
        &[(
            32,
            b"0111222233334444555566667777888811112222333344445555666677778888",
        )],
    );
    let full_hash = b"11112222333344445555666677778888";
    assert_eq!(
        b"11112222333344445555666677778888".as_slice(),
        store.get_matching_hash_prefix(full_hash).as_slice()
    );
}

#[test]
fn test_full_hash_exists_in_map_with_different_sizes() {
    let fixture = V4StoreTest::new();
    let mut store = store_with(
        &fixture,
        &[
            (4, b"22223333aaaa"),
            (32, b"11112222333344445555666677778888"),
        ],
    );
    let full_hash = b"11112222333344445555666677778888";
    assert_eq!(
        b"11112222333344445555666677778888".as_slice(),
        store.get_matching_hash_prefix(full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_exists_in_map_with_single_size() {
    let fixture = V4StoreTest::new();
    let mut store = store_with(&fixture, &[(4, b"22223333aaaa")]);
    let full_hash = b"22222222222222222222222222222222";
    assert_eq!(
        b"2222".as_slice(),
        store.get_matching_hash_prefix(full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_exists_in_map_with_different_sizes() {
    let fixture = V4StoreTest::new();
    let mut store = store_with(&fixture, &[(4, b"22223333aaaa"), (5, b"11111hhhhh")]);
    let full_hash = b"22222222222222222222222222222222";
    assert_eq!(
        b"2222".as_slice(),
        store.get_matching_hash_prefix(full_hash).as_slice()
    );
}

#[test]
fn test_hash_prefix_does_not_exist_in_map_with_different_sizes() {
    let fixture = V4StoreTest::new();
    let mut store = store_with(&fixture, &[(4, b"3333aaaa"), (5, b"11111hhhhh")]);
    let full_hash = b"22222222222222222222222222222222";
    assert!(store.get_matching_hash_prefix(full_hash).is_empty());
}

#[test]
fn get_matching_hash_prefix_size_32_or_21() {
    let fixture = V4StoreTest::new();
    let prefix = b"0123".to_vec();
    let mut store = store_with(&fixture, &[(4, b"0123")]);
    let full_hash_21 = b"0123456789ABCDEF01234";
    assert_eq!(prefix, store.get_matching_hash_prefix(full_hash_21));
    let full_hash_32 = b"0123456789ABCDEF0123456789ABCDEF";
    assert_eq!(prefix, store.get_matching_hash_prefix(full_hash_32));
    // This hits a DCHECK so it is release mode only.
    #[cfg(not(debug_assertions))]
    {
        let full_hash_22 = b"0123456789ABCDEF012345";
        assert_eq!(prefix, store.get_matching_hash_prefix(full_hash_22));
    }
}
