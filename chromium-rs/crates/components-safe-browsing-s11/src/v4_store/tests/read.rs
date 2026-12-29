// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

#[test]
fn test_read_from_empty_file() {
    let fixture = V4StoreTest::new();
    fs::write(&fixture.store_path, b"").expect("the test file can be written");

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::FileEmptyFailure, store.read_from_disk());
    assert!(!store.has_valid_data());
}

#[test]
fn test_read_from_absent_file() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::FileUnreadableFailure,
        store.read_from_disk()
    );
}

#[test]
fn test_read_from_invalid_contents_file() {
    let fixture = V4StoreTest::new();
    fs::write(&fixture.store_path, b"Chromium").expect("the test file can be written");

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ProtoParsingFailure, store.read_from_disk());
}

#[test]
fn test_read_from_file_with_unknown_proto() {
    let fixture = V4StoreTest::new();
    // Even though a completely different proto is written to the file, the
    // proto parsing does not fail. This shows the importance of a magic number.
    let checksum = Checksum {
        sha256: Some(b"checksum".to_vec()),
        unknown_fields: Vec::new(),
    };
    fs::write(&fixture.store_path, checksum.encode()).expect("the test file can be written");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::UnexpectedMagicNumberFailure,
        store.read_from_disk()
    );
}

#[test]
fn test_read_from_unexpected_magic_file() {
    let fixture = V4StoreTest::new();
    fixture.write_file_format_proto_to_file(111, 0, None);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::UnexpectedMagicNumberFailure,
        store.read_from_disk()
    );
}

#[test]
fn test_read_from_low_version_file() {
    let fixture = V4StoreTest::new();
    fixture.write_file_format_proto_to_file(0x600D71FE, 2, None);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::FileVersionIncompatibleFailure,
        store.read_from_disk()
    );
}

#[test]
fn test_read_from_no_hash_prefix_info_file() {
    let fixture = V4StoreTest::new();
    fixture.write_file_format_proto_to_file(0x600D71FE, 9, None);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::HashPrefixInfoMissingFailure,
        store.read_from_disk()
    );
}

#[test]
fn test_read_from_no_hash_prefixes_file() {
    let fixture = V4StoreTest::new();
    let list_update_response = full_update_response();
    fixture.write_file_format_proto_to_file(0x600D71FE, 9, Some(&list_update_response));

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
    assert!(store.hash_prefix_map.view().is_empty());
    assert_eq!(14, store.base.file_size);
    assert!(!store.has_valid_data());
}

#[test]
fn test_read_full_response_with_valid_hash_prefix_map() {
    let fixture = V4StoreTest::new();
    let mut write_store = fixture.store(4, true, false);
    write_store.hash_prefix_map.append(4, b"00000abc");
    write_store.hash_prefix_map.append(5, b"00000abcde");
    write_store.set_state(b"test_client_state");
    assert!(!path_exists(&fixture.store_path));
    assert_eq!(
        StoreWriteResult::WriteSuccess,
        write_store.write_to_disk_checksum(Checksum::default())
    );
    assert!(path_exists(&fixture.store_path));

    let mut read_store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, read_store.read_from_disk());
    assert_eq!(b"test_client_state".as_slice(), read_store.state);
    assert_eq!(2, read_store.hash_prefix_map.view().len());
    assert_eq!(
        b"00000abc".as_slice(),
        read_store.hash_prefix_map.view()[&4]
    );
    assert_eq!(
        b"00000abcde".as_slice(),
        read_store.hash_prefix_map.view()[&5]
    );
    assert_eq!(write_store.base.file_size, read_store.base.file_size);
}

// This tests fails to read the prefix map from the disk because the file on
// disk is invalid. The hash prefixes string is 6 bytes long, but the prefix
// size is 5 so the parser isn't able to split the hash prefixes list
// completely.
#[test]
fn test_read_full_response_with_invalid_hash_prefix_map() {
    let fixture = V4StoreTest::new();
    // Manually create an invalid store on disk.
    let list_update_response = ListUpdateResponse {
        new_client_state: Some(b"test_client_state".to_vec()),
        platform_type: Some(PlatformType::LINUX_PLATFORM),
        response_type: Some(ResponseType::FULL_UPDATE),
        ..ListUpdateResponse::default()
    };
    let file_format = V4StoreFileFormat {
        magic_number: Some(0x600D71FE),
        version_number: Some(9),
        list_update_response: Some(list_update_response),
        hash_files: vec![hash_file(5, "foo", 6)],
        unknown_fields: Vec::new(),
    };
    fs::write(&fixture.store_path, file_format.encode()).expect("the test file can be written");
    fs::write(fixture.v4_path("foo"), b"abcdef").expect("the hash file can be written");

    let mut read_store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::HashPrefixMapGenerationFailure,
        read_store.read_from_disk()
    );
    assert!(read_store.state.is_empty());
    assert!(read_store.hash_prefix_map.view().is_empty());
    assert_eq!(0, read_store.base.file_size);
}

#[test]
fn test_write_full_response_with_invalid_hash_prefix_map() {
    let fixture = V4StoreTest::new();
    let mut write_store = fixture.store(4, true, false);
    write_store.hash_prefix_map.append(5, b"abcdef");
    write_store.set_state(b"test_client_state");
    assert!(!path_exists(&fixture.store_path));
    assert_eq!(
        StoreWriteResult::UnexpectedWriteFailure,
        write_store.write_to_disk_checksum(Checksum::default())
    );
    assert!(!path_exists(&fixture.store_path));
}
