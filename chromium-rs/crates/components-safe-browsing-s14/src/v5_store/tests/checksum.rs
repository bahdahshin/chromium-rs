// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `VerifyChecksum`, and of the store info that reports it.

use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo as StoreInfo;

use super::*;

/// A store file with the hash file `foo` of `data`, and the checksum
/// `checksum`, if it is given.
fn write_store_with_hash_file(fixture: &V5StoreTest, data: &[u8], checksum: Option<Vec<u8>>) {
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        hash_file: Some(V5HashFile {
            extension: Some("foo".to_owned()),
            file_size: Some(4),
            ..Default::default()
        }),
        checksum: checksum.map(|sha256| Checksum {
            sha256: Some(sha256),
            ..Default::default()
        }),
        ..Default::default()
    };
    let file_format = V5StoreFileFormat {
        magic_number: Some(MAGIC),
        file_version: Some(10),
        list_details: Some(list_details),
        ..Default::default()
    };
    write_file(&fixture.store_path, file_format.encode());
    write_file(&with_extension(&fixture.store_path, "foo"), data);
}

#[test]
fn test_verify_checksum_invalid_empty_checksum() {
    let fixture = V5StoreTest::new();
    write_store_with_hash_file(&fixture, b"abcd", None);

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());
    assert!(fixture.get_expected_checksum(&store).is_empty());

    // Fails, because there is data but no checksum.
    assert!(!store.verify_checksum());
    fixture.expect_checksum_histograms(V5ApplyUpdateResult::ChecksumMismatchFailure);
}

#[test]
fn test_verify_checksum_invalid_empty_store_and_checksum() {
    let fixture = V5StoreTest::new();
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());
    assert!(fixture.get_expected_checksum(&store).is_empty());
    assert!(fixture.hash_prefix_list(&store).view().is_empty());

    // Fails, because there is no checksum.
    assert!(!store.verify_checksum());
    fixture.expect_checksum_histograms(V5ApplyUpdateResult::ChecksumMismatchFailure);
}

#[test]
fn test_verify_checksum_valid() {
    let fixture = V5StoreTest::new();
    let checksum = sha256_of(b"abcd");
    write_store_with_hash_file(&fixture, b"abcd", Some(checksum.clone()));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());
    assert_eq!(checksum, fixture.get_expected_checksum(&store));

    assert!(store.verify_checksum());
    assert_eq!(checksum, fixture.get_expected_checksum(&store));
    fixture.expect_checksum_histograms(V5ApplyUpdateResult::Success);
}

#[test]
fn test_verify_checksum_invalid() {
    let fixture = V5StoreTest::new();
    let wrong_checksum = vec![b'x'; 32];
    write_store_with_hash_file(&fixture, b"abcd", Some(wrong_checksum.clone()));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());
    assert_eq!(wrong_checksum, fixture.get_expected_checksum(&store));

    assert!(!store.verify_checksum());
    assert_eq!(wrong_checksum, fixture.get_expected_checksum(&store));
    fixture.expect_checksum_histograms(V5ApplyUpdateResult::ChecksumMismatchFailure);

    let mut store_info = StoreInfo::default();
    SbStore::collect_store_info(&store, &mut store_info);
    assert_eq!(
        Some("kChecksumMismatchFailure"),
        store_info.v5_update_status.as_deref()
    );
}

#[test]
fn test_verify_checksum_empty_store() {
    let fixture = V5StoreTest::new();
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        checksum: Some(Checksum {
            sha256: Some(vec![b'x'; 32]),
            ..Default::default()
        }),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());
    assert_eq!(vec![b'x'; 32], fixture.get_expected_checksum(&store));
    assert!(fixture.hash_prefix_list(&store).view().is_empty());

    assert!(!store.verify_checksum());
    fixture.expect_checksum_histograms(V5ApplyUpdateResult::ChecksumMismatchFailure);
}

#[test]
fn test_verify_checksum_skipped_on_read_failure() {
    let fixture = V5StoreTest::new();
    // Write a corrupted file, with an invalid magic number.
    fixture.write_file_format_proto_to_file(111, 0, None);

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(!store.has_valid_data());

    // `verify_checksum` returns true, and records nothing itself.
    assert!(store.verify_checksum());
    expect_total_count("SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result", 0);
    expect_total_count(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result.V5StoreTest",
        0,
    );
    expect_total_count("SafeBrowsing.V5ReadFromDisk.VerifyChecksumDuration", 0);
    expect_total_count("SafeBrowsing.SBReadFromDisk.VerifyChecksumDuration", 0);

    // The general read histogram is still recorded.
    expect_unique_sample(
        "SafeBrowsing.V5StoreRead.Result",
        V5StoreReadResult::UnexpectedMagicNumberFailure as i64,
    );
}
