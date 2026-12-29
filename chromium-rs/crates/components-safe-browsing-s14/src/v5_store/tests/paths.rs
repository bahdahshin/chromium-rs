// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the paths that the store uses.

use std::collections::BTreeSet;

use super::*;

#[test]
fn get_paths_in_use() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);

    // Before the hash prefix list is loaded, only the store path is in use.
    assert_eq!(vec![fixture.store_path.clone()], store.get_paths_in_use());

    // Write the main file and the hash file.
    let list_details = ListDetails {
        version: Some(b"test_version".to_vec()),
        hash_file: Some(V5HashFile {
            extension: Some("foo".to_owned()),
            file_size: Some(4),
            ..Default::default()
        }),
        checksum: Some(Checksum {
            sha256: Some(sha256_of(b"abcd")),
            ..Default::default()
        }),
        ..Default::default()
    };
    fixture.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));
    assert!(write_file(
        &with_extension(&fixture.store_path, "foo"),
        b"abcd"
    ));

    store.initialize();
    assert!(store.has_valid_data());

    let paths: BTreeSet<PathBuf> = store.get_paths_in_use().into_iter().collect();
    let expected: BTreeSet<PathBuf> = [
        fixture.store_path.clone(),
        with_extension(&fixture.store_path, "foo"),
    ]
    .into_iter()
    .collect();
    assert_eq!(expected, paths);
}
