// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

use std::collections::BTreeSet;

use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    CompressionType, RawHashes, ThreatEntrySet,
};
use components_safe_browsing_s6::hash_prefix_container::get_path as get_hash_file_path;
use components_safe_browsing_s6::sb_store::cleanup_extra_files;

#[test]
fn write_to_disk_fails() {
    let fixture = V4StoreTest::new();
    // Pass the directory name as file name so that when the code tries to rename
    // the temp store file to the store path it fails.
    assert_eq!(
        StoreWriteResult::UnableToRenameFailure,
        fixture
            .store_at(fixture.dir())
            .write_to_disk_checksum(Checksum::default())
    );

    // Give a location that isn't writable, even for the tmp file.
    let non_writable_dir = fixture.dir().join("nonexistent_dir").join("some.store");
    assert_eq!(
        StoreWriteResult::UnexpectedBytesWrittenFailure,
        fixture
            .store_at(&non_writable_dir)
            .write_to_disk_checksum(Checksum::default())
    );
}

#[test]
fn full_update_fails_checksum_synchronously() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    assert!(!path_exists(&fixture.store_path));
    // Never actually read from disk.
    assert!(!store.has_valid_data());

    // Now create a response with invalid checksum.
    let lur = ListUpdateResponse {
        response_type: Some(ResponseType::FULL_UPDATE),
        checksum: Some(Checksum {
            sha256: Some(vec![0; SHA256_SIZE]),
            unknown_fields: Vec::new(),
        }),
        ..ListUpdateResponse::default()
    };
    fixture.apply_update_and_wait(&mut store, lur);

    // The update should fail synchronously and not create a store file.
    // Ensure that the file is still not created.
    assert!(!path_exists(&fixture.store_path));
    assert_eq!(1, *fixture.updated_store_ready_count.borrow());
    assert!(fixture.updated_store.borrow().is_none());
    assert_eq!(
        Some(ApplyUpdateResult::ChecksumMismatchFailure),
        store.last_apply_update_result
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4ProcessUpdate.UpdateType",
        ApplyUpdateType::Full as i64,
    );
}

#[test]
fn apply_update_fails_with_invalid_response_type() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    assert!(!path_exists(&fixture.store_path));
    // Never actually read from disk.
    assert!(!store.has_valid_data());

    // Now create a response with an invalid response type.
    let lur = ListUpdateResponse {
        response_type: Some(ResponseType::RESPONSE_TYPE_UNSPECIFIED),
        ..ListUpdateResponse::default()
    };
    fixture.apply_update_and_wait(&mut store, lur);

    // The update should fail synchronously and not create a store file.
    // Ensure that the file is still not created.
    assert!(!path_exists(&fixture.store_path));
    assert_eq!(1, *fixture.updated_store_ready_count.borrow());
    assert!(fixture.updated_store.borrow().is_none());
    assert_eq!(
        Some(ApplyUpdateResult::UnexpectedResponseTypeFailure),
        store.last_apply_update_result
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4ProcessUpdate.UpdateType",
        ApplyUpdateType::Invalid as i64,
    );
}

#[test]
fn apply_update_removals_fails_with_invalid_compression_type() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    assert!(!path_exists(&fixture.store_path));
    // Never actually read from disk.
    assert!(!store.has_valid_data());

    // Now create a response with an invalid removals compression type.
    let removal = ThreatEntrySet {
        compression_type: Some(CompressionType::COMPRESSION_TYPE_UNSPECIFIED),
        raw_hashes: None,
        raw_indices: None,
        rice_hashes: None,
        rice_indices: None,
        unknown_fields: Vec::new(),
    };
    let lur = ListUpdateResponse {
        response_type: Some(ResponseType::PARTIAL_UPDATE),
        removals: vec![removal],
        ..ListUpdateResponse::default()
    };
    fixture.apply_update_and_wait(&mut store, lur);

    // The update should fail synchronously and not create a store file.
    // Ensure that the file is still not created.
    assert!(!path_exists(&fixture.store_path));
    assert_eq!(1, *fixture.updated_store_ready_count.borrow());
    assert!(fixture.updated_store.borrow().is_none());
    assert_eq!(
        Some(ApplyUpdateResult::UnexpectedCompressionTypeRemovalsFailure),
        store.last_apply_update_result
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4ProcessUpdate.UpdateType",
        ApplyUpdateType::Partial as i64,
    );
}

/// `GetLastModifiedTime`: the modification time of the file.
fn last_modified_time(path: &Path) -> std::time::SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .expect("the file has a modification time")
}

