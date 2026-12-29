// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of reading the store file: `ReadFromDisk`, `Initialize` and the
//! version and checksum that a read sets.

use chromium_proto::components::safe_browsing::core::common::proto::v5_store::Checksum;
use chromium_proto::wire::Message;

use super::*;

#[test]
fn test_read_from_empty_file() {
    let fixture = V5StoreTest::new();
    write_file(&fixture.store_path, b"");
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::FileEmptyFailure,
        fixture.read_from_disk(&mut store)
    );
}

#[test]
fn test_read_from_absent_file() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::FileOpenFailure,
        fixture.read_from_disk(&mut store)
    );
}

#[test]
fn test_read_from_invalid_contents_file() {
    let fixture = V5StoreTest::new();
    write_file(&fixture.store_path, b"Chromium");
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::ProtoParsingFailure,
        fixture.read_from_disk(&mut store)
    );
}

#[test]
fn test_read_from_file_with_unknown_proto() {
    let fixture = V5StoreTest::new();
    let checksum = Checksum {
        sha256: Some(b"checksum".to_vec()),
        ..Default::default()
    };
    write_file(&fixture.store_path, checksum.encode());

    // Even though a completely different proto was written to the file, the
    // parsing does not fail. This shows the importance of a magic number.
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::UnexpectedMagicNumberFailure,
        fixture.read_from_disk(&mut store)
    );
}

#[test]
fn test_read_from_unexpected_magic_file() {
    let fixture = V5StoreTest::new();
    fixture.write_file_format_proto_to_file(111, 0, None);
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::UnexpectedMagicNumberFailure,
        fixture.read_from_disk(&mut store)
    );
}

#[test]
fn test_read_from_low_version_file() {
    let fixture = V5StoreTest::new();
    fixture.write_file_format_proto_to_file(MAGIC, 2, None);
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::FileVersionIncompatibleFailure,
        fixture.read_from_disk(&mut store)
    );
}

#[test]
fn test_read_from_no_hash_prefix_info_file() {
    let fixture = V5StoreTest::new();
    fixture.write_file_format_proto_to_file(MAGIC, 10, None);
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::HashPrefixInfoMissingFailure,
        fixture.read_from_disk(&mut store)
    );
}

#[test]
fn test_read_from_no_hash_prefixes_file() {
    let fixture = V5StoreTest::new();
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        checksum: Some(Checksum {
            sha256: Some(sha256_of(&[])),
            ..Default::default()
        }),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));
    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());
    assert!(store.verify_checksum());
    assert!(fixture.hash_prefix_list(&store).view().is_empty());
    assert_eq!(60, fixture.get_file_size(&store));

    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result",
        V5ApplyUpdateResult::Success as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result.V5StoreTest",
        V5ApplyUpdateResult::Success as i64,
    );
}

#[test]
fn test_read_from_invalid_hash_prefix_list() {
    let fixture = V5StoreTest::new();
    // Manually create an invalid store on disk.
    let list_details = ListDetails {
        version: Some(b"test_client_version".to_vec()),
        hash_file: Some(V5HashFile {
            extension: Some("foo".to_owned()),
            // The size is 6, which is not a multiple of 4.
            file_size: Some(6),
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
    write_file(&with_extension(&fixture.store_path, "foo"), b"abcdef");

    // The prefix size is 4. This causes a failure in the read.
    let mut read_store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::HashPrefixListGenerationFailure,
        fixture.read_from_disk(&mut read_store)
    );
    assert!(read_store.version().is_empty());
    assert!(fixture.hash_prefix_list(&read_store).view().is_empty());
    assert_eq!(0, fixture.get_file_size(&read_store));

    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result",
        V5ApplyUpdateResult::FileSizeNotMultipleOfPrefixSize as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result.V5StoreTest",
        V5ApplyUpdateResult::FileSizeNotMultipleOfPrefixSize as i64,
    );
}

#[test]
fn test_read_with_missing_hash_file() {
    let fixture = V5StoreTest::new();
    // Write only the file format to disk. The hash file is missing.
    let list_details = ListDetails {
        version: Some(b"test_client_version".to_vec()),
        hash_file: Some(V5HashFile {
            extension: Some("foo".to_owned()),
            file_size: Some(4),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut file_format = V5StoreFileFormat::default();
    fixture.write_file_format_proto_to_file_format(
        &mut file_format,
        MAGIC,
        10,
        Some(&list_details),
    );
    let mut store = fixture.store(4, true, false);

    assert_eq!(
        V5StoreReadResult::HashPrefixListGenerationFailure,
        fixture.read_from_disk(&mut store)
    );

    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result",
        V5ApplyUpdateResult::MmapFailure as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result.V5StoreTest",
        V5ApplyUpdateResult::MmapFailure as i64,
    );
}

#[test]
fn test_initialize_succeeds() {
    let fixture = V5StoreTest::new();
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));
    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    expect_unique_sample(
        "SafeBrowsing.V5StoreRead.Result",
        V5StoreReadResult::ReadSuccess as i64,
    );
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid", 1);
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid.V5StoreTest", 1);
    expect_unique_sample("SafeBrowsing.SBStoreRead.Success", 1);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid", 1);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid.V5StoreTest", 1);
}

