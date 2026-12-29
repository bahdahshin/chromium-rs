// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the migration of the V4 store to V5, except the migration of
//! the extensions blocklist.

use super::*;

/// Writes a V4 store file at the V4 path of `fixture`, with the client state
/// `v4_version` and the checksum `v4_checksum`, as most tests do.
fn write_v4_store(fixture: &V5StoreTest, hash_files: &[(&str, u64)]) {
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        Some("v4_version"),
        Some(b"v4_checksum".as_slice()),
        hash_files,
        4,
    );
}

#[test]
fn test_migration_already_v5() {
    let fixture = V5StoreTest::new();
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::DiskAlreadyV5 as i64,
    );
}

#[test]
fn test_migration_not_eligible_wipe_succeeds() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("4_foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"abcd");

    let mut store = fixture.store(4, false, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationWipedSuccessfully,
        fixture.read_from_disk(&mut store)
    );

    // The V4 files are wiped.
    assert!(!path_exists(&fixture.v4_store_path));
    assert!(!path_exists(&with_extension(
        &fixture.v4_store_path,
        "4_foo"
    )));

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::StoreIneligibleWipeSucceeded as i64,
    );
    expect_total_count(
        "SafeBrowsing.V5Store.V4ToV5Migration.TimeTaken.V5StoreTest",
        1,
    );
}

#[test]
fn test_migration_not_eligible_wipe_fails() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("4_foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"abcd");

    // Force the wipe to fail by making the V4 store path a non-empty directory.
    fs::remove_file(&fixture.v4_store_path).expect("the V4 store file is removed");
    fs::create_dir(&fixture.v4_store_path).expect("the directory is created");
    fs::write(fixture.v4_store_path.join("dummy"), b"dummy").expect("the dummy is written");

    let mut store = fixture.store(4, false, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::StoreIneligibleWipeFailed as i64,
    );

    // Clean up the directory.
    fs::remove_dir_all(&fixture.v4_store_path).expect("the directory is removed");
}

#[test]
fn test_migration_not_eligible_wipe_hash_file_fails_wipe_store_file_succeeds() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("4_foo", 4)]);

    // Force the hash file wipe to fail by making it a non-empty directory.
    let hash_file_path = with_extension(&fixture.v4_store_path, "4_foo");
    fs::create_dir(&hash_file_path).expect("the directory is created");
    fs::write(hash_file_path.join("dummy"), b"dummy").expect("the dummy is written");

    let mut store = fixture.store(4, false, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    // The V4 hash file still exists, because the wipe could not delete it.
    assert!(path_exists(&hash_file_path));
    // In spite of that, the V4 store file was deleted.
    assert!(!path_exists(&fixture.v4_store_path));

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::StoreIneligibleWipeFailed as i64,
    );

    // Clean up the directory.
    fs::remove_dir_all(&hash_file_path).expect("the directory is removed");
}

#[test]
fn test_migration_v4_not_found() {
    let fixture = V5StoreTest::new();
    // Neither the V5 file nor the V4 file exists.
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::FileOpenFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4StoreNotFound as i64,
    );
}

#[test]
fn test_migration_success() {
    let fixture = V5StoreTest::new();
    // A valid V4 store, and a hash file with the "4_" prefix in the extension.
    write_v4_store(&fixture, &[("4_foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"abcd");

    let mut store = fixture.store(4, true, false);
    // The read performs the migration, and succeeds.
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );

    // The V5 files exist, and the extension has no "4_" prefix.
    assert!(path_exists(&fixture.store_path));
    assert!(path_exists(&with_extension(&fixture.store_path, "foo")));
    assert!(!path_exists(&with_extension(&fixture.store_path, "4_foo")));

    // The V4 store file and the hash file are deleted.
    assert!(!path_exists(&fixture.v4_store_path));
    assert!(!path_exists(&with_extension(
        &fixture.v4_store_path,
        "4_foo"
    )));

    // The store can be read now.
    assert_eq!(b"v4_version", store.version());
    assert_eq!(
        b"abcd".as_slice(),
        fixture.prefixes_at(&store, 4).as_slice()
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4ToV5MigrationSucceeded as i64,
    );
    expect_total_count(
        "SafeBrowsing.V5Store.V4ToV5Migration.TimeTaken.V5StoreTest",
        1,
    );
}

#[test]
fn test_migration_proto_parsing_failure() {
    let fixture = V5StoreTest::new();
    // A corrupted V4 file.
    write_file(&fixture.v4_store_path, b"CorruptedProtoContent");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::ReadV4Failed as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5Migration.V4ReadFailureReason",
        StoreReadResult::ProtoParsingFailure as i64,
    );
}

#[test]
fn test_migration_unexpected_magic() {
    let fixture = V5StoreTest::new();
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        111,
        9,
        Some("v4_version"),
        Some(b"v4_checksum".as_slice()),
        &[],
        4,
    );

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::ReadV4Failed as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5Migration.V4ReadFailureReason",
        StoreReadResult::UnexpectedMagicNumberFailure as i64,
    );
}

#[test]
fn test_migration_version_incompatible() {
    let fixture = V5StoreTest::new();
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        8,
        Some("v4_version"),
        Some(b"v4_checksum".as_slice()),
        &[],
        4,
    );

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::ReadV4Failed as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5Migration.V4ReadFailureReason",
        StoreReadResult::FileVersionIncompatibleFailure as i64,
    );
}

