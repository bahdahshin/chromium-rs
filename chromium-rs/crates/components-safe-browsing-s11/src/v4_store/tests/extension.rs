// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `v4_store_unittest.cc`.

use super::*;

use components_safe_browsing_s6::sb_store::extension_id_to_hash;
use crypto_s1::hash::sha256;

/// The V4 data of the two extension IDs of the tests: the IDs as text.
fn extension_v4_data() -> Vec<u8> {
    let mut data = b"aapbdbdomjkkjkaonfhkkikfgjllcleb".to_vec();
    data.extend_from_slice(b"aapbdbdomjkkjkaonfhkkikfgjllclec");
    data
}

/// The V5 hash data of the two extension IDs of the tests: each ID is converted
/// to its 32-byte hash, and the hashes are concatenated.
fn extension_hash_data() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend(extension_id_to_hash(b"aapbdbdomjkkjkaonfhkkikfgjllcleb"));
    data.extend(extension_id_to_hash(b"aapbdbdomjkkjkaonfhkkikfgjllclec"));
    data
}

/// `RunExtensionMigrationFailureTest`: writes a V5 store with a hash file of the
/// given size and content, runs `setup_failure_condition`, reads the store, and
/// checks that the migration failed with `expected_result`.
fn run_extension_migration_failure_test(
    fixture: &V4StoreTest,
    v5_hash_file_size: u64,
    v5_hash_file_content: Option<&[u8]>,
    setup_failure_condition: Option<Box<dyn FnOnce()>>,
    expected_result: ConvertExtensionBlocklistV5ToV4Result,
    expect_v5_hash_file_deleted: bool,
    teardown_cleanup: Option<Box<dyn FnOnce()>>,
) {
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", v5_hash_file_size));
    fixture.write_v5_file_format_proto_to_file(0x600D71FE, 10, Some(details));

    if let Some(content) = v5_hash_file_content {
        fixture.write_v5_hash("foo", content);
    }

    if let Some(setup) = setup_failure_condition {
        setup();
    }

    let mut store = fixture.store(16, true, true);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.ConvertExtensionBlocklistV5ToV4Result",
        expected_result as i64,
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::ExtensionBlocklistMigrationFailed as i64,
    );

    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.store_path));
    if expect_v5_hash_file_deleted {
        assert!(!path_exists(&fixture.v5_path("foo")));
    }

    if let Some(teardown) = teardown_cleanup {
        teardown();
    }
}

/// `RunExtensionMigrationChecksumTest`: migrates a V5 extensions blocklist with
/// the checksum `override_checksum`, or with the real checksum when it is
/// `None`. The migration succeeds when `expect_success` is set.
fn run_extension_migration_checksum_test(
    fixture: &V4StoreTest,
    override_checksum: Option<Vec<u8>>,
    expect_success: bool,
) {
    let v5_hash_data = extension_hash_data();
    let mut details = list_details("v5_version");
    details.checksum = Some(v5_checksum(&match &override_checksum {
        Some(checksum) => checksum.clone(),
        None => sha256(&ReferencePrimitives, &v5_hash_data).to_vec(),
    }));
    details.hash_file = Some(v5_hash_file("foo", v5_hash_data.len() as u64));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", &v5_hash_data);

    let mut store = fixture.store(16, true, true);
    let expected_read_result = if expect_success {
        StoreReadResult::ReadSuccess
    } else {
        StoreReadResult::V5ToV4MigrationFailure
    };
    assert_eq!(expected_read_result, store.read_from_disk());

    if expect_success {
        // Verify V4 files created.
        assert!(path_exists(&fixture.store_path));
        assert!(path_exists(&fixture.v4_path("32_foo")));

        // Verify V5 files deleted.
        assert!(!path_exists(&fixture.v5_store_path));
        assert!(!path_exists(&fixture.v5_path("foo")));
        assert_eq!(b"v5_version", store.state());

        // Verify data.
        let expected_v4_data = extension_v4_data();
        assert_eq!(
            expected_v4_data.as_slice(),
            store.hash_prefix_map.view()[&32]
        );

        // Verify checksum.
        if override_checksum.as_deref() != Some(b"".as_slice()) {
            let expected_checksum = sha256(&ReferencePrimitives, &expected_v4_data);
            assert_eq!(
                expected_checksum.as_slice(),
                store.expected_checksum.as_slice()
            );
        } else {
            assert!(store.expected_checksum.is_empty());
        }
    } else {
        // Verify files are wiped on failure.
        assert!(!path_exists(&fixture.v5_store_path));
        assert!(!path_exists(&fixture.v5_path("foo")));
        assert!(!path_exists(&fixture.store_path));
    }

    let expected_migration_result = if expect_success {
        V5ToV4MigrationResult::V5ToV4MigrationSucceeded
    } else {
        V5ToV4MigrationResult::ExtensionBlocklistMigrationFailed
    };
    let expected_conversion_result = if expect_success {
        ConvertExtensionBlocklistV5ToV4Result::Success
    } else {
        ConvertExtensionBlocklistV5ToV4Result::V5ChecksumMismatch
    };
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        expected_migration_result as i64,
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.ConvertExtensionBlocklistV5ToV4Result",
        expected_conversion_result as i64,
    );
}

