// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `Reset`, of `CollectStoreInfo`, and of the file size records.

use chromium_proto::components::safe_browsing::core::common::proto::webui::DatabaseManagerInfo_DatabaseInfo_StoreInfo as StoreInfo;

use super::*;

#[test]
fn test_reset() {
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
    store.initialize();
    assert!(store.has_valid_data());
    assert_eq!(b"test_version", store.version());
    assert_eq!(
        b"test_checksum_value_32_bytes____".as_slice(),
        fixture.get_expected_checksum(&store).as_slice()
    );

    store.reset();

    assert!(!store.has_valid_data());
    assert!(store.version().is_empty());
    assert!(fixture.get_expected_checksum(&store).is_empty());
    assert!(fixture.hash_prefix_list(&store).view().is_empty());
    assert_eq!(0, fixture.get_file_size(&store));
}

#[test]
fn test_collect_store_info() {
    let fixture = V5StoreTest::new();
    let mut store = fixture.store(4, true, false);
    store.initialize();

    // Initially, the metrics have their default values.
    let mut store_info = StoreInfo::default();
    SbStore::collect_store_info(&store, &mut store_info);
    assert_eq!(Some("V5StoreTest"), store_info.file_name.as_deref());
    assert_eq!(Some(0), store_info.file_size_bytes);
    assert_eq!(Some("kUnknown"), store_info.v5_update_status.as_deref());
    assert!(store_info.state.as_deref().unwrap_or_default().is_empty());
    assert!(store_info.last_apply_update_time_millis.is_none());
    assert_eq!(Some(0), store_info.checks_attempted);

    // Each check is counted.
    store.get_matching_hash_prefix(b"12345678901234567890123456789012");
    let mut checked_store_info = StoreInfo::default();
    SbStore::collect_store_info(&store, &mut checked_store_info);
    assert_eq!(Some(1), checked_store_info.checks_attempted);

    store.get_matching_hash_prefix(b"abcdefghijklmnopqrstuvwxyz123456");
    let mut checked_store_info_2 = StoreInfo::default();
    SbStore::collect_store_info(&store, &mut checked_store_info_2);
    assert_eq!(Some(2), checked_store_info_2.checks_attempted);

    // A successful update.
    let expected_data = [0x11, 0x22, 0x33, 0x44];
    let hash_list = HashList {
        version: b"new_version".to_vec(),
        sha256_checksum: sha256_of(&expected_data),
        compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
            RiceDeltaEncoded32Bit {
                first_value: 0x1122_3344,
                rice_parameter: 3,
                entries_count: 0,
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    let updated_store = fixture
        .run_apply_update_test(&mut store, Box::new(hash_list))
        .expect("the update succeeds");

    // The updated store reports its information.
    let mut updated_store_info = StoreInfo::default();
    SbStore::collect_store_info(&updated_store, &mut updated_store_info);
    assert_eq!(Some("V5StoreTest"), updated_store_info.file_name.as_deref());
    assert!(updated_store_info
        .file_size_bytes
        .is_some_and(|size| size > 0));
    assert_eq!(
        Some("kSuccess"),
        updated_store_info.v5_update_status.as_deref()
    );
    assert_eq!(Some("new_version"), updated_store_info.state.as_deref());
    assert!(updated_store_info.last_apply_update_time_millis.is_some());
    assert_eq!(Some(2), updated_store_info.checks_attempted);
}

#[test]
fn test_record_and_return_file_size() {
    let fixture = V5StoreTest::new();

    // A generic store name, which has no linear histogram.
    let store = fixture
        .store_at(&fixture.store_path, 4, true, false)
        .with_old_file_size(102_400);
    let size = store.record_and_return_file_size("SafeBrowsing.V5Database.Size");
    assert_eq!(102_400, size);
    expect_unique_sample("SafeBrowsing.V5Database.Size.V5StoreTest", 100);
    expect_total_count("SafeBrowsing.V5Database.SizeLinear.V5StoreTest", 0);
}

#[test]
fn test_record_and_return_file_size_url_soceng() {
    let fixture = V5StoreTest::new();
    let soceng_path = fixture.dir().join("UrlSoceng_v5.store");
    let store = fixture
        .store_at(&soceng_path, 4, true, false)
        .with_old_file_size(2_097_152);
    let size = store.record_and_return_file_size("SafeBrowsing.V5Database.Size");
    assert_eq!(2_097_152, size);
    expect_unique_sample("SafeBrowsing.V5Database.Size.UrlSoceng_v5", 2048);
    expect_unique_sample("SafeBrowsing.V5Database.SizeLinear.UrlSoceng_v5", 2);
}

#[test]
fn test_record_and_return_file_size_chrome_ext_malware() {
    let fixture = V5StoreTest::new();
    let malware_path = fixture.dir().join("ChromeExtMalware_v5.store");
    let store = fixture
        .store_at(&malware_path, 4, true, false)
        .with_old_file_size(512_000);
    let size = store.record_and_return_file_size("SafeBrowsing.V5Database.Size");
    assert_eq!(512_000, size);
    expect_unique_sample("SafeBrowsing.V5Database.Size.ChromeExtMalware_v5", 500);
    expect_unique_sample("SafeBrowsing.V5Database.SizeLinear.ChromeExtMalware_v5", 5);
}
