// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

#[test]
fn test_migration_already_v4() {
    let fixture = V4StoreTest::new();
    let list_update_response = full_update_response();
    fixture.write_file_format_proto_to_file(0x600D71FE, 9, Some(&list_update_response));

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::DiskAlreadyV4 as i64,
    );
}

#[test]
fn test_migration_not_eligible_wipe_succeeds() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcd");

    let mut store = fixture.store(4, false, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationWipedSuccessfully,
        store.read_from_disk()
    );

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::StoreIneligibleWipeSucceeded as i64,
    );
    assert_eq!(
        1,
        histograms().total("SafeBrowsing.V4Store.V5ToV4Migration.TimeTaken.V4StoreTest")
    );
}

#[test]
fn test_migration_not_eligible_wipe_fails() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcd");

    // Force wipe to fail by making the V5 store path a non-empty directory.
    fs::remove_file(&fixture.v5_store_path).expect("the V5 store file can be removed");
    fs::create_dir(&fixture.v5_store_path).expect("the V5 store directory can be created");
    fs::write(fixture.v5_store_path.join("dummy"), b"dummy")
        .expect("the dummy file can be written");

    let mut store = fixture.store(4, false, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::StoreIneligibleWipeFailed as i64,
    );

    // Cleanup dummy directory.
    let _ignored = fs::remove_dir_all(&fixture.v5_store_path);
}

#[test]
fn test_migration_not_eligible_wipe_hash_file_fails_wipe_store_file_succeeds() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));

    // Force hash file wipe to fail by making it a non-empty directory.
    let hash_file_path = fixture.v5_path("foo");
    fs::create_dir(&hash_file_path).expect("the hash file directory can be created");
    fs::write(hash_file_path.join("dummy"), b"dummy").expect("the dummy file can be written");

    let mut store = fixture.store(4, false, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );

    // The V5 hash file still exists because the wipe failed to delete it.
    assert!(path_exists(&hash_file_path));
    // But in spite of that, the V5 store file was still able to be deleted.
    assert!(!path_exists(&fixture.v5_store_path));

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::StoreIneligibleWipeFailed as i64,
    );

    // Cleanup dummy directory.
    let _ignored = fs::remove_dir_all(&hash_file_path);
}

#[test]
fn test_migration_v5_not_found() {
    let fixture = V4StoreTest::new();
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::FileUnreadableFailure,
        store.read_from_disk()
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::V5StoreNotFound as i64,
    );
}

#[test]
fn test_migration_success() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.checksum = Some(v5_checksum(b"v5_checksum"));
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcd");

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());

    // Verify V4 files created.
    assert!(path_exists(&fixture.store_path));
    assert!(path_exists(&fixture.v4_path("4_foo")));

    // Verify V5 files deleted.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));

    // Verify state.
    assert_eq!(b"v5_version", store.state());
    assert_eq!(b"abcd".as_slice(), store.hash_prefix_map.view()[&4]);

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::V5ToV4MigrationSucceeded as i64,
    );
    assert_eq!(
        1,
        histograms().total("SafeBrowsing.V4Store.V5ToV4Migration.TimeTaken.V4StoreTest")
    );
}

#[test]
fn test_migration_success_no_hash_file() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.checksum = Some(v5_checksum(b"v5_checksum"));
    // No hash file set.
    fixture.write_v5_file_format_proto_to_file(0x600D71FE, 10, Some(details));

    let mut store = fixture.store(4, true, false);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());

    assert!(path_exists(&fixture.store_path));
    assert!(!path_exists(&fixture.v5_store_path));

    assert_eq!(b"v5_version", store.state());
    assert!(store.hash_prefix_map.view().is_empty());

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::V5ToV4MigrationSucceeded as i64,
    );
}

#[test]
fn test_migration_prefix_size_mismatch() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    // Set file size to 6, which is not a multiple of 4.
    details.hash_file = Some(v5_hash_file("foo", 6));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcdef");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::PrefixSizeMismatchFailure as i64,
    );

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));
    assert!(!path_exists(&fixture.store_path));
}

#[test]
fn test_migration_hash_file_missing() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    // Write only V5 store file. Hash file "foo" is missing.
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::HashFileMissingFailure as i64,
    );

    assert!(!path_exists(&fixture.v5_store_path));
}

#[test]
fn test_migration_failure_rename() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcd");

    // Force base::Move to fail by creating a directory at the destination path.
    let v4_hash_file_path = fixture.v4_path("4_foo");
    fs::create_dir(&v4_hash_file_path).expect("the destination directory can be created");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::RenameHashFileFailure as i64,
    );

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));
    assert!(!path_exists(&v4_hash_file_path));
    assert!(!path_exists(&fixture.store_path));
}