#[test]
fn test_extension_migration_cleanup_on_late_failure() {
    let fixture = V4StoreTest::new();
    let v5_hash_data = extension_hash_data();
    let mut details = list_details("v5_version");
    details.checksum = Some(v5_checksum(&sha256(&ReferencePrimitives, &v5_hash_data)));
    details.hash_file = Some(v5_hash_file("foo", v5_hash_data.len() as u64));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", &v5_hash_data);

    // Force failure when writing temp_store_path by creating a directory there.
    let temp_store_path = fixture.v4_path("tmp");
    fs::create_dir(&temp_store_path).expect("the temp directory can be created");

    let mut store = fixture.store(16, true, true);
    assert_eq!(
        StoreReadResult::V5ToV4MigrationFailure,
        store.read_from_disk()
    );

    // Verify V5 files are wiped.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));

    // Verify converted hash file is wiped.
    assert!(!path_exists(&fixture.v4_path("32_foo")));

    // Clean up the directory we created so it doesn't affect other tests.
    let _ignored = fs::remove_dir_all(&temp_store_path);

    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::WriteV4FileFailure as i64,
    );
}

#[test]
fn test_extension_migration_success() {
    let fixture = V4StoreTest::new();
    let v5_hash_data = extension_hash_data();
    let mut details = list_details("v5_version");
    details.hash_file = Some(v5_hash_file("foo", v5_hash_data.len() as u64));
    fixture.write_v5_store(&v5_file(0x600D71FE, 10, details));
    fixture.write_v5_hash("foo", &v5_hash_data);

    let mut store = fixture.store(16, true, true);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());

    // Verify V4 files created.
    assert!(path_exists(&fixture.store_path));
    assert!(path_exists(&fixture.v4_path("32_foo")));

    // Verify V5 files deleted.
    assert!(!path_exists(&fixture.v5_store_path));
    assert!(!path_exists(&fixture.v5_path("foo")));
    assert_eq!(b"v5_version", store.state());

    // Expected V4 IDs (32 bytes each).
    assert_eq!(
        extension_v4_data().as_slice(),
        store.hash_prefix_map.view()[&32]
    );

    // Verify checksum is not written because the source had no checksum.
    assert!(store.expected_checksum.is_empty());

    // Verify UMA.
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::V5ToV4MigrationSucceeded as i64,
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.ConvertExtensionBlocklistV5ToV4Result",
        ConvertExtensionBlocklistV5ToV4Result::Success as i64,
    );
}

#[test]
fn test_extension_migration_failure_invalid_file_size() {
    let fixture = V4StoreTest::new();
    run_extension_migration_failure_test(
        &fixture,
        16,
        Some(b"123456789012345"),
        None,
        ConvertExtensionBlocklistV5ToV4Result::InvalidFileSize,
        true,
        None,
    );
}

#[test]
fn test_extension_migration_failure_read_v5() {
    let fixture = V4StoreTest::new();
    let v5_hash_path = fixture.v5_path("foo");
    let setup_path = v5_hash_path.clone();
    let teardown_path = v5_hash_path.clone();
    run_extension_migration_failure_test(
        &fixture,
        16,
        None,
        Some(Box::new(move || {
            fs::create_dir(&setup_path).expect("the hash file directory can be created");
        })),
        ConvertExtensionBlocklistV5ToV4Result::ReadV5Failed,
        false,
        Some(Box::new(move || {
            let _ignored = fs::remove_dir_all(&teardown_path);
        })),
    );
}

#[test]
fn test_extension_migration_failure_write_v4() {
    let fixture = V4StoreTest::new();
    let v4_hash_path = fixture.v4_path("32_foo");
    let setup_path = v4_hash_path.clone();
    let teardown_path = v4_hash_path.clone();
    run_extension_migration_failure_test(
        &fixture,
        16,
        Some(b"1234567890123456"),
        Some(Box::new(move || {
            fs::create_dir(&setup_path).expect("the V4 hash file directory can be created");
        })),
        ConvertExtensionBlocklistV5ToV4Result::WriteV4Failed,
        true,
        Some(Box::new(move || {
            let _ignored = fs::remove_dir_all(&teardown_path);
        })),
    );
}

#[test]
fn test_extension_migration_no_hash_files() {
    let fixture = V4StoreTest::new();
    let mut details = list_details("v5_version");
    details.checksum = Some(v5_checksum(b"v5_checksum"));
    fixture.write_v5_file_format_proto_to_file(0x600D71FE, 10, Some(details));

    let mut store = fixture.store(16, true, true);
    assert_eq!(StoreReadResult::ReadSuccess, store.read_from_disk());

    assert!(path_exists(&fixture.store_path));
    assert!(!path_exists(&fixture.v5_store_path));
    assert_eq!(b"v5_version", store.state());
    assert!(store.hash_prefix_map.view().is_empty());

    assert_eq!(
        0,
        histograms().total("SafeBrowsing.V4Store.ConvertExtensionBlocklistV5ToV4Result")
    );
    V4StoreTest::expect_unique_sample(
        "SafeBrowsing.V4Store.V5ToV4MigrationResult",
        V5ToV4MigrationResult::V5ToV4MigrationSucceeded as i64,
    );
}

#[test]
fn test_extension_migration_failure_checksum_mismatch() {
    let fixture = V4StoreTest::new();
    let dummy_checksum = vec![b'x'; 32];
    run_extension_migration_checksum_test(&fixture, Some(dummy_checksum), false);
}

#[test]
fn test_extension_migration_success_with_checksum() {
    let fixture = V4StoreTest::new();
    run_extension_migration_checksum_test(&fixture, None, true);
}

#[test]
fn test_extension_migration_success_with_empty_checksum() {
    let fixture = V4StoreTest::new();
    run_extension_migration_checksum_test(&fixture, Some(Vec::new()), true);
}