#[test]
fn migrate_to_mmap() {
    let fixture = V4StoreTest::new();
    let full_hash: &[u8] = b"abcdefghijklmnopqrstu";
    let hash: &[u8] = b"abcde";
    let mut write_store = fixture.store(4, true, false);
    write_store.set_state(b"test_client_state");
    write_store.hash_prefix_map.append(5, hash);
    assert_eq!(
        StoreWriteResult::WriteSuccess,
        write_store.write_to_disk_checksum(Checksum::default())
    );

    // Make sure an in-memory store can read correctly.
    let mut in_memory_store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::ReadSuccess,
        in_memory_store.read_from_disk()
    );
    assert_eq!(b"test_client_state", in_memory_store.state());
    assert_eq!(hash, in_memory_store.hash_prefix_map.view()[&5]);
    assert_eq!(
        hash.to_vec(),
        in_memory_store.get_matching_hash_prefix(full_hash)
    );

    // Migrate to a mmap store.
    let mut mmap_store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, mmap_store.read_from_disk());
    assert_eq!(b"test_client_state", mmap_store.state());
    assert_eq!(hash, mmap_store.hash_prefix_map.view()[&5]);
    assert_eq!(
        hash.to_vec(),
        mmap_store.get_matching_hash_prefix(full_hash)
    );

    let proto_contents = fs::read(&fixture.store_path).expect("the store file can be read");
    let file_format = V4StoreFileFormat::decode(&proto_contents).expect("the store file parses");
    assert_eq!(1, file_format.hash_files.len());
    let contents = fs::read(get_hash_file_path(
        &fixture.store_path,
        file_format.hash_files[0].extension(),
    ))
    .expect("the hash file can be read");
    assert_eq!(hash, contents.as_slice());
    assert_eq!(
        (proto_contents.len() + hash.len()) as i64,
        mmap_store.file_size()
    );

    // Reading again should not migrate.
    let last_modified = last_modified_time(&fixture.store_path);
    let mut mmap_store2 = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, mmap_store2.read_from_disk());
    assert_eq!(last_modified, last_modified_time(&fixture.store_path));
    assert_eq!(
        hash.to_vec(),
        mmap_store2.get_matching_hash_prefix(full_hash)
    );
}

#[test]
fn clean_up_old_files() {
    let fixture = V4StoreTest::new();
    let old_hashes_path = get_hash_file_path(&fixture.store_path, "foo");
    fs::write(&old_hashes_path, b"abcde").expect("the old hash file can be written");
    let other_path = fixture.dir().join("SomePath");
    fs::write(&other_path, b"stuff").expect("the other file can be written");

    let store = fixture.store(4, true, false);
    let mut store = store;
    assert_eq!(
        StoreWriteResult::WriteSuccess,
        store.write_to_disk_checksum(Checksum::default())
    );

    // Before cleanup, the old hashes file exists.
    assert!(path_exists(&old_hashes_path));
    let paths_in_use: BTreeSet<PathBuf> = store.get_paths_in_use().into_iter().collect();
    cleanup_extra_files(&fixture.store_path, &paths_in_use);
    assert!(!path_exists(&old_hashes_path));
    assert!(path_exists(&other_path));
}

#[test]
fn file_size_includes_hash_files() {
    let fixture = V4StoreTest::new();
    let mut write_store = fixture.store(4, true, false);
    write_store.hash_prefix_map.append(4, b"abcd");
    assert_eq!(
        StoreWriteResult::WriteSuccess,
        write_store.write_to_disk_checksum(Checksum::default())
    );
    let original_file_size = write_store.file_size();
    write_store.hash_prefix_map.clear_and_wait_for_testing();
    write_store.reset();
    write_store.hash_prefix_map.append(4, b"abcd");
    write_store.hash_prefix_map.append(4, b"efgh");
    assert_eq!(
        StoreWriteResult::WriteSuccess,
        write_store.write_to_disk_checksum(Checksum::default())
    );
    assert_eq!(write_store.file_size(), original_file_size + 4);

    let mut read_store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, read_store.read_from_disk());
    assert_eq!(read_store.file_size(), original_file_size + 4);
}

#[test]
fn merge_updates_with_hash_prefix_map() {
    let fixture = V4StoreTest::new();
    let mut prefix_map_old = BTreeMap::new();
    prefix_map_old.insert(4, b"abcdefgh".to_vec());
    prefix_map_old.insert(5, b"54321abcde".to_vec());
    let mut prefix_map_additions = BTreeMap::new();
    prefix_map_additions.insert(4, b"----1111bbbb".to_vec());
    prefix_map_additions.insert(5, b"22222bcdef".to_vec());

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
    assert_eq!(
        StoreWriteResult::WriteSuccess,
        store.write_to_disk_checksum(Checksum::default())
    );
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        store.hash_prefix_map.is_valid()
    );
    let prefix_map = store.hash_prefix_map.view();
    assert_eq!(2, prefix_map.len());
    assert_eq!(b"----1111abcdbbbbefgh".as_slice(), prefix_map[&4]);
    assert_eq!(b"2222254321abcdebcdef".as_slice(), prefix_map[&5]);

    let proto_contents = fs::read(&fixture.store_path).expect("the store file can be read");
    let file_format = V4StoreFileFormat::decode(&proto_contents).expect("the store file parses");
    assert_eq!(2, file_format.hash_files.len());
}

