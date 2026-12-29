// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `ApplyUpdate`: the merge of the additions and the removals,
//! the checksums, and the histograms of each result.

use super::*;

/// Writes a store file with one hash file `foo` that holds `old_data`, and the
/// checksum of `old_data`, as the stores of the tests do.
fn write_old_store(fixture: &V5StoreTest, old_data: &[u8]) {
    let list_details = ListDetails {
        version: Some(b"v5_old_version".to_vec()),
        hash_file: Some(V5HashFile {
            extension: Some("foo".to_owned()),
            file_size: Some(old_data.len() as u64),
            ..Default::default()
        }),
        checksum: Some(Checksum {
            sha256: Some(sha256_of(old_data)),
            ..Default::default()
        }),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));
    assert!(write_file(
        &with_extension(&fixture.store_path, "foo"),
        old_data
    ));
}

/// An update with a version and a partial or full kind, and nothing else.
fn update(version: &str, partial_update: bool) -> HashList {
    HashList {
        version: version.as_bytes().to_vec(),
        partial_update,
        ..Default::default()
    }
}

/// A four-byte additions list with one entry, the prefix `first_value`.
fn additions_with_first_value(
    first_value: u32,
    entries_count: i32,
) -> HashList_CompressedAdditionsOneof {
    HashList_CompressedAdditionsOneof::AdditionsFourBytes(RiceDeltaEncoded32Bit {
        first_value,
        rice_parameter: 3,
        entries_count,
        ..Default::default()
    })
}

/// The version is opaque data of the server. It is not text, and it goes back
/// to the server unchanged.
#[test]
fn a_version_that_is_not_text_is_kept() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    let version = b"\xff\x00\x80v".to_vec();
    let mut hash_list = update("", false);
    hash_list.version = version.clone();
    hash_list.sha256_checksum = sha256_of(&[]);

    let updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .expect("the update succeeds");
    assert_eq!(version, updated_store.get_store_state());

    let mut read_store = fixture.store(4, true, false);
    read_store.initialize();
    assert_eq!(version, read_store.get_store_state());
}

#[test]
fn apply_update_empty_succeeds() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    let hash = sha256_of(&[]);
    let mut hash_list = update("new_test_version_123", false);
    hash_list.sha256_checksum = hash.clone();

    let mut updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .expect("the update succeeds");

    assert!(updated_store.has_valid_data());
    assert_eq!(b"new_test_version_123", updated_store.get_store_state());
    assert!(fixture.hash_prefix_list(&updated_store).view().is_empty());

    fixture.verify_store_read_back("new_test_version_123", &[], &hash, false, None);
    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::Success,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(0),
        Some(V5StoreWriteResult::WriteSuccess),
        ".V5StoreTest",
    );
    // The store is a clone of the update, so verify it now as well.
    assert!(updated_store.verify_checksum());
}

#[test]
fn apply_update_empty_succeeds_through_the_callback() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    let mut hash_list = update("callback_version", false);
    hash_list.sha256_checksum = sha256_of(&[]);

    let mut updated_store = fixture
        .run_apply_update_through_callback(&mut store, Box::new(hash_list))
        .expect("the callback receives the new store");
    assert!(updated_store.has_valid_data());
    assert_eq!(b"callback_version", updated_store.get_store_state());
}

