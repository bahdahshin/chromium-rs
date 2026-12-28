// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

use crypto_s1::hash::sha256;

#[test]
fn test_add_unlumped_hashes_with_invalid_addition() {
    let mut prefix_map = BTreeMap::new();
    assert_eq!(
        ApplyUpdateResult::AdditionsSizeUnexpectedFailure,
        V4Store::add_unlumped_hashes(5, b"a", &mut prefix_map)
    );
    assert!(prefix_map.is_empty());
}

#[test]
fn test_add_unlumped_hashes_with_empty_string() {
    let mut prefix_map = BTreeMap::new();
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        V4Store::add_unlumped_hashes(5, b"", &mut prefix_map)
    );
    assert!(prefix_map.get(&5).is_none_or(Vec::is_empty));
}

#[test]
fn test_add_unlumped_hashes_with_too_small_prefix_size() {
    let mut prefix_map = BTreeMap::new();
    assert_eq!(
        ApplyUpdateResult::PrefixSizeTooSmallFailure,
        V4Store::add_unlumped_hashes(3, b"abcde5432100000-----", &mut prefix_map)
    );
    assert!(prefix_map.is_empty());
}

#[test]
fn test_add_unlumped_hashes_with_too_large_prefix_size() {
    let mut prefix_map = BTreeMap::new();
    assert_eq!(
        ApplyUpdateResult::PrefixSizeTooLargeFailure,
        V4Store::add_unlumped_hashes(33, b"abcde5432100000-----", &mut prefix_map)
    );
    assert!(prefix_map.is_empty());
}

#[test]
fn test_add_unlumped_hashes() {
    let mut prefix_map = BTreeMap::new();
    let prefix_size = 5;
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        V4Store::add_unlumped_hashes(prefix_size, b"abcde5432100000-----", &mut prefix_map)
    );
    assert_eq!(1, prefix_map.len());
    let hash_prefixes = prefix_map[&prefix_size].as_slice();
    assert_eq!(4 * prefix_size, hash_prefixes.len());
    assert_eq!(b"abcde5432100000-----".as_slice(), hash_prefixes);

    let prefix_size = 4;
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        V4Store::add_unlumped_hashes(prefix_size, b"abcde5432100000-----", &mut prefix_map)
    );
    assert_eq!(2, prefix_map.len());
    let hash_prefixes = prefix_map[&prefix_size].as_slice();
    assert_eq!(5 * prefix_size, hash_prefixes.len());
    assert_eq!(b"abcde5432100000-----".as_slice(), hash_prefixes);
}

#[test]
fn test_get_next_smallest_unmerged_prefix_with_empty_prefix_map() {
    let prefix_map: BTreeMap<PrefixSize, HashPrefixes> = BTreeMap::new();
    let mut iterator_map = IteratorMap::new();
    let view = view_of(&prefix_map);
    V4Store::initialize_iterator_map(&view, &mut iterator_map);

    let mut prefix = HashPrefixStr::default();
    assert!(!V4Store::get_next_smallest_unmerged_prefix(
        &view,
        &iterator_map,
        &mut prefix
    ));
}

#[test]
fn test_get_next_smallest_unmerged_prefix() {
    let mut prefix_map = BTreeMap::new();
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        V4Store::add_unlumped_hashes(5, b"-----0000054321abcde", &mut prefix_map)
    );
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        V4Store::add_unlumped_hashes(4, b"*****0000054321abcde", &mut prefix_map)
    );
    let mut iterator_map = IteratorMap::new();
    let view = view_of(&prefix_map);
    V4Store::initialize_iterator_map(&view, &mut iterator_map);

    let mut prefix = HashPrefixStr::default();
    assert!(V4Store::get_next_smallest_unmerged_prefix(
        &view,
        &iterator_map,
        &mut prefix
    ));
    assert_eq!(b"****".as_slice(), prefix.as_slice());
}

/// `hash_prefixes.substr(index * prefix_size, prefix_size)`: the prefix at
/// `index`, with `prefix_size` bytes each.
fn nth_prefix(hash_prefixes: &[u8], index: usize, prefix_size: usize) -> &[u8] {
    &hash_prefixes[index * prefix_size..(index + 1) * prefix_size]
}

/// `WriteToDisk` of the store's hash prefix map, which must succeed.
fn write_hash_prefix_map(store: &mut V4Store) {
    let mut file_format = V4StoreFileFormat::default();
    let mut sb_file_format = SbStoreFileFormat::from_v4(&mut file_format);
    assert!(store
        .hash_prefix_map
        .write_to_disk(&mut sb_file_format)
        .is_some());
}

