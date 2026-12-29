// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    CompressionType, RiceDeltaEncoding, ThreatEntrySet,
};

/// A rice-encoded addition, with the given compression type.
fn addition_with_compression(compression_type: CompressionType) -> ThreatEntrySet {
    ThreatEntrySet {
        compression_type: Some(compression_type),
        raw_hashes: None,
        raw_indices: None,
        rice_hashes: None,
        rice_indices: None,
        unknown_fields: Vec::new(),
    }
}

/// A `RiceDeltaEncoding` with the given values.
fn rice_encoding(
    first_value: Option<i64>,
    num_entries: Option<i32>,
    rice_parameter: Option<i32>,
    encoded_data: Option<&[u8]>,
) -> RiceDeltaEncoding {
    RiceDeltaEncoding {
        first_value,
        rice_parameter,
        num_entries,
        encoded_data: encoded_data.map(<[u8]>::to_vec),
        unknown_fields: Vec::new(),
    }
}

#[test]
fn test_additions_with_rice_encoding_fails_with_invalid_input() {
    let fixture = V4StoreTest::new();
    let mut addition = addition_with_compression(CompressionType::RICE);
    addition.rice_hashes = Some(rice_encoding(None, Some(-1), None, None));
    let mut additions_map = BTreeMap::new();
    let store = fixture.store(4, true, false);
    assert_eq!(
        ApplyUpdateResult::RiceDecodingFailure,
        store.update_hash_prefix_map_from_additions("V4Metric", &[addition], &mut additions_map)
    );
}

#[test]
fn test_additions_with_rice_encoding_fails_with_invalid_compression_type() {
    let fixture = V4StoreTest::new();
    let addition = addition_with_compression(CompressionType::COMPRESSION_TYPE_UNSPECIFIED);
    let mut additions_map = BTreeMap::new();
    let store = fixture.store(4, true, false);
    assert_eq!(
        ApplyUpdateResult::UnexpectedCompressionTypeAdditionsFailure,
        store.update_hash_prefix_map_from_additions("V4Metric", &[addition], &mut additions_map)
    );
}

#[test]
fn test_additions_with_rice_encoding_succeeds() {
    let fixture = V4StoreTest::new();
    let mut addition = addition_with_compression(CompressionType::RICE);
    addition.rice_hashes = Some(rice_encoding(
        Some(5),
        Some(3),
        Some(28),
        // The following value is hand-crafted by getting inspiration from:
        // https://goto.google.com/testlargenumbersriceencoded
        // The value listed at that place fails the "integer overflow" check so I
        // modified it until the decoder parsed it successfully.
        Some(b"\xbf\xa8\x3f\xfb\x0f\x0f\x5e\x27\xe6\xc3\x1d\xc6\x38"),
    ));
    let mut additions_map = BTreeMap::new();
    let store = fixture.store(4, true, false);
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.update_hash_prefix_map_from_additions("V4Metric", &[addition], &mut additions_map)
    );
    assert_eq!(1, additions_map.len());
    assert_eq!(
        b"\x05\x00\x00\x00\x0CL\x93\xADV\x7F\xF6o\xCEo1\x81".as_slice(),
        additions_map[&4]
    );
}

#[test]
fn test_removals_with_rice_encoding_succeeds() {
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
    // Never actually read from disk.
    assert!(!store.has_valid_data());
    store.write_to_disk_file_format(&mut V4StoreFileFormat::default());
    // At this point, the store map looks like this:
    // 4: 1111abcdefgh
    // 5: 22222bcdef
    // sorted: 1111, 22222, abcd, bcdef, efgh
    // We'll now try to delete hashes at indexes 0, 3 and 4 in the sorted list.
    let mut removal = addition_with_compression(CompressionType::RICE);
    removal.rice_indices = Some(rice_encoding(Some(0), Some(2), Some(2), Some(b"\x16")));
    let lur = ListUpdateResponse {
        response_type: Some(ResponseType::PARTIAL_UPDATE),
        removals: vec![removal],
        ..ListUpdateResponse::default()
    };
    fixture.apply_update_and_wait(&mut store, lur);
    assert!(path_exists(&fixture.store_path));

    // ApplyUpdate was successful, so we have valid data.
    let mut updated = fixture.updated_store.borrow_mut();
    let updated = updated.as_mut().expect("the update gives a store");
    assert!(updated.has_valid_data());
    // `UpdatedStoreReady(expect_store=true)` checks the map that is left: the
    // prefixes "22222" (size 5) and "abcd" (size 4). The map is read through
    // `SbStore::get_matching_hash_prefix`, so the removed prefixes "1111",
    // "bcdef" and "efgh" must not match.
    let store: &mut dyn SbStore = &mut **updated;
    assert_eq!(b"22222".to_vec(), matching_prefix(store, b"22222"));
    assert_eq!(b"abcd".to_vec(), matching_prefix(store, b"abcd"));
    assert!(matching_prefix(store, b"1111").is_empty());
    assert!(matching_prefix(store, b"bcdef").is_empty());
    assert!(matching_prefix(store, b"efgh").is_empty());
}

/// The prefix of `store` that matches `prefix`, for a full hash that starts with
/// `prefix` and is padded with zeros to 32 bytes.
fn matching_prefix(store: &mut dyn SbStore, prefix: &[u8]) -> HashPrefixStr {
    let mut full_hash = prefix.to_vec();
    full_hash.resize(32, b'0');
    store.get_matching_hash_prefix(&full_hash)
}