#[test]
fn pre_mmap_migration_file_format_fails() {
    let fixture = V4StoreTest::new();
    let list_update_response = ListUpdateResponse {
        new_client_state: Some(b"test_client_state".to_vec()),
        platform_type: Some(PlatformType::LINUX_PLATFORM),
        response_type: Some(ResponseType::FULL_UPDATE),
        additions: vec![ThreatEntrySet {
            compression_type: Some(CompressionType::RAW),
            raw_hashes: Some(RawHashes {
                prefix_size: Some(5),
                raw_hashes: Some(b"abcde".to_vec()),
                unknown_fields: Vec::new(),
            }),
            raw_indices: None,
            rice_hashes: None,
            rice_indices: None,
            unknown_fields: Vec::new(),
        }],
        ..ListUpdateResponse::default()
    };
    fixture.write_file_format_proto_to_file(0x600D71FE, 9, Some(&list_update_response));

    let mut read_store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::PreMmapMigrationFileFormatFailure,
        read_store.read_from_disk()
    );
    assert!(read_store.state().is_empty());
    assert!(read_store.hash_prefix_map.view().is_empty());
}

/// A V5 store file with a hash file of 4 bytes, and the file `foo` with `abcd`.
fn write_v5_store_with_hash_file(fixture: &V4StoreTest) {
    let mut details = list_details("v5_version");
    details.checksum = Some(v5_checksum(b"v5_checksum"));
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcd");
}

#[test]
fn update_category_full_update() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    let _ignored = store.read_from_disk();
    fixture.apply_update_and_verify_category(
        &mut store,
        false,
        SafeBrowsingUpdateCategory::NewDatabaseFullUpdate,
    );
    fixture.apply_update_and_verify_category(
        &mut store,
        false,
        SafeBrowsingUpdateCategory::RegularFullUpdate,
    );
}

#[test]
fn update_category_partial_update() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    let _ignored = store.read_from_disk();
    fixture.apply_update_and_verify_category(
        &mut store,
        true,
        SafeBrowsingUpdateCategory::NewDatabasePartialUpdate,
    );
    fixture.apply_update_and_verify_category(
        &mut store,
        true,
        SafeBrowsingUpdateCategory::RegularPartialUpdate,
    );
}

#[test]
fn update_category_post_migration_full_update() {
    let fixture = V4StoreTest::new();
    write_v5_store_with_hash_file(&fixture);

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
    assert_eq!(b"v5_version", store.state());
    fixture.apply_update_and_verify_category(
        &mut store,
        false,
        SafeBrowsingUpdateCategory::PostMigrationFullUpdate,
    );
}

#[test]
fn update_category_post_migration_partial_update() {
    let fixture = V4StoreTest::new();
    write_v5_store_with_hash_file(&fixture);

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
    fixture.apply_update_and_verify_category(
        &mut store,
        true,
        SafeBrowsingUpdateCategory::PostMigrationPartialUpdate,
    );
}

#[test]
fn get_paths_in_use() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    // Before hash prefix map is loaded, GetPathsInUse() returns just the store
    // path.
    assert_eq!(vec![fixture.store_path.clone()], store.get_paths_in_use());

    // Write a valid store format proto with hash files.
    let file_format = V4StoreFileFormat {
        magic_number: Some(0x600D71FE),
        version_number: Some(9),
        list_update_response: Some(full_update_response()),
        hash_files: vec![hash_file(4, "foo", 4), hash_file(2, "bar", 2)],
        unknown_fields: Vec::new(),
    };
    fs::write(get_hash_file_path(&fixture.store_path, "foo"), b"abcd")
        .expect("the hash file can be written");
    fs::write(get_hash_file_path(&fixture.store_path, "bar"), b"ab")
        .expect("the hash file can be written");
    fixture.write_v4_file(&file_format);

    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
    let expected: BTreeSet<PathBuf> = [
        fixture.store_path.clone(),
        get_hash_file_path(&fixture.store_path, "foo"),
        get_hash_file_path(&fixture.store_path, "bar"),
    ]
    .into_iter()
    .collect();
    let actual: BTreeSet<PathBuf> = store.get_paths_in_use().into_iter().collect();
    assert_eq!(expected, actual);
}
