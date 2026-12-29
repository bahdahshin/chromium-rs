// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the migration of the extensions blocklist from V4 to V5. The
//! blocklist has 32-byte extension IDs in V4, and 16-byte hashes in V5.

use super::*;

/// `RunExtensionMigrationFailureTest`: writes a V4 store with one hash file of
/// `v4_hash_file_size` bytes, runs `setup_failure_condition`, and expects the
/// migration to fail with `expected_result`.
fn run_extension_migration_failure_test(
    fixture: &V5StoreTest,
    v4_hash_file_size: u64,
    setup_failure_condition: impl FnOnce(),
    expected_result: ConvertExtensionBlocklistV4ToV5Result,
    expect_v4_hash_file_deleted: bool,
    teardown_cleanup: impl FnOnce(),
) {
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        Some("v4_version"),
        None,
        &[("32_foo", v4_hash_file_size)],
        32,
    );

    setup_failure_condition();

    let mut store = fixture.store(16, true, true);
    assert_eq!(
        V5StoreReadResult::V4ToV5MigrationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5Store.ConvertExtensionBlocklistV4ToV5Result",
        expected_result as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::ExtensionBlocklistMigrationFailed as i64,
    );

    assert!(!path_exists(&fixture.v4_store_path));
    assert!(!path_exists(&fixture.store_path));
    if expect_v4_hash_file_deleted {
        assert!(!path_exists(&with_extension(
            &fixture.v4_store_path,
            "32_foo"
        )));
    }

    teardown_cleanup();
}

/// `RunExtensionMigrationChecksumTest`: migrates a V4 store whose checksum is
/// `override_checksum`, or the real checksum of the data if it is `None`.
/// `Some("")` writes an empty checksum.
fn run_extension_migration_checksum_test(
    fixture: &V5StoreTest,
    override_checksum: Option<&[u8]>,
    expect_success: bool,
) {
    let v4_hash_files = [("32_foo", 64_u64)];

    let v4_data = b"aapbdbdomjkkjkaonfhkkikfgjllcleb\
aapbdbdomjkkjkaonfhkkikfgjllclec";
    write_file(&with_extension(&fixture.v4_store_path, "32_foo"), v4_data);

    let checksum_to_write = match override_checksum {
        Some(checksum) => checksum.to_vec(),
        None => sha256_of(v4_data),
    };

    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        Some("v4_version"),
        Some(checksum_to_write.as_slice()),
        &v4_hash_files,
        32,
    );

    let mut store = fixture.store(16, true, true);

    let expected_read_result = if expect_success {
        V5StoreReadResult::ReadSuccess
    } else {
        V5StoreReadResult::V4ToV5MigrationFailure
    };
    assert_eq!(expected_read_result, fixture.read_from_disk(&mut store));

    if expect_success {
        // The V5 files are created.
        assert!(path_exists(&fixture.store_path));
        assert!(path_exists(&with_extension(&fixture.store_path, "foo")));
        assert!(!path_exists(&with_extension(&fixture.store_path, "32_foo")));

        // The V4 files are deleted.
        assert!(!path_exists(&fixture.v4_store_path));
        assert!(!path_exists(&with_extension(
            &fixture.v4_store_path,
            "32_foo"
        )));

        // The data is converted.
        assert_eq!(b"v4_version", store.version());
        let mut expected_v5_data = Vec::new();
        expected_v5_data.extend(fixture.extension_id_to_hash("aapbdbdomjkkjkaonfhkkikfgjllcleb"));
        expected_v5_data.extend(fixture.extension_id_to_hash("aapbdbdomjkkjkaonfhkkikfgjllclec"));
        assert_eq!(
            expected_v5_data.as_slice(),
            fixture.prefixes_at(&store, 16).as_slice()
        );

        // The checksum is the checksum of the V5 data, unless the V4 checksum
        // was empty.
        if override_checksum != Some(b"".as_slice()) {
            assert_eq!(
                sha256_of(&expected_v5_data),
                fixture.get_expected_checksum(&store)
            );
        } else {
            assert!(fixture.get_expected_checksum(&store).is_empty());
        }
    } else {
        // The files are wiped on failure.
        assert!(!path_exists(&fixture.v4_store_path));
        assert!(!path_exists(&with_extension(
            &fixture.v4_store_path,
            "32_foo"
        )));
        assert!(!path_exists(&fixture.store_path));
    }

    let expected_migration_result = if expect_success {
        V4ToV5MigrationResult::V4ToV5MigrationSucceeded
    } else {
        V4ToV5MigrationResult::ExtensionBlocklistMigrationFailed
    };
    let expected_conversion_result = if expect_success {
        ConvertExtensionBlocklistV4ToV5Result::Success
    } else {
        ConvertExtensionBlocklistV4ToV5Result::V4ChecksumMismatch
    };

    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        expected_migration_result as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.ConvertExtensionBlocklistV4ToV5Result",
        expected_conversion_result as i64,
    );
    // The checksum duration is recorded only when the checksum is not empty.
    let checksum_duration_count =
        usize::from(expect_success && override_checksum != Some(b"".as_slice()));
    expect_total_count(
        "SafeBrowsing.V5Store.ConvertExtensionBlocklistV4ToV5.ChecksumDuration",
        checksum_duration_count,
    );
}

