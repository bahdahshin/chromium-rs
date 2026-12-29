// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

use chromium_base::strings::base64_decode;

/// A V4 store file with a hash file of 5 bytes, named `foo`, and the given
/// full-update response with the given checksum.
fn file_format_with_checksum(expected_checksum: Vec<u8>) -> V4StoreFileFormat {
    let list_update_response = ListUpdateResponse {
        new_client_state: Some(b"test_client_state".to_vec()),
        platform_type: Some(PlatformType::LINUX_PLATFORM),
        response_type: Some(ResponseType::FULL_UPDATE),
        checksum: Some(Checksum {
            sha256: Some(expected_checksum),
            unknown_fields: Vec::new(),
        }),
        ..ListUpdateResponse::default()
    };
    V4StoreFileFormat {
        magic_number: Some(0x600D71FE),
        version_number: Some(9),
        list_update_response: Some(list_update_response),
        hash_files: vec![hash_file(5, "foo", 5)],
        unknown_fields: Vec::new(),
    }
}

#[test]
fn test_merge_updates_fails_checksum() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    add_hashes(&mut prefix_map_old, 4, b"2222");

    let mut store = fixture.store(4, true, false);
    let empty = BTreeMap::new();
    // This is not the SHA-256 of "2222", so the checksum does not match.
    assert_eq!(
        ApplyUpdateResult::ChecksumMismatchFailure,
        store.merge_update(&view_of(&prefix_map_old), &view_of(&empty), None, b"aawc")
    );
}

#[test]
fn test_checksum_error_on_startup() {
    let fixture = V4StoreTest::new();
    // The SHA-256 of "abcde".
    let expected_checksum = base64_decode("NrvlDtloQdEEQ7y2cNZVTwo0t2G+Z+ycSorSwMRMpCw=")
        .expect("the checksum is valid base64");
    // First the case of checksum not matching after reading from disk.
    {
        // "abcdf" does not match the expected checksum.
        fs::write(fixture.v4_path("foo"), b"abcdf").expect("the hash file can be written");
        fixture.write_v4_file(&file_format_with_checksum(expected_checksum.clone()));
        let mut store = fixture.store(4, true, false);
        assert!(store.expected_checksum.is_empty());
        assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
        assert!(!store.expected_checksum.is_empty());
        assert_eq!(b"test_client_state", store.state());
        assert_eq!(85, store.base.file_size);
        assert!(!store.verify_checksum());
    }
    // Now the case of checksum matching after reading from disk.
    {
        // "abcde" does match the expected checksum.
        fs::write(fixture.v4_path("foo"), b"abcde").expect("the hash file can be written");
        fixture.write_v4_file(&file_format_with_checksum(expected_checksum.clone()));
        let mut store = fixture.store(4, true, false);
        assert!(store.expected_checksum.is_empty());
        assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
        assert!(!store.expected_checksum.is_empty());
        assert_eq!(b"test_client_state", store.state());
        assert_eq!(85, store.base.file_size);
        assert!(store.verify_checksum());
    }
}

#[test]
fn verify_checksum_mmap_file() {
    let fixture = V4StoreTest::new();
    let expected_checksum = base64_decode("NrvlDtloQdEEQ7y2cNZVTwo0t2G+Z+ycSorSwMRMpCw=")
        .expect("the checksum is valid base64");
    fs::write(fixture.v4_path("foo"), b"abcde").expect("the hash file can be written");
    fixture.write_v4_file(&file_format_with_checksum(expected_checksum));

    let mut store = fixture.store(4, true, false);
    assert!(store.expected_checksum.is_empty());
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
    assert!(!store.expected_checksum.is_empty());
    assert_eq!(b"test_client_state", store.state());
    assert_eq!(85, store.base.file_size);
    assert!(store.verify_checksum());
    assert_eq!(b"abcde".as_slice(), store.hash_prefix_map.view()[&5]);
}

#[test]
fn failed_mmap_on_read() {
    let fixture = V4StoreTest::new();
    // The hash file is missing, so the map cannot be read.
    let file_format = V4StoreFileFormat {
        magic_number: Some(0x600D71FE),
        version_number: Some(9),
        list_update_response: Some(ListUpdateResponse {
            new_client_state: Some(b"test_client_state".to_vec()),
            platform_type: Some(PlatformType::LINUX_PLATFORM),
            response_type: Some(ResponseType::FULL_UPDATE),
            ..ListUpdateResponse::default()
        }),
        hash_files: vec![HashFile {
            prefix_size: Some(5),
            extension: Some("foo".to_owned()),
            file_size: None,
            unknown_fields: Vec::new(),
        }],
        unknown_fields: Vec::new(),
    };
    fixture.write_v4_file(&file_format);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::HashPrefixMapGenerationFailure,
        store.read_from_disk()
    );
}
