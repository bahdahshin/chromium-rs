// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the update category that is recorded for each update.

use super::*;

#[test]
fn update_category_post_migration_partial_update() {
    let fixture = V5StoreTest::new();
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        Some("v4_version"),
        Some(b"".as_slice()),
        &[],
        4,
    );
    let store_path = fixture.dir().join("V5StoreTest_v5.store");
    let mut store = fixture.store_at(&store_path, 4, true, false);
    store.initialize();

    fixture.apply_update_and_verify_category(
        &mut store,
        true,
        SafeBrowsingUpdateCategory::PostMigrationPartialUpdate,
        "v5_version_1",
    );
}

#[test]
fn update_category_post_migration_full_update() {
    let fixture = V5StoreTest::new();
    fixture.write_v4_file_format_proto_to_file(
        &fixture.v4_store_path,
        MAGIC,
        9,
        Some("v4_version"),
        Some(b"".as_slice()),
        &[],
        4,
    );
    let store_path = fixture.dir().join("V5StoreTest_v5.store");
    let mut store = fixture.store_at(&store_path, 4, true, false);
    store.initialize();
    assert_eq!(b"v4_version", store.get_store_state());

    fixture.apply_update_and_verify_category(
        &mut store,
        false,
        SafeBrowsingUpdateCategory::PostMigrationFullUpdate,
        "v5_version_1",
    );
}

#[test]
fn update_category_full_update() {
    let fixture = V5StoreTest::new();
    let store_path = fixture.dir().join("V5StoreTest_v5.store");
    let mut store = fixture.store_at(&store_path, 4, true, false);
    store.initialize();

    let mut updated_store = fixture
        .apply_update_and_verify_category(
            &mut store,
            false,
            SafeBrowsingUpdateCategory::NewDatabaseFullUpdate,
            "v5_version_1",
        )
        .expect("the update succeeds");

    fixture.apply_update_and_verify_category(
        &mut updated_store,
        false,
        SafeBrowsingUpdateCategory::RegularFullUpdate,
        "v5_version_2",
    );
}

#[test]
fn update_category_partial_update() {
    let fixture = V5StoreTest::new();
    let store_path = fixture.dir().join("V5StoreTest_v5.store");
    let mut store = fixture.store_at(&store_path, 4, true, false);
    store.initialize();

    let mut updated_store = fixture
        .apply_update_and_verify_category(
            &mut store,
            true,
            SafeBrowsingUpdateCategory::NewDatabasePartialUpdate,
            "v5_version_1",
        )
        .expect("the update succeeds");

    fixture.apply_update_and_verify_category(
        &mut updated_store,
        true,
        SafeBrowsingUpdateCategory::RegularPartialUpdate,
        "v5_version_2",
    );
}