#[test]
fn apply_update_missing_checksum_failure() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    // No checksum on the update, and none on the original store.
    let hash_list = update("new_test_version_123", false);

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::ChecksumMismatchFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(0),
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_missing_checksum_succeeds_with_old_checksum() {
    // From the comments of `sha256_checksum` in safebrowsingv5.proto: when no
    // updates were provided, the server omits this field, so that the client
    // keeps the existing checksum.
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    let empty_hash = sha256_of(&[]);
    fixture.set_expected_checksum(&mut store, &empty_hash);

    let hash_list = update("new_test_version_123", false);

    let mut updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .expect("the update succeeds");
    assert!(updated_store.has_valid_data());
    assert_eq!(b"new_test_version_123", updated_store.get_store_state());
    assert!(updated_store.verify_checksum());

    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::Success,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(0),
        Some(V5StoreWriteResult::WriteSuccess),
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_with_additions() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    let expected_data = vec![0x11, 0x22, 0x33, 0x44];
    let expected_checksum = sha256_of(&expected_data);

    let mut hash_list = update("new_version_with_entries", false);
    hash_list.sha256_checksum = expected_checksum.clone();
    // A single-entry addition.
    hash_list.compressed_additions = Some(additions_with_first_value(0x1122_3344, 0));

    let mut updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .expect("the update succeeds");

    assert!(updated_store.has_valid_data());
    assert_eq!(b"new_version_with_entries", updated_store.get_store_state());
    assert_eq!(expected_data, fixture.prefixes_at(&updated_store, 4));

    // The prefix of a matching full hash is returned, and an empty prefix for a
    // full hash that does not match.
    let mut matching_full_hash = vec![0x11, 0x22, 0x33, 0x44];
    matching_full_hash.extend(std::iter::repeat_n(b'a', 28));
    assert_eq!(
        vec![0x11, 0x22, 0x33, 0x44],
        updated_store.get_matching_hash_prefix(&matching_full_hash)
    );

    let mut non_matching_full_hash = vec![0x99, 0x99, 0x99, 0x99];
    non_matching_full_hash.extend(std::iter::repeat_n(b'b', 28));
    assert!(updated_store
        .get_matching_hash_prefix(&non_matching_full_hash)
        .is_empty());

    fixture.verify_store_read_back(
        "new_version_with_entries",
        &expected_data,
        &expected_checksum,
        true,
        Some(4),
    );
    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::Success,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(1),
        Some(V5StoreWriteResult::WriteSuccess),
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_fails_additions() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    let mut hash_list = update("failed_additions", false);
    // An addition of one entry, with no encoded data, which fails to decode.
    hash_list.compressed_additions = Some(additions_with_first_value(0x1122_3344, 1));

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::RiceDecodingAdditionsFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::RanOutOfBits),
        Some(0),
        None,
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_fails_removals() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    let mut hash_list = update("failed_removals", false);
    // A removal of one entry, with no encoded data, which fails to decode.
    hash_list.compressed_removals = Some(RiceDeltaEncoded32Bit {
        first_value: 42,
        rice_parameter: 3,
        entries_count: 1,
        ..Default::default()
    });

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::RiceDecodingRemovalsFailure,
        Some(V5DecodeResult::RanOutOfBits),
        None,
        None,
        None,
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_empty_on_non_empty_store_succeeds() {
    let fixture = V5StoreTest::new();
    // One item of four bytes: 10.
    let old_data = [0x00, 0x00, 0x00, 0x0a];
    write_old_store(&fixture, &old_data);

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    // No checksum and no additions or removals in the update. The checksum of
    // the old store is kept, and written to disk.
    let mut hash_list = update("v5_new_version", true);
    hash_list.partial_update = true;

    let mut updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .expect("the update succeeds");

    assert!(updated_store.has_valid_data());
    assert_eq!(b"v5_new_version", updated_store.get_store_state());
    assert_eq!(
        old_data.as_slice(),
        fixture.prefixes_at(&updated_store, 4).as_slice()
    );

    let old_checksum = sha256_of(&old_data);
    assert_eq!(old_checksum, fixture.get_expected_checksum(&updated_store));

    fixture.verify_store_read_back("v5_new_version", &old_data, &old_checksum, true, Some(4));
    fixture.check_apply_update_histograms(
        "Partial",
        V5ApplyUpdateResult::Success,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(0),
        Some(V5StoreWriteResult::WriteSuccess),
        ".V5StoreTest",
    );
    assert!(updated_store.verify_checksum());
}