#[test]
fn test_merge_updates_with_same_sizes_in_each_map() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"abcdefgh");
    add_hashes(&mut prefix_map_old, 5, b"54321abcde");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 4, b"----1111bbbb");
    add_hashes(&mut prefix_map_additions, 5, b"22222bcdef");

    let mut store = fixture.store(4, true, false);
    // Proof of checksum validity using python:
    // >>> import hashlib
    // >>> m = hashlib.sha256()
    // >>> m.update("----11112222254321abcdabcdebbbbbcdefefgh")
    // >>> m.digest()
    let expected_checksum: &[u8] = b"\xBC\xB3\xEDk\xE3x\xD1(\xA9\xEDz7]x\x18\xBDn]\xA5\xA8R\xF7\xAB\xCF\xC1\xA3\xA3\xC5Z,\xA6o";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            None,
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    assert_eq!(2, prefix_map.len());

    let hash_prefixes = prefix_map[&4];
    assert_eq!(5 * 4, hash_prefixes.len());
    assert_eq!(b"----", nth_prefix(hash_prefixes, 0, 4));
    assert_eq!(b"1111", nth_prefix(hash_prefixes, 1, 4));
    assert_eq!(b"abcd", nth_prefix(hash_prefixes, 2, 4));
    assert_eq!(b"bbbb", nth_prefix(hash_prefixes, 3, 4));
    assert_eq!(b"efgh", nth_prefix(hash_prefixes, 4, 4));

    let hash_prefixes = prefix_map[&5];
    assert_eq!(4 * 5, hash_prefixes.len());
    assert_eq!(b"22222", nth_prefix(hash_prefixes, 0, 5));
    assert_eq!(b"54321", nth_prefix(hash_prefixes, 1, 5));
    assert_eq!(b"abcde", nth_prefix(hash_prefixes, 2, 5));
    assert_eq!(b"bcdef", nth_prefix(hash_prefixes, 3, 5));
}

#[test]
fn test_merge_updates_with_different_sizes_in_each_map() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"1111abcdefgh");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 5, b"22222bcdef");

    let mut store = fixture.store(4, true, false);
    let expected_checksum: &[u8] = b"\xA5\x8B\xCAsD\xC7\xF9\xCE\xD2\xF4\x04=\xB2\x22\x82\x1A\xC1\xB8\x1F\x10\x0D\x0B\x9A\x93\xFD\xE1\xB8B\x1Eh\xF7\xB4";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            None,
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    assert_eq!(2, prefix_map.len());
    assert_eq!(b"1111abcdefgh".as_slice(), prefix_map[&4]);
    assert_eq!(b"22222bcdef".as_slice(), prefix_map[&5]);
}

#[test]
fn test_merge_updates_old_map_runs_out_first() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"00001111");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 4, b"2222");

    let mut store = fixture.store(4, true, false);
    let expected_checksum: &[u8] = b"\x84\x92\x0ET\xED\xF7\x97C\xCE}\xFFE\x01\xAB-\x08>\xDB\x95\x08\xD8H\xD5\x1D\xF9]8x\xA4\xD4\xC2\xFA";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            None,
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    assert_eq!(1, prefix_map.len());

    let hash_prefixes = prefix_map[&4];
    assert_eq!(3 * 4, hash_prefixes.len());
    assert_eq!(b"0000", nth_prefix(hash_prefixes, 0, 4));
    assert_eq!(b"1111", nth_prefix(hash_prefixes, 1, 4));
    assert_eq!(b"2222", nth_prefix(hash_prefixes, 2, 4));
}

#[test]
fn test_merge_updates_additions_map_runs_out_first() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"2222");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 4, b"00001111");

    let mut store = fixture.store(4, true, false);
    let expected_checksum: &[u8] = b"\x84\x92\x0ET\xED\xF7\x97C\xCE}\xFFE\x01\xAB-\x08>\xDB\x95\x08\xD8H\xD5\x1D\xF9]8x\xA4\xD4\xC2\xFA";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            None,
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    assert_eq!(1, prefix_map.len());

    let hash_prefixes = prefix_map[&4];
    assert_eq!(3 * 4, hash_prefixes.len());
    assert_eq!(b"0000", nth_prefix(hash_prefixes, 0, 4));
    assert_eq!(b"1111", nth_prefix(hash_prefixes, 1, 4));
    assert_eq!(b"2222", nth_prefix(hash_prefixes, 2, 4));
}

#[test]
fn test_merge_updates_fails_for_repeated_hash_prefix() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"2222");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 4, b"2222");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        ApplyUpdateResult::AdditionsHasExistingPrefixFailure,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            None,
            &[]
        )
    );
}

#[test]
fn test_merge_updates_fails_when_removals_index_too_large() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"2222");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 4, b"11113333");

    // Even though the merged map could have size 3 without removals, the
    // removals index should only count the entries in the old map.
    let mut store = fixture.store(4, true, false);
    // old_store: ["2222"]
    let raw_removals = [1];
    assert_eq!(
        ApplyUpdateResult::RemovalsIndexTooLargeFailure,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            &[]
        )
    );
}