#[test]
fn test_initialize_succeeds_with_v5_suffix() {
    let fixture = V5StoreTest::new();
    let v5_store_path = fixture.dir().join("V5StoreTest_v5.store");

    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        ..Default::default()
    };
    let file_format = V5StoreFileFormat {
        magic_number: Some(MAGIC),
        file_version: Some(10),
        list_details: Some(list_details),
        ..Default::default()
    };
    write_file(&v5_store_path, file_format.encode());

    let mut store = fixture.store_at(&v5_store_path, 4, true, false);
    store.initialize();
    assert!(store.has_valid_data());

    expect_unique_sample(
        "SafeBrowsing.V5StoreRead.Result",
        V5StoreReadResult::ReadSuccess as i64,
    );
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid", 1);
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid.V5StoreTest_v5", 1);
    expect_unique_sample("SafeBrowsing.SBStoreRead.Success", 1);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid", 1);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid.V5StoreTest", 1);
}

#[test]
fn test_initialize_fails() {
    let fixture = V5StoreTest::new();
    // No file on disk, so `initialize` fails.
    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(!store.has_valid_data());

    expect_unique_sample(
        "SafeBrowsing.V5StoreRead.Result",
        V5StoreReadResult::FileOpenFailure as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5Store.V4ToV5MigrationResult",
        V4ToV5MigrationResult::V4StoreNotFound as i64,
    );
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid", 0);
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid.V5StoreTest", 0);
    expect_unique_sample("SafeBrowsing.SBStoreRead.Success", 0);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid", 0);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid.V5StoreTest", 0);
}

#[test]
fn test_read_from_disk_does_not_set_valid_data() {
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
    // Only `initialize` sets the valid-data flag.
    assert!(!store.has_valid_data());

    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid", 0);
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid.V5StoreTest", 0);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid", 0);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid.V5StoreTest", 0);
    expect_total_count("SafeBrowsing.V5StoreRead.Result", 0);
    expect_total_count("SafeBrowsing.SBStoreRead.Success", 0);
}

#[test]
fn test_has_valid_data_logging_heuristic() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    // The first call logs.
    store.has_valid_data();
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid", 0);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid", 0);

    // Calls 2 to 256 do not log.
    for _ in 2..=256 {
        store.has_valid_data();
    }
    expect_unique_sample("SafeBrowsing.V5Store.IsStoreValid", 0);
    expect_unique_sample("SafeBrowsing.SBStore.IsStoreValid", 0);

    // The next call logs again, which makes two samples.
    store.has_valid_data();
    assert_eq!(
        vec![0, 0],
        histograms().samples("SafeBrowsing.V5Store.IsStoreValid")
    );
    assert_eq!(
        vec![0, 0],
        histograms().samples("SafeBrowsing.SBStore.IsStoreValid")
    );
}

#[test]
fn test_read_from_no_version_file() {
    let fixture = V5StoreTest::new();
    // The version is omitted.
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&ListDetails::default()));
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );
    assert!(store.version().is_empty());
}

#[test]
fn test_read_with_valid_checksum() {
    let fixture = V5StoreTest::new();
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        checksum: Some(Checksum {
            sha256: Some(b"test_checksum_value_32_bytes____".to_vec()),
            ..Default::default()
        }),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );
    assert_eq!(
        b"test_checksum_value_32_bytes____".as_slice(),
        fixture.get_expected_checksum(&store)
    );
}

#[test]
fn test_read_with_missing_sha256() {
    let fixture = V5StoreTest::new();
    // The checksum is present but has no SHA-256.
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        checksum: Some(Checksum::default()),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));
    let mut store = fixture.store(4, true, false);
    assert_eq!(
        V5StoreReadResult::ReadSuccess,
        fixture.read_from_disk(&mut store)
    );
    assert!(fixture.get_expected_checksum(&store).is_empty());
}

#[test]
fn test_read_with_valid_hash_prefix_list() {
    let fixture = V5StoreTest::new();
    let data = b"abcd";
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        hash_file: Some(V5HashFile {
            extension: Some("foo".to_owned()),
            file_size: Some(4),
            ..Default::default()
        }),
        checksum: Some(Checksum {
            sha256: Some(sha256_of(data)),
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
    let encoded = file_format.encode();

    // Write the main proto, and the valid hash file of 4 bytes.
    write_file(&fixture.store_path, &encoded);
    write_file(&with_extension(&fixture.store_path, "foo"), data);

    let mut store = fixture.store(4, true, false);
    store.initialize();
    assert!(store.has_valid_data());
    assert_eq!(b"test_version", store.get_store_state());
    assert_eq!(
        b"abcd".as_slice(),
        fixture.prefixes_at(&store, 4).as_slice()
    );
    assert_eq!(encoded.len() as i64 + 4, fixture.get_file_size(&store));

    assert!(store.verify_checksum());

    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result",
        V5ApplyUpdateResult::Success as i64,
    );
    expect_unique_sample(
        "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result.V5StoreTest",
        V5ApplyUpdateResult::Success as i64,
    );
}