#[test]
fn test_migration_failure_write() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcd");

    // Force base::WriteFile to fail by creating a directory at the temp store
    // path.
    let temp_store_path = fixture.v4_path("tmp");
    fs::create_dir(&temp_store_path).expect("the temp directory can be created");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::WriteV4FileFailure as i64,
    );

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));

    // Cleanup directory.
    let _ignored = fs::remove_dir_all(&temp_store_path);
}

#[test]
fn test_migration_failure_rename_v4_store() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", b"abcd");

    // Force base::Move to fail by creating a directory at the destination path.
    fs::create_dir(&fixture.store_path).expect("the store directory can be created");

    let store = fixture.store(4, true, false);
    // Call MigrateFromV5 directly to bypass PathExists check in
    // AttemptV5ToV4Migration.
    assert_eq!(
        V5ToV4MigrationResult::RenameV4StoreFileFailure,
        store.migrate_from_v5(&fixture.v5_store_path)
    );

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));

    // Cleanup directory.
    let _ignored = fs::remove_dir_all(&fixture.store_path);
}

#[test]
fn test_migration_success_but_read_failure() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    // Write corrupted hash file (only 2 bytes, expected 4).
    fixture.write_v5_hash("foo", b"ab");

    let mut store = fixture.store(4, true, false);

    // Migration itself succeeds (logs kV5ToV4MigrationSucceeded), but reading it
    // fails because the hash file is corrupted.
    assert_eq!(
        StoreReadResult::HashPrefixMapGenerationFailure,
        store.read_from_disk()
    );

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::V5ToV4MigrationSucceeded as i64,
    );
}

#[test]
fn test_migration_failure_invalid_v5() {
    let fixture = V4StoreTest::new();
    // Write V5 file with bad magic.
    fixture.write_v5_file_format_proto_to_file(111, 10, None);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::ReadV5Failed as i64,
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4Migration.V5ReadFailureReason",
        V5StoreReadResult::UnexpectedMagicNumberFailure as i64,
    );

    assert!(!path_exists(&fixture.v5_store_path));
}

#[test]
fn test_migration_interrupted_wipes_everything() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.checksum = Some(v5_checksum(b"v5_checksum"));
    details.hash_file = Some(v5_hash_file("foo", 4));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));

    // Simulate interrupted migration: The hash file was already moved to V4 path,
    // but V5 store file still exists and V4 store file does not.
    let v4_hash_file_path = fixture.v4_path("4_foo");
    fs::write(&v4_hash_file_path, b"abcd").expect("the V4 hash file can be written");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );

    // Verify everything is wiped.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&v4_hash_file_path));
    assert!(!path_exists(&fixture.store_path));
}

/// Runs the migration of a V5 store file that cannot be read, and checks that the
/// migration failed with `expected_reason` as the V5 read failure reason.
fn expect_v5_read_failure(fixture: &V4StoreTest, expected_reason: V5StoreReadResult) {
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );
    // Verify migration result is kReadV5Failed.
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::ReadV5Failed as i64,
    );
    // Verify the V5 read failure reason.
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4Migration.V5ReadFailureReason",
        expected_reason as i64,
    );
}

#[test]
fn test_migration_failure_open_failure_v5() {
    let fixture = V4StoreTest::new();
    // Create a directory at v5_store_path to force read failure.
    fs::create_dir(&fixture.v5_store_path).expect("the V5 store directory can be created");

    expect_v5_read_failure(&fixture, V5StoreReadResult::FileOpenFailure);

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
}

#[test]
fn test_migration_failure_empty_v5() {
    let fixture = V4StoreTest::new();
    // Write empty file.
    fs::write(&fixture.v5_store_path, b"").expect("the empty V5 store file can be written");

    expect_v5_read_failure(&fixture, V5StoreReadResult::FileEmptyFailure);

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
}

#[test]
fn test_migration_failure_corrupted_v5() {
    let fixture = V4StoreTest::new();
    // Write invalid proto contents.
    fs::write(&fixture.v5_store_path, b"Chromium").expect("the V5 store file can be written");

    expect_v5_read_failure(&fixture, V5StoreReadResult::ProtoParsingFailure);

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
}

#[test]
fn test_migration_failure_incompatible_version_v5() {
    let fixture = V4StoreTest::new();
    // Write V5 file with version 2 (incompatible).
    fixture.write_v5_file_format_proto_to_file(0x600D71FE, 2, None);

    expect_v5_read_failure(&fixture, V5StoreReadResult::FileVersionIncompatibleFailure);

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
}

#[test]
fn test_migration_failure_missing_details_v5() {
    let fixture = V4StoreTest::new();
    // Write V5 file without ListDetails.
    fixture.write_v5_file_format_proto_to_file(0x600D71FE, 10, None);

    expect_v5_read_failure(&fixture, V5StoreReadResult::HashPrefixInfoMissingFailure);
}