#[test]
fn test_merge_updates_fails_when_removals_index_negative() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"2222");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 4, b"11113333");

    let mut store = fixture.store(4, true, false);
    let raw_removals = [-1];
    assert_eq!(
        ApplyUpdateResult::RemovalsIndexNegativeFailure,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            &[]
        )
    );
}

#[test]
fn test_merge_update_fast_path_with_removals() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"0000111122223333444455556666");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 4, b"1515252550507777");

    let mut store = fixture.store(4, true, false);
    // Remove "1111" (index 1), "4444" (index 4)
    let raw_removals = [1, 4];

    // Remaining: 0000, 2222, 3333, 5555, 6666
    // Additions: 1515, 2525, 5050, 7777
    // Resulting sorted: 0000, 1515, 2222, 2525, 3333, 5050, 5555, 6666, 7777
    let expected_checksum = sha256(
        &ReferencePrimitives,
        b"000015152222252533335050555566667777",
    );

    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            &expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let view = store.hash_prefix_map.view();
    assert_eq!(1, view.len());
    assert_eq!(b"000015152222252533335050555566667777".as_slice(), view[&4]);
}

#[test]
fn test_merge_update_fast_path_empty_lists() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    // The result is not checked: the map is built from the same hashes below.
    let _ignored = V4Store::add_unlumped_hashes(4, b"11112222", &mut prefix_map_old);
    let mut prefix_map_empty = BTreeMap::new();
    prefix_map_empty.insert(4, HashPrefixes::new());

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_empty),
            None,
            &[]
        )
    );
    write_hash_prefix_map(&mut store);
    assert_eq!(1, store.hash_prefix_map.view().len());
    assert_eq!(b"11112222".as_slice(), store.hash_prefix_map.view()[&4]);

    store.hash_prefix_map.clear();
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_empty),
            &view_of(&prefix_map_old),
            None,
            &[]
        )
    );
    write_hash_prefix_map(&mut store);
    assert_eq!(1, store.hash_prefix_map.view().len());
    assert_eq!(b"11112222".as_slice(), store.hash_prefix_map.view()[&4]);
}

#[test]
fn test_merge_update_fast_path_multiple_removals_in_a_row() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    let _ignored = V4Store::add_unlumped_hashes(4, b"0000111122223333", &mut prefix_map_old);
    let mut prefix_map_additions = BTreeMap::new();
    let _ignored = V4Store::add_unlumped_hashes(4, b"1515", &mut prefix_map_additions);

    let mut store = fixture.store(4, true, false);
    let raw_removals = [1, 2];

    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            &[]
        )
    );
    write_hash_prefix_map(&mut store);
    assert_eq!(1, store.hash_prefix_map.view().len());
    assert_eq!(b"000015153333".as_slice(), store.hash_prefix_map.view()[&4]);
}

#[test]
fn test_verify_checksum_fast_path() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    store.hash_prefix_map.append(4, b"000011112222");
    store.expected_checksum = sha256(&ReferencePrimitives, b"000011112222").to_vec();

    write_hash_prefix_map(&mut store);

    assert!(store.verify_checksum());

    store.expected_checksum = vec![b'0'; 32];
    assert!(!store.verify_checksum());
}

#[test]
fn test_verify_checksum_valid_store_checksum_empty_histogram() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    store.hash_prefix_map.append(4, b"000011112222");
    store.base.has_valid_data = true;

    // Case 1: expected_checksum_ is empty.
    store.expected_checksum = Vec::new();
    assert!(store.verify_checksum());
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty.V4StoreTest",
        1,
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty",
        1,
    );

    // Case 2: expected_checksum_ is not empty.
    store.expected_checksum = sha256(&ReferencePrimitives, b"000011112222").to_vec();

    write_hash_prefix_map(&mut store);

    assert!(store.verify_checksum());
    // We expect one more sample for "false" (not empty).
    assert_eq!(
        1,
        histograms().count(
            "SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty.V4StoreTest",
            0
        )
    );
    assert_eq!(
        2,
        histograms()
            .total("SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty.V4StoreTest")
    );

    assert_eq!(
        1,
        histograms().count(
            "SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty",
            0
        )
    );
    assert_eq!(
        2,
        histograms().total("SafeBrowsing.V4Store.VerifyChecksum.ValidStoreChecksumEmpty")
    );
}

#[test]
fn test_merge_updates_removes_only_element() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"2222");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 5, b"1111133333");

    let mut store = fixture.store(4, true, false);
    // old_store: ["2222"]
    let raw_removals = [0]; // Removes "2222"
    let expected_checksum: &[u8] = b"\xE6\xB0\x01\x12\x89\x83\xF0/\xE7\xD2\xE6\xDC\x16\xB9\x8C+\xA2\xB3\x9E\x89<,\x88B3\xA5\xB1D\x9E\x9E'\x14";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let view = store.hash_prefix_map.view();
    assert_eq!(1, view.len());
    assert_eq!(b"1111133333".as_slice(), view[&5]);
}

