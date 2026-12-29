// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the incremental vacuum tests of
//! `net/disk_cache/sql/sql_persistent_store_unittest.cc`
//! (`SqlPersistentStoreIncrementalVacuumTest`). The fixture's `SetUp` turns
//! on the incremental vacuum with a page count of 10. The WAL parameter is
//! not modeled, so each test runs once.
//!
//! The C++ tests read `PRAGMA freelist_count` and `PRAGMA auto_vacuum` with a
//! separate connection. The fake gives the same numbers from its
//! [`MemoryDb`](super::MemoryDb) counters.

use super::eviction_shard::set_scenarios;
use super::*;
use components_prefs_s1::performance_scenarios::{InputScenario, LoadingScenario};

/// The features of the fixture's `SetUp`: a page count of 10.
fn vacuum_features() -> FeatureList {
    features_with(&[("SqlDiskCacheIncrementalVacuumPageCount", "10")])
}

/// `CreateStore()` and `Init()` of the fixture, on the database `db`.
fn vacuum_store(db: &MemoryDbHandle, clock: &SharedClock) -> Rc<SqlPersistentStore> {
    let store = make_store_with_clock(
        std::slice::from_ref(db),
        DEFAULT_MAX_BYTES,
        vacuum_features(),
        Histograms::default(),
        clock.clone(),
    );
    assert_eq!(init(&store), Error::Ok);
    store
}

/// `PRAGMA freelist_count` of the fake database.
fn freelist_count(db: &MemoryDbHandle) -> i64 {
    db.borrow().freelist_pages
}

/// `CreateFreelistPagesAndGetCount()` of the fixture: writes ten entries of
/// 10 KiB, deletes all of them, and returns the freelist count.
fn create_freelist_pages_and_get_count(db: &MemoryDbHandle, store: &SqlPersistentStore) -> i64 {
    for i in 0..10 {
        let key = make_key(&format!("key_{i}"));
        let res_id = create_entry_and_get_res_id(store, &key);
        let data = vec![b'a'; 10 * 1024];
        write_data_and_assert_success(store, &key, res_id, 0, 0, &data, false);
    }
    assert_eq!(sync_delete_all_entries(store), Error::Ok);
    freelist_count(db)
}

/// `MaybeRunIncrementalVacuum()` of the store, with the abort flag `abort`.
/// Returns the result that the test's future gets.
fn run_vacuum(store: &SqlPersistentStore, abort: bool) -> bool {
    let abort_flag = Arc::new(AtomicBool::new(abort));
    run_sync(|callback| store.maybe_run_incremental_vacuum(abort_flag, callback))
}

#[test]
fn enable_incremental_vacuum() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let db = new_db();
    let _store = vacuum_store(&db, &SharedClock::new());

    // PRAGMA auto_vacuum: 2 is INCREMENTAL.
    assert_eq!(db.borrow().auto_vacuum, 2);
}

#[test]
fn run_incremental_vacuum() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let db = new_db();
    let store = vacuum_store(&db, &SharedClock::new());

    let initial_freelist_count = create_freelist_pages_and_get_count(&db, &store);
    assert!(initial_freelist_count > 10);

    // Trigger incremental vacuum.
    assert!(run_vacuum(&store, false));

    // Verify freelist pages decreased to 0.
    assert_eq!(freelist_count(&db), 0);
}

#[test]
fn do_not_run_incremental_vacuum_when_active() {
    set_scenarios(LoadingScenario::VisiblePageLoading, InputScenario::NoInput);
    let db = new_db();
    let store = vacuum_store(&db, &SharedClock::new());

    let initial_freelist_count = create_freelist_pages_and_get_count(&db, &store);
    assert!(initial_freelist_count > 10);

    // The browser is not idle, so the vacuum does not run.
    assert!(!run_vacuum(&store, false));

    // Verify freelist pages did NOT decrease.
    assert_eq!(freelist_count(&db), initial_freelist_count);
}

#[test]
fn abort_incremental_vacuum() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let db = new_db();
    let store = vacuum_store(&db, &SharedClock::new());

    let initial_freelist_count = create_freelist_pages_and_get_count(&db, &store);
    assert!(initial_freelist_count > 10);

    // The abort flag is set, so the vacuum does not run.
    assert!(!run_vacuum(&store, true));

    // Verify freelist pages did NOT decrease.
    assert_eq!(freelist_count(&db), initial_freelist_count);
}

#[test]
fn run_incremental_vacuum_preserves_remaining_entries() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let db = new_db();
    let clock = SharedClock::new();
    let store = vacuum_store(&db, &clock);

    let start_time = clock.time_now();
    let mut keys = Vec::new();
    let mut res_ids = Vec::new();
    let mut datas = Vec::new();

    // 1. Insert 10 entries and write data, advancing clock by 1 minute each.
    for i in 0..10_u8 {
        let key = make_key(&format!("key_{i}"));
        let info = create_entry_now(&store, &clock, &key);
        let res_id = info.map(|info| info.res_id).unwrap_or_default();
        // Unique data for each entry ('a' to 'j').
        let data = vec![b'a' + i; 10 * 1024];
        write_data_and_assert_success(&store, &key, res_id, 0, 0, &data, false);
        keys.push(key);
        res_ids.push(res_id);
        datas.push(data);
        clock.advance(TimeDelta::from_minutes(1));
    }

    // 2. Delete middle entries (key_1 to key_8).
    // Range: [start_time + 30s, start_time + 8m + 30s)
    let initial_time = start_time + TimeDelta::from_secs(30);
    let end_time = start_time + TimeDelta::from_minutes(8) + TimeDelta::from_secs(30);
    assert_eq!(
        sync_delete_live_entries_between(&store, initial_time, end_time, Vec::new()),
        Error::Ok
    );

    // 3. Verify we have freelist pages.
    assert!(freelist_count(&db) > 10);

    // 4. Trigger incremental vacuum.
    assert!(run_vacuum(&store, false));

    // 5. Verify freelist pages decreased to 0.
    assert_eq!(freelist_count(&db), 0);

    // 6. Verify key_0 (first) and key_9 (last) are still readable and have
    // correct data.
    for i in [0_usize, 9] {
        let info = sync_open_entry(&store, &keys[i]);
        assert!(info.is_ok());
        let Ok(info) = info else {
            continue;
        };
        assert_eq!(info.res_id, res_ids[i]);
        let body_end = i64::try_from(datas[i].len()).unwrap_or(0);
        assert_eq!(info.body_end, body_end);
        read_and_verify_data(
            &store,
            &keys[i],
            info.res_id,
            0,
            i32::try_from(datas[i].len()).unwrap_or(0),
            body_end,
            false,
            &datas[i],
        );
    }

    // 7. Verify middle entries (key_1 to key_8) are indeed deleted.
    for key in &keys[1..=8] {
        assert_eq!(sync_open_entry(&store, key).err(), Some(Error::NotFound));
    }
}