#[test]
fn test_migration_multiple_hash_files_not_supported() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("foo", 4), ("bar", 4)]);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::MultipleHashFilesFailure as i64,
    );
}

#[test]
fn test_migration_prefix_size_mismatch() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "foo"), b"abcd");

    // The store has prefixes of 8 bytes, and the V4 file has 4.
    let mut store = fixture.store(8, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::PrefixSizeMismatchFailure as i64,
    );
}

#[test]
fn test_migration_hash_file_missing() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("foo", 4)]);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::HashFileMissingFailure as i64,
    );
}

#[test]
fn test_migration_write_v5_failure() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("4_foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"abcd");

    // A directory at the temporary path makes the write of the V5 file fail.
    let temp_store_path = with_extension(&fixture.store_path, "tmp");
    fs::create_dir(&temp_store_path).expect("the directory is created");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    // The V4 files and the partial V5 files are deleted.
    assert!(!path_exists(&with_extension(
        &fixture.v4_store_path,
        "4_foo"
    )));
    assert!(!path_exists(&with_extension(&fixture.store_path, "foo")));
    assert!(!path_exists(&fixture.v4_store_path));

    // Clean up the directory.
    let _ignored = fs::remove_dir(&temp_store_path);

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::WriteV5FileFailure as i64,
    );
}

#[test]
fn test_migration_v4_empty() {
    let fixture = V5StoreTest::new();
    write_file(&fixture.v4_store_path, b"");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::ReadV4Failed as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5Migration.V4ReadFailureReason",
        StoreReadResult::FileEmptyFailure as i64,
    );
}

#[test]
fn test_migration_no_hash_files() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[]);

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );

    assert!(path_exists(&fixture.store_path));
    assert!(!path_exists(&fixture.v4_store_path));

    assert_eq!(b"v4_version", store.version());
    assert!(fixture.hash_prefix_list(&store).view().is_empty());

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4ToV5MigrationSucceeded as i64,
    );
}

#[test]
fn test_migration_failure_no_underscore() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "foo"), b"abcd");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::ExtensionParsingFailure as i64,
    );
}

#[test]
fn test_migration_failure_empty_v5_extension() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("foo_", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "foo_"), b"abcd");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::ExtensionParsingFailure as i64,
    );
}

#[test]
fn test_migration_rename_failure() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("4_foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"abcd");

    // A directory at the destination of the hash file makes the rename fail.
    let v5_hash_file_path = with_extension(&fixture.store_path, "foo");
    fs::create_dir(&v5_hash_file_path).expect("the directory is created");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    // The V4 files are deleted.
    assert!(!path_exists(&fixture.v4_store_path));
    assert!(!path_exists(&with_extension(
        &fixture.v4_store_path,
        "4_foo"
    )));
    assert!(!path_exists(&fixture.store_path));

    // Clean up the directory.
    let _ignored = fs::remove_dir(&v5_hash_file_path);

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::RenameHashFileFailure as i64,
    );
}

#[test]
fn test_migration_missing_optional_fields() {
    let fixture = V5StoreTest::new();
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        None,
        None,
        &[("4_foo", 4)],
        4,
    );
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"abcd");

    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );

    assert!(path_exists(&fixture.store_path));
    assert!(path_exists(&with_extension(&fixture.store_path, "foo")));

    // The optional fields are missing.
    assert!(store.version().is_empty());
    assert!(fixture.get_expected_checksum(&store).is_empty());

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4ToV5MigrationSucceeded as i64,
    );
}

#[test]
fn test_migration_success_but_read_failure() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("4_foo", 4)]);
    // A corrupted hash file, with 2 bytes where 4 are expected.
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"ab");

    let mut store = fixture.store(4, true, false);
    // The read fails because the hash file has the wrong size, although the
    // migration itself succeeded.
    assert_eq!(
        V5StoreReadResult::HashPrefixListGenerationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4ToV5MigrationSucceeded as i64,
    );
}

#[test]
fn test_migration_rename_v5_store_file_failure() {
    let fixture = V5StoreTest::new();
    write_v4_store(&fixture, &[("4_foo", 4)]);
    write_file(&with_extension(&fixture.v4_store_path, "4_foo"), b"abcd");

    // A directory at the store path makes the rename of the V5 file fail.
    fs::create_dir(&fixture.store_path).expect("the directory is created");

    let mut store = fixture.store(4, true, false);

    // Call the migration directly, to bypass the check that the store exists.
    let v4_store_path = fixture.v4_store_path.clone();
    assert_eq!(
        V4ToV5MigrationResult::RenameV5StoreFileFailure,
        fixture.migrate_from_v4(&mut store, &v4_store_path)
    );

    // The V4 files are deleted.
    assert!(!path_exists(&fixture.v4_store_path));
    assert!(!path_exists(&with_extension(
        &fixture.v4_store_path,
        "4_foo"
    )));

    // The temporary file is deleted.
    assert!(!path_exists(&with_extension(&fixture.store_path, "tmp")));

    // Clean up the directory.
    fs::remove_dir(&fixture.store_path).expect("the directory is removed");
}