#[test]
fn apply_update_additions_duplicate_failure() {
    let fixture = V5StoreTest::new();
    // One item: 10.
    write_old_store(&fixture, &serialize_prefixes(&[10]));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    // An addition of 10, which the store already has.
    let mut hash_list = update("v5_new_version", true);
    hash_list.compressed_additions = Some(additions_with_first_value(10, 0));

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Partial",
        V5ApplyUpdateResult::AdditionsHasExistingPrefixFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(1),
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_removals_index_too_large_failure() {
    let fixture = V5StoreTest::new();
    // One item: 10.
    write_old_store(&fixture, &serialize_prefixes(&[10]));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    // A removal of index 1, which is out of bounds for one item.
    let mut hash_list = update("v5_new_version", true);
    hash_list.compressed_removals = Some(RiceDeltaEncoded32Bit {
        first_value: 1,
        rice_parameter: 3,
        entries_count: 0,
        ..Default::default()
    });

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Partial",
        V5ApplyUpdateResult::RemovalsIndexTooLargeFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(1),
        Some(0),
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_removals_index_too_large_failure_empty_store() {
    let fixture = V5StoreTest::new();
    // A versioned store with no hash prefixes.
    let list_details = ListDetails {
        version: Some(b"v5_old_version".to_vec()),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    // A removal of index 0, which is out of bounds for an empty store, and an
    // addition of 10.
    let mut hash_list = update("v5_new_version", true);
    hash_list.sha256_checksum = b"dummy_checksum_32_bytes_long____".to_vec();
    hash_list.compressed_removals = Some(RiceDeltaEncoded32Bit {
        first_value: 0,
        rice_parameter: 3,
        entries_count: 0,
        ..Default::default()
    });
    hash_list.compressed_additions = Some(additions_with_first_value(10, 0));

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Partial",
        V5ApplyUpdateResult::RemovalsIndexTooLargeFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(1),
        Some(1),
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_checksum_mismatch_failure() {
    let fixture = V5StoreTest::new();
    let old_data = serialize_prefixes(&[10]);
    write_old_store(&fixture, &old_data);

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    // An addition of 20, with a checksum that does not match.
    let mut hash_list = update("v5_new_version", true);
    hash_list.compressed_additions = Some(additions_with_first_value(20, 0));
    hash_list.sha256_checksum = vec![b'a'; 32];

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Partial",
        V5ApplyUpdateResult::ChecksumMismatchFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(1),
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_with_additions_and_empty_checksum_failure() {
    let fixture = V5StoreTest::new();
    let old_data = serialize_prefixes(&[10]);
    write_old_store(&fixture, &old_data);

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    // An addition of 20, and no checksum. The old checksum is used, which does
    // not match the new data.
    let mut hash_list = update("v5_new_version", true);
    hash_list.compressed_additions = Some(additions_with_first_value(20, 0));

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    fixture.check_apply_update_histograms(
        "Partial",
        V5ApplyUpdateResult::ChecksumMismatchFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(1),
        None,
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_full_update_empties_store() {
    let fixture = V5StoreTest::new();
    // Two items: 10 and 20.
    write_old_store(&fixture, &serialize_prefixes(&[10, 20]));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    // A full update with no additions or removals clears the store. Its
    // checksum is the checksum of the empty store.
    let mut hash_list = update("v5_new_version", false);
    hash_list.sha256_checksum = sha256_of(&[]);

    let mut updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .expect("the update succeeds");
    assert!(updated_store.has_valid_data());
    assert_eq!(b"v5_new_version", updated_store.get_store_state());

    // The store reads back empty.
    let mut read_store = fixture.store(4, true, false);
    read_store.initialize();
    assert!(read_store.has_valid_data());
    assert_eq!(b"v5_new_version", read_store.get_store_state());
    assert!(fixture.hash_prefix_list(&read_store).view().is_empty());

    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::Success,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(0),
        Some(V5StoreWriteResult::WriteSuccess),
        ".V5StoreTest",
    );
}

#[test]
fn apply_update_with_additions_and_removals() {
    let fixture = V5StoreTest::new();
    fixture.run_apply_update_with_removals_test(true);
}

#[test]
fn apply_update_with_only_removals() {
    let fixture = V5StoreTest::new();
    fixture.run_apply_update_with_removals_test(false);
}