#[test]
fn test_extension_migration_success() {
    let fixture = V5StoreTest::new();
    // Write a valid V4 store, and a hash file with two 32-byte IDs.
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        Some("v4_version"),
        None,
        &[("32_foo", 64)],
        32,
    );
    // Two valid extension IDs, with the characters 'a' to 'p'.
    write_file(
        &with_extension(&fixture.v4_store_path, "32_foo"),
        b"aapbdbdomjkkjkaonfhkkikfgjllcleb\
aapbdbdomjkkjkaonfhkkikfgjllclec",
    );

    // The V5 store has prefixes of 16 bytes.
    let mut store = fixture.store(16, true, true);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );

    // The V5 files are created and correct.
    assert!(path_exists(&fixture.store_path));
    assert!(path_exists(&with_extension(&fixture.store_path, "foo")));
    assert!(!path_exists(&with_extension(&fixture.store_path, "32_foo")));

    // The V4 files are deleted.
    assert!(!path_exists(&fixture.v4_store_path));
    assert!(!path_exists(&with_extension(
        &fixture.v4_store_path,
        "32_foo"
    )));

    // The data that was read.
    assert_eq!(b"v4_version", store.version());

    // The expected V5 hashes, of 16 bytes each.
    let mut expected_v5_data = Vec::new();
    expected_v5_data.extend(fixture.extension_id_to_hash("aapbdbdomjkkjkaonfhkkikfgjllcleb"));
    expected_v5_data.extend(fixture.extension_id_to_hash("aapbdbdomjkkjkaonfhkkikfgjllclec"));
    assert_eq!(
        expected_v5_data.as_slice(),
        fixture.prefixes_at(&store, 16).as_slice()
    );

    // No checksum is written, because the source had none.
    assert!(fixture.get_expected_checksum(&store).is_empty());

    expect_unique_sample(
        "SafeBrowsing.V5Store.ConvertExtensionBlocklistV4ToV5Result",
        ConvertExtensionBlocklistV4ToV5Result::Success as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4ToV5MigrationSucceeded as i64,
    );
}

#[test]
fn test_extension_migration_failure_invalid_id() {
    let fixture = V5StoreTest::new();
    let v4_path = fixture.v4_store_path.clone();
    run_extension_migration_failure_test(
        &fixture,
        64,
        || {
            // 'z' is not a valid extension ID character.
            write_file(
                &with_extension(&v4_path, "32_foo"),
                b"aapbdbdomjkkjkaonfhkkikfgjllclez\
aapbdbdomjkkjkaonfhkkikfgjllclec",
            );
        },
        ConvertExtensionBlocklistV4ToV5Result::InvalidExtensionId,
        true,
        || {},
    );
}

#[test]
fn test_extension_migration_failure_read_v4() {
    let fixture = V5StoreTest::new();
    let hash_file_path = with_extension(&fixture.v4_store_path, "32_foo");
    let setup_path = hash_file_path.clone();
    let teardown_path = hash_file_path.clone();
    run_extension_migration_failure_test(
        &fixture,
        64,
        // Make the read of the V4 file fail.
        || fs::create_dir(&setup_path).expect("the directory is created"),
        ConvertExtensionBlocklistV4ToV5Result::ReadV4Failed,
        false,
        || {
            let _ignored = fs::remove_dir_all(&teardown_path);
        },
    );
}

#[test]
fn test_extension_migration_failure_invalid_file_size() {
    let fixture = V5StoreTest::new();
    let v4_path = fixture.v4_store_path.clone();
    run_extension_migration_failure_test(
        &fixture,
        10,
        || {
            // The file size is 10, which is not a multiple of 32.
            write_file(&with_extension(&v4_path, "32_foo"), b"0123456789");
        },
        ConvertExtensionBlocklistV4ToV5Result::InvalidFileSize,
        true,
        || {},
    );
}

#[test]
fn test_extension_migration_failure_write_v5() {
    let fixture = V5StoreTest::new();
    let v5_hash_file_path = with_extension(&fixture.store_path, "foo");
    let v4_path = fixture.v4_store_path.clone();
    let setup_v5_path = v5_hash_file_path.clone();
    let teardown_v5_path = v5_hash_file_path.clone();
    run_extension_migration_failure_test(
        &fixture,
        32,
        || {
            // Valid V4 data, so that the read of the V4 file works.
            write_file(
                &with_extension(&v4_path, "32_foo"),
                b"aapbdbdomjkkjkaonfhkkikfgjllcleb",
            );
            // Make the write of the V5 file fail.
            fs::create_dir(&setup_v5_path).expect("the directory is created");
        },
        ConvertExtensionBlocklistV4ToV5Result::WriteV5Failed,
        true,
        || {
            let _ignored = fs::remove_dir_all(&teardown_v5_path);
        },
    );
}

#[test]
fn test_extension_migration_no_hash_files() {
    let fixture = V5StoreTest::new();
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        Some("v4_version"),
        Some(b"v4_checksum".as_slice()),
        &[],
        32,
    );

    let mut store = fixture.store(16, true, true);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );

    assert!(path_exists(&fixture.store_path));
    assert!(!path_exists(&fixture.v4_store_path));
    assert_eq!(b"v4_version", store.version());
    assert!(fixture.hash_prefix_list(&store).view().is_empty());

    // No conversion metrics are logged, because no hash file was processed.
    expect_total_count(
        "SafeBrowsing.V5Store.ConvertExtensionBlocklistV4ToV5Result",
        0,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4ToV5MigrationSucceeded as i64,
    );
}

#[test]
fn test_extension_migration_failure_checksum_mismatch() {
    let fixture = V5StoreTest::new();
    let dummy_checksum = [b'x'; 32];
    run_extension_migration_checksum_test(&fixture, Some(dummy_checksum.as_slice()), false);
}

#[test]
fn test_extension_migration_success_with_checksum() {
    let fixture = V5StoreTest::new();
    run_extension_migration_checksum_test(&fixture, None, true);
}

#[test]
fn test_extension_migration_success_with_empty_checksum() {
    let fixture = V5StoreTest::new();
    run_extension_migration_checksum_test(&fixture, Some(b"".as_slice()), true);
}
