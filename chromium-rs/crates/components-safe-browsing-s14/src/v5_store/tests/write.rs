// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the writes of the store to disk, and of the removal of the
//! files that the store no longer uses.

use std::collections::BTreeSet;

use components_safe_browsing_s6::hash_prefix_container::get_path;
use components_safe_browsing_s6::sb_store::cleanup_extra_files;

use super::*;

/// The checksum of the four bytes `0x11 0x22 0x33 0x44`, which the tests of
/// the writes apply as additions.
fn additions_checksum() -> Vec<u8> {
    sha256_of(&[0x11, 0x22, 0x33, 0x44])
}

/// An update that adds `0x11223344`, with `version` and its checksum.
fn one_addition_update(version: &str) -> HashList {
    HashList {
        version: version.as_bytes().to_vec(),
        sha256_checksum: additions_checksum(),
        compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
            RiceDeltaEncoded32Bit {
                first_value: 0x1122_3344,
                rice_parameter: 3,
                entries_count: 0,
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// An empty update, with the checksum of the empty store.
fn empty_update(version: &str) -> HashList {
    HashList {
        version: version.as_bytes().to_vec(),
        sha256_checksum: sha256_of(&[]),
        ..Default::default()
    }
}

#[test]
fn write_to_disk_fails_rename() {
    let fixture = V5StoreTest::new();
    // A directory at the store path makes the rename of the new file fail.
    let directory_store_path = fixture.dir().join("failure.store");
    assert!(fs::create_dir(&directory_store_path).is_ok());

    let mut store = fixture.store_at(&directory_store_path, 4, true, false);

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(empty_update("new_version")))
        .is_none());

    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::WriteFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(0),
        Some(V5StoreWriteResult::UnableToRenameFailure),
        ".failure",
    );
}

#[test]
fn write_to_disk_fails_write() {
    let fixture = V5StoreTest::new();
    // The directory of the store does not exist, so the write fails.
    let non_writable_dir = fixture.dir().join("nonexistent_dir").join("some.store");

    let mut store = fixture.store_at(&non_writable_dir, 4, true, false);

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(empty_update("new_version")))
        .is_none());

    fixture.check_apply_update_histograms(
        "Full",
        V5ApplyUpdateResult::WriteFailure,
        Some(V5DecodeResult::Success),
        Some(V5DecodeResult::Success),
        Some(0),
        Some(0),
        Some(V5StoreWriteResult::UnexpectedBytesWrittenFailure),
        ".some",
    );
}

#[test]
fn clean_up_old_files() {
    let fixture = V5StoreTest::new();
    // Dummy files that the store does not use.
    let dummy_file1 = with_extension(&fixture.store_path, "dummy1");
    let dummy_file2 = with_extension(&fixture.store_path, "dummy2");
    assert!(write_file(&dummy_file1, b"stuff"));
    assert!(write_file(&dummy_file2, b"other_stuff"));

    let mut store = fixture.store(4, true, false);

    // Apply an update with an addition, which creates a new hash file.
    let updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(one_addition_update("new_version")))
        .expect("the update succeeds");

    // Before the cleanup, the dummy files exist.
    assert!(path_exists(&dummy_file1));
    assert!(path_exists(&dummy_file2));

    let paths_in_use: BTreeSet<PathBuf> = updated_store.get_paths_in_use().into_iter().collect();
    cleanup_extra_files(&fixture.store_path, &paths_in_use);

    // The dummy files are deleted.
    assert!(!path_exists(&dummy_file1));
    assert!(!path_exists(&dummy_file2));

    // The main store file exists.
    assert!(path_exists(&fixture.store_path));

    // The new hash file exists.
    let contents = fs::read(&fixture.store_path).expect("the store file is read");
    let file_format = V5StoreFileFormat::decode(&contents).expect("the store file is parsed");
    let hash_file = file_format
        .list_details
        .as_ref()
        .and_then(|details| details.hash_file.as_ref())
        .expect("the hash file is listed");
    let hash_file_path = get_path(
        &fixture.store_path,
        hash_file.extension.as_deref().unwrap_or_default(),
    );
    assert!(path_exists(&hash_file_path));
}

#[test]
fn write_to_disk_fails_delete_hash_file() {
    let fixture = V5StoreTest::new();
    let directory_store_path = fixture.dir().join("failure_additions.store");
    assert!(fs::create_dir(&directory_store_path).is_ok());

    let mut store = fixture.store_at(&directory_store_path, 4, true, false);

    let mut hash_list = HashList {
        version: b"new_version".to_vec(),
        ..Default::default()
    };
    hash_list.compressed_additions = Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
        RiceDeltaEncoded32Bit {
            first_value: 0x1122_3344,
            rice_parameter: 3,
            entries_count: 0,
            ..Default::default()
        },
    ));

    assert!(fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .is_none());

    // No files are left in the directory of the test, apart from the store
    // directory itself.
    let leftover_files = fs::read_dir(fixture.dir())
        .expect("the directory is read")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .count();
    assert_eq!(0, leftover_files);
}