#[test]
fn test_merge_updates_removes_first_element() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"22224444");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 5, b"1111133333");

    let mut store = fixture.store(4, true, false);
    // old_store: ["2222", "4444"]
    let raw_removals = [0]; // Removes "2222"
    let expected_checksum: &[u8] = b"\x9D\xF3\xF2\x82\x00\x1E{\xDF\xCD\xC0V\xBE\xD6<\x85D7=\xB5v\xAD\x081\xC9\xB3A\xACb\xF1lf\xA4";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    // The size is 2 since we reserve space anyway.
    assert_eq!(2, prefix_map.len());
    assert_eq!(b"4444".as_slice(), prefix_map[&4]);
    assert_eq!(b"1111133333".as_slice(), prefix_map[&5]);
}

#[test]
fn test_merge_updates_removes_middle_element() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"222233334444");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 5, b"1111133333");

    let mut store = fixture.store(4, true, false);
    // old_store: ["2222", "3333", "4444"]
    let raw_removals = [1]; // Removes "3333"
    let expected_checksum: &[u8] = b"\xFA-A\x15{\x17\x00>\xAE8\xACigR\xD1\x93<\xB2\xC9\xB5\x81\xC0\xFB\xBB\x02\x0C\xAFpN\xEA44";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    // The size is 2 since we reserve space anyway.
    assert_eq!(2, prefix_map.len());
    assert_eq!(b"22224444".as_slice(), prefix_map[&4]);
    assert_eq!(b"1111133333".as_slice(), prefix_map[&5]);
}

#[test]
fn test_merge_updates_removes_last_element() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"222233334444");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 5, b"1111133333");

    let mut store = fixture.store(4, true, false);
    // old_store: ["2222", "3333", "4444"]
    let raw_removals = [2]; // Removes "4444"
    let expected_checksum: &[u8] = b"a\xE1\xAD\x96\xFE\xA6A\xCA~7W\xF6z\xD8\x0A\xCA?\x96\x8A\x17U\x05\x0B\x0D\x88]\x0A\xB2JX\xC4S";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    // The size is 2 since we reserve space anyway.
    assert_eq!(2, prefix_map.len());
    assert_eq!(b"22223333".as_slice(), prefix_map[&4]);
    assert_eq!(b"1111133333".as_slice(), prefix_map[&5]);
}

#[test]
fn test_merge_updates_removes_when_old_has_different_sizes() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"222233334444");
    add_hashes(&mut prefix_map_old, 5, b"aaaaabbbbb");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 5, b"1111133333");

    let mut store = fixture.store(4, true, false);
    // old_store: ["2222", "3333", "4444", "aaaaa", "bbbbb"]
    let raw_removals = [3]; // Removes "aaaaa"
    let expected_checksum: &[u8] = b"\xA7OG\x9D\x83.\x9D-f\x8A\x0E\x8B\x0D&\x196\xE3\xF0\xEFTi\xA7\x05\xEA\xF7ej,\xA8\x9D\xAD\x91";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    // The size is 2 since we reserve space anyway.
    assert_eq!(2, prefix_map.len());
    assert_eq!(b"222233334444".as_slice(), prefix_map[&4]);
    assert_eq!(b"1111133333bbbbb".as_slice(), prefix_map[&5]);
}

#[test]
fn test_merge_updates_removes_multiple_across_different_sizes() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"22223333aaaa");
    add_hashes(&mut prefix_map_old, 5, b"3333344444bbbbb");
    let mut prefix_map_additions = BTreeMap::new();
    add_hashes(&mut prefix_map_additions, 5, b"11111");

    let mut store = fixture.store(4, true, false);
    // old_store: ["2222", "3333", "33333", "44444", "aaaa", "bbbbb"]
    let raw_removals = [1, 3]; // Removes "3333" and "44444"
    let expected_checksum: &[u8] =
        b"!D\xB7&L\xA7&G0\x85\xB4E\xDD\x10\x22\x9A\xCA\xF13^\x83w\xBBL\x19n\xAD\xBDM\x9Db\x9F";
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.merge_update(
            &view_of(&prefix_map_old),
            &view_of(&prefix_map_additions),
            Some(&raw_removals),
            expected_checksum
        )
    );
    write_hash_prefix_map(&mut store);

    let prefix_map = store.hash_prefix_map.view();
    // The size is 2 since we reserve space anyway.
    assert_eq!(2, prefix_map.len());
    assert_eq!(b"2222aaaa".as_slice(), prefix_map[&4]);
    assert_eq!(b"1111133333bbbbb".as_slice(), prefix_map[&5]);
}
