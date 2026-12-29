// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The eviction tests of `sql_persistent_store_unittest.cc`, on the
//! [`MemoryShard`] whose eviction is in `eviction_shard`.

use super::eviction_shard::{set_scenarios, EvictionSettings};
use super::*;
use chromium_base::time::TimeDelta;
use components_prefs_s1::performance_scenarios::{InputScenario, LoadingScenario};
use net_base_s3::features::SIMPLE_CACHE_PRIORITIZED_CACHING;
use net_disk_cache_s1::memory_entry_data_hints::HINT_HIGH_PRIORITY;

/// `kMaxBytes` of the tests in the fixture's default store, and the
/// watermarks that a `max_bytes` gives.
fn high_watermark(max_bytes: i64) -> i64 {
    max_bytes * i64::from(SQL_BACKEND_EVICTION_HIGH_WATER_MARK_PERMILLE) / 1000
}

fn low_watermark(max_bytes: i64) -> i64 {
    max_bytes * i64::from(SQL_BACKEND_EVICTION_LOW_WATER_MARK_PERMILLE) / 1000
}

/// The features of a test: the backend experiment with `params`, and
/// `kSimpleCachePrioritizedCaching` when `prioritized` is set.
fn eviction_features(params: &[(&str, &str)], prioritized: bool) -> FeatureList {
    let mut features = features_with(params);
    if prioritized {
        features.set_enabled(&SIMPLE_CACHE_PRIORITIZED_CACHING, true);
    }
    features
}

/// `CreateStore(max_bytes)` and `Init()` of the fixture, with one shard.
fn eviction_store(
    max_bytes: i64,
    features: FeatureList,
) -> (MemoryDbHandle, SharedClock, Rc<SqlPersistentStore>) {
    let db = new_db();
    let clock = SharedClock::new();
    let store = make_store_with_clock(
        std::slice::from_ref(&db),
        max_bytes,
        features,
        Histograms::default(),
        clock.clone(),
    );
    assert_eq!(init(&store), Error::Ok);
    (db, clock, store)
}

/// [`eviction_store`] whose shard defers its callbacks. The test keeps the
/// [`PendingHandle`] to run them.
pub(super) fn deferring_eviction_store(
    max_bytes: i64,
) -> (
    MemoryDbHandle,
    SharedClock,
    Rc<SqlPersistentStore>,
    PendingHandle,
) {
    let db = new_db();
    let clock = SharedClock::new();
    let features = features_with(&[]);
    let shard = MemoryShard::new(
        db.clone(),
        Histograms::default(),
        SQL_DISK_CACHE_LOAD_INDEX_ON_INIT.get(&features),
        SqlPersistentStoreShardId(0),
        EvictionSettings::from_features(&features),
        Arc::new(clock.clone()),
    );
    let pending = shard.pending_handle();
    let store = SqlPersistentStore::new(
        features,
        Histograms::default(),
        Arc::new(clock.clone()),
        max_bytes,
        vec![Arc::new(InlineRunner) as Arc<dyn ShardTaskRunner>],
        vec![Box::new(shard) as Box<dyn BackendShard>],
        None,
        Box::new(NoAsyncTaskManager),
    );
    assert_eq!(init(&store), Error::Ok);
    (db, clock, store, pending)
}

/// `StartEviction(excluded_list, is_idle_time_eviction)` of the fixture.
fn sync_start_eviction(
    store: &SqlPersistentStore,
    excluded: Vec<ResIdAndShardId>,
    is_idle_time_eviction: bool,
) -> Error {
    run_sync(|callback| {
        store.start_eviction(
            excluded,
            is_idle_time_eviction,
            Arc::new(AtomicBool::new(false)),
            callback,
        )
    })
}

/// `CreateEntry(key)` of the fixture, which fails the test if it fails.
fn create_entry_at_now(
    store: &SqlPersistentStore,
    clock: &SharedClock,
    key: &CacheEntryKey,
) -> EntryInfo {
    create_entry_now(store, clock, key).expect("CreateEntry succeeds")
}

/// Adds entries named `key<i>` until the size is above `watermark`, and
/// returns their keys. `advance` moves the clock after each entry.
fn fill_above_watermark(
    store: &SqlPersistentStore,
    clock: &SharedClock,
    watermark: i64,
    advance: Option<TimeDelta>,
) -> Vec<CacheEntryKey> {
    let mut keys = Vec::new();
    let mut i = 0;
    while store.get_size_of_all_entries() <= watermark {
        let key = make_key(&format!("key{i}"));
        i += 1;
        create_entry_at_now(store, clock, &key);
        keys.push(key);
        if let Some(delta) = advance {
            clock.advance(delta);
        }
    }
    keys
}

#[test]
fn should_start_eviction_returns_true_when_size_exceeds_high_watermark() {
    // Use a small max_bytes to make it easy to cross the high watermark.
    let max_bytes = 10000;
    let watermark = high_watermark(max_bytes);
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // Add entries until the size is just over the high watermark.
    let mut i = 0;
    while store.get_size_of_all_entries() <= watermark {
        let key = make_key(&format!("key{i}"));
        i += 1;
        create_entry_at_now(&store, &clock, &key);
        // Before the size exceeds the watermark, eviction is not needed.
        if store.get_size_of_all_entries() <= watermark {
            assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);
        }
    }

    // The last CreateEntry() pushed the size over the high watermark.
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);
}

#[test]
fn start_eviction_reduces_size_to_low_watermark() {
    let max_bytes = 10000;
    let high = high_watermark(max_bytes);
    let low = low_watermark(max_bytes);

    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));
    // Load the in memory index to make GetIndexStateForHash() work.
    assert!(sync_load_in_memory_index(&store));

    // Add entries until size > high watermark.
    let keys = fill_above_watermark(
        &store,
        &clock,
        high,
        Some(TimeDelta::from_secs(1)), // To distinguish last_used
    );

    let size_before_eviction = store.get_size_of_all_entries();
    let count_before_eviction = store.get_entry_count();
    assert!(size_before_eviction > high);
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // Start eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);

    // After eviction, size should be <= low watermark.
    let size_after_eviction = store.get_size_of_all_entries();
    let count_after_eviction = store.get_entry_count();
    assert!(size_after_eviction <= low);
    assert!(count_after_eviction < count_before_eviction);

    // Verify oldest entries are gone.
    let evicted_count = (count_before_eviction - count_after_eviction) as usize;
    for key in keys.iter().take(evicted_count) {
        assert_eq!(
            store.get_index_state_for_hash(key.hash()),
            IndexState::HashNotFound
        );
        assert_eq!(sync_open_entry(&store, key).err(), Some(Error::NotFound));
    }

    // Verify newest entries are still there.
    for key in keys.iter().skip(evicted_count) {
        assert_eq!(
            store.get_index_state_for_hash(key.hash()),
            IndexState::HashFound
        );
        assert!(sync_open_entry(&store, key).is_ok());
    }

    assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);
}

#[test]
fn start_eviction_with_consolidated_in_memory_index_does_not_corrupt_size() {
    let features = eviction_features(
        &[
            ("SqlDiskCacheSizeAndPriorityAwareEviction", "true"),
            ("SqlDiskCacheConsolidatedInMemoryIndex", "true"),
        ],
        true,
    );
    let max_bytes = 10000;
    let db = new_db();
    let clock = SharedClock::new();
    let store = make_store_with_clock(
        std::slice::from_ref(&db),
        max_bytes,
        features,
        Histograms::default(),
        clock.clone(),
    );
    assert_eq!(init(&store), Error::Ok);
    store.enable_strict_corruption_check_for_testing();
    assert!(sync_load_in_memory_index(&store));

    // Using a payload size that is slightly over a 256-byte boundary. The
    // consolidated in-memory index rounds payload sizes up to 256-byte chunks.
    // 257 will be rounded up to 512 in the index.
    let payload_size = 257;

    let base_time = clock.time_now();
    // Repeatedly add entries and trigger eviction. This will cause the rounding
    // errors.
    for i in 0..40 {
        let key = make_key(&format!("key{i}"));
        let res_id = create_entry_at_now(&store, &clock, &key).res_id;
        fill_data_in_range(&store, &key, res_id, 0, 0, payload_size, b'a');
        clock.advance(TimeDelta::from_secs(60));
        assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);
    }

    // Ensure that the tracked total size has not become negative.
    assert!(store.get_size_of_all_entries() >= 0);

    // Delete all remaining entries. If the total size was inconsistent (e.g. too
    // small due to over-decrementing during eviction), this will likely cause
    // the total size to become negative, triggering a corruption detection.
    assert_eq!(
        sync_delete_live_entries_between(&store, base_time, clock.time_now(), Vec::new()),
        Error::Ok
    );
    assert_eq!(store.get_size_of_all_entries(), 0);
}

#[test]
fn start_eviction_excludes_given_keys() {
    let max_bytes = 10000;
    let high = high_watermark(max_bytes);
    let low = low_watermark(max_bytes);

    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    // Add entries until size > high watermark.
    let mut first_res_id = None;
    let mut keys = Vec::new();
    let mut i = 0;
    while store.get_size_of_all_entries() <= high {
        let key = make_key(&format!("key{i}"));
        i += 1;
        let info = create_entry_at_now(&store, &clock, &key);
        if first_res_id.is_none() {
            first_res_id = Some(info.res_id);
        }
        keys.push(key);
        clock.advance(TimeDelta::from_secs(1)); // To distinguish last_used
    }

    let size_before_eviction = store.get_size_of_all_entries();
    let count_before_eviction = store.get_entry_count();
    assert!(size_before_eviction > high);
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // Exclude the oldest entry.
    let excluded = vec![ResIdAndShardId::new(
        first_res_id.expect("an entry was created"),
        store.get_shard_id_for_hash(make_key("key0").hash()),
    )];

    // Start eviction.
    assert_eq!(sync_start_eviction(&store, excluded, false), Error::Ok);

    // After eviction, size should be <= low watermark.
    let size_after_eviction = store.get_size_of_all_entries();
    let count_after_eviction = store.get_entry_count();
    assert!(size_after_eviction <= low);
    assert!(count_after_eviction < count_before_eviction);

    // Verify the excluded entry is still there.
    assert!(sync_open_entry(&store, &keys[0]).is_ok());

    // Verify some other old entries are gone.
    // The number of evicted entries will be different now.
    let evicted_count = (count_before_eviction - count_after_eviction) as usize;
    // keys[0] was not evicted. So keys[1]...keys[evicted_count] should be
    // evicted.
    for key in keys.iter().skip(1).take(evicted_count) {
        assert_eq!(sync_open_entry(&store, key).err(), Some(Error::NotFound));
    }

    assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);
}

#[test]
fn should_start_eviction_returns_false_while_in_progress() {
    let max_bytes = 10000;
    let (_db, clock, store, pending) = deferring_eviction_store(max_bytes);
    fill_above_watermark(&store, &clock, high_watermark(max_bytes), None);
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // The shard queues the callbacks, so the eviction is in progress until
    // they run.
    set_defer(&pending, true);
    let slot = Rc::new(RefCell::new(None));
    let slot_for_callback = slot.clone();
    store.start_eviction(
        Vec::new(),
        false,
        Arc::new(AtomicBool::new(false)),
        Box::new(move |error| *slot_for_callback.borrow_mut() = Some(error)),
    );

    // While eviction is in progress, ShouldStartEviction should return false.
    assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // Let eviction finish.
    set_defer(&pending, false);
    flush_pending(&pending);
    assert_eq!(*slot.borrow(), Some(Error::Ok));

    // After eviction, size is below watermark, so it should still be false.
    assert_ne!(store.get_eviction_urgency(), EvictionUrgency::Needed);
}

/// The idle-time watermark of `max_bytes`.
fn idle_time_high_watermark(max_bytes: i64) -> i64 {
    max_bytes * i64::from(SQL_BACKEND_IDLE_TIME_EVICTION_HIGH_WATER_MARK_PERMILLE) / 1000
}

/// `PopulateCache()` of the fixture: `num_entries` entries of `entry_size`
/// bytes, with the last-used times spaced by one millisecond. Returns the
/// resource IDs.
fn populate_cache(
    store: &SqlPersistentStore,
    clock: &SharedClock,
    num_entries: usize,
    entry_size: usize,
) -> Vec<ResId> {
    let mut res_ids = Vec::new();
    for i in 0..num_entries {
        let key = make_key(&format!("key_{i}"));
        let res_id = create_entry_at_now(store, clock, &key).res_id;
        res_ids.push(res_id);
        let data = vec![b'a'; entry_size];
        write_data_and_assert_success(store, &key, res_id, 0, 0, &data, false);
        let last_used = clock.time_now() + TimeDelta::from_millis(i as i64);
        assert_eq!(
            sync_update_entry_last_used_by_key(store, &key, last_used),
            Error::Ok
        );
    }
    res_ids
}

/// `FindNextEntryToEvict()` of the fixture: the first of `key_0` to
/// `key_<num_entries - 1>` that still exists, and its index.
fn find_next_entry_to_evict(
    store: &SqlPersistentStore,
    num_entries: usize,
) -> (CacheEntryKey, usize) {
    for i in 0..num_entries {
        let key = make_key(&format!("key_{i}"));
        if sync_open_entry(store, &key).is_ok() {
            return (key, i);
        }
    }
    panic!("no entry is left to evict");
}

/// A store with `num_shards` shards, each on its own fake database, and the
/// clock that the test moves.
fn eviction_store_with_shards(
    num_shards: usize,
    max_bytes: i64,
    features: FeatureList,
) -> (Vec<MemoryDbHandle>, SharedClock, Rc<SqlPersistentStore>) {
    let dbs: Vec<MemoryDbHandle> = (0..num_shards).map(|_| new_db()).collect();
    let clock = SharedClock::new();
    let store = make_store_with_clock(
        &dbs,
        max_bytes,
        features,
        Histograms::default(),
        clock.clone(),
    );
    assert_eq!(init(&store), Error::Ok);
    (dbs, clock, store)
}

/// `StartAndPauseEviction()` of the fixture. The C++ hook blocks the eviction
/// until the test sets the abort flag, so the fake sets the flag at the first
/// target. The eviction then stops once the mandatory size is removed.
fn start_and_pause_eviction(store: &SqlPersistentStore) -> Error {
    let abort = Arc::new(AtomicBool::new(false));
    let paused = Rc::new(Cell::new(false));
    let abort_for_hook = abort.clone();
    store.set_eviction_hook_for_testing(Rc::new(move || {
        if !paused.replace(true) {
            abort_for_hook.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }));
    let error = run_sync(|callback| store.start_eviction(Vec::new(), false, abort, callback));
    assert!(store.has_pending_eviction());
    store.set_eviction_hook_for_testing(Rc::new(|| {}));
    error
}

#[test]
fn idle_time_eviction() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 10000;
    let idle_high = idle_time_high_watermark(max_bytes);
    let low = low_watermark(max_bytes);

    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));
    store.enable_strict_corruption_check_for_testing();

    // Add entries to trigger idle time eviction.
    fill_above_watermark(&store, &clock, idle_high, None);
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::IdleTime);

    // Set the state to non-idle.
    set_scenarios(LoadingScenario::VisiblePageLoading, InputScenario::NoInput);

    // Idle time eviction should be aborted.
    // Therefore, it has not been deleted down to the low water mark.
    assert_eq!(sync_start_eviction(&store, Vec::new(), true), Error::Ok);
    assert!(store.get_size_of_all_entries() > low);

    // Set the state to idle.
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);

    // Start idle time eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), true), Error::Ok);

    // Eviction should have run and reduced the size.
    assert!(store.get_size_of_all_entries() <= low);
}

#[test]
fn idle_time_eviction_aborts_during_eviction() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100000;
    let idle_high = idle_time_high_watermark(max_bytes);

    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));
    store.enable_strict_corruption_check_for_testing();

    // Add entries to trigger idle time eviction.
    fill_above_watermark(&store, &clock, idle_high, None);
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::IdleTime);

    // Set the state to idle.
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);

    // Set hook to simulate user activity during eviction.
    store.set_eviction_hook_for_testing(Rc::new(|| {
        set_scenarios(LoadingScenario::VisiblePageLoading, InputScenario::NoInput);
    }));

    // Start idle time eviction. It should start, but abort mid-way.
    assert_eq!(sync_start_eviction(&store, Vec::new(), true), Error::Ok);

    // Eviction should have run partially, so size reduced, but likely not fully
    // to low watermark if it aborted early.
    assert!(store.get_size_of_all_entries() <= idle_high);
    assert!(store.get_size_of_all_entries() > low_watermark(max_bytes));
}

#[test]
fn eviction_pauses_on_abort_flag_set() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    // Fill with enough data to trigger the mandatory eviction.
    let entry_size = 1024;
    let num_entries = 100;
    populate_cache(&store, &clock, num_entries, entry_size);

    // Start eviction, pause it halfway.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // Eviction should happen until the total size is less than the high water
    // mark.
    assert!(store.get_size_of_all_entries() <= high_watermark(max_bytes));
    // Eviction is paused when the total size becomes less than the high water
    // mark, so it does not decrease to the low water mark.
    assert!(store.get_size_of_all_entries() >= low_watermark(max_bytes));

    // Resume eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);
    assert!(!store.has_pending_eviction());

    // Eviction is executed until the total size becomes smaller than the low
    // water mark.
    assert!(store.get_size_of_all_entries() <= low_watermark(max_bytes));
}

#[test]
fn resume_eviction_can_be_paused() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    // Fill with enough data to have a gap between mandatory and target.
    populate_cache(&store, &clock, 100, 1024);

    // 1. Start eviction, pause it halfway.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // 2. Resume eviction, but pause it AGAIN.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);
    // Should still have pending eviction.
    assert!(store.has_pending_eviction());

    // 3. Finally finish it.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);
    assert!(!store.has_pending_eviction());
}

#[test]
fn resume_eviction_respects_excluded_res_ids() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    let entry_size = 1024;
    let num_entries = 100;
    let res_ids = populate_cache(&store, &clock, num_entries, entry_size);

    // Start eviction, pause it halfway.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // Find the next entry to be evicted.
    let (existing_entry_key, existing_entry_index) = find_next_entry_to_evict(&store, num_entries);
    let excluded_id = ResIdAndShardId::new(
        res_ids[existing_entry_index],
        store.get_shard_id_for_hash(existing_entry_key.hash()),
    );

    // Resume eviction with exclusion.
    assert_eq!(
        sync_start_eviction(&store, vec![excluded_id], false),
        Error::Ok
    );

    // The excluded entry should still exist.
    assert!(sync_open_entry(&store, &existing_entry_key).is_ok());

    // Another entry should be gone.
    let evicted_key = make_key(&format!("key_{}", existing_entry_index + 1));
    assert_eq!(
        sync_open_entry(&store, &evicted_key).err(),
        Some(Error::NotFound)
    );
}

#[test]
fn resume_eviction_handles_modified_entry_size() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    let entry_size = 1024;
    let num_entries = 100;
    let res_ids = populate_cache(&store, &clock, num_entries, entry_size);

    // Setup pause.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // Find the next entry to be evicted.
    let (existing_entry_key, existing_entry_index) = find_next_entry_to_evict(&store, num_entries);

    // Modify the existing_entry_key entry by appending data.
    let res_id = res_ids[existing_entry_index];
    let append_size = 5000;
    let data = vec![b'b'; append_size];
    assert_eq!(
        sync_write_entry_data(
            &store,
            &existing_entry_key,
            res_id,
            entry_size as i64,
            0,
            &data,
            false
        ),
        Error::Ok
    );

    // Resume eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);

    // Verify `existing_entry_key` is evicted.
    assert_eq!(
        sync_open_entry(&store, &existing_entry_key).err(),
        Some(Error::NotFound)
    );

    // Verify total size is correct (should be below low watermark).
    // The fact that key_0 was larger than expected should simply mean we freed
    // more space.
    assert!(store.get_size_of_all_entries() <= low_watermark(max_bytes));
}

#[test]
fn resume_eviction_database_error() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    // Fill up.
    populate_cache(&store, &clock, 100, 1024);

    // Setup pause.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // Simulate DB failure.
    store.set_simulate_db_failure_for_testing(true);

    // Resume eviction, should fail.
    assert_eq!(
        sync_start_eviction(&store, Vec::new(), false),
        Error::FailedForTesting
    );
}

#[test]
fn resume_pending_eviction_internal_not_found() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    let num_entries = 100;
    populate_cache(&store, &clock, num_entries, 1024);

    // Setup pause.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // Manually delete an entry that is likely to be next in eviction.
    let (existing_key, _) = find_next_entry_to_evict(&store, num_entries);
    assert_eq!(sync_delete_live_entry(&store, &existing_key), Error::Ok);

    // Resume eviction should succeed even if an entry is not found.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);
    assert!(!store.has_pending_eviction());
}

// Regression test for crbug.com/488877236.
#[test]
fn resume_pending_eviction_doomed_entry() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    let num_entries = 100;
    let res_ids = populate_cache(&store, &clock, num_entries, 1024);

    // Setup pause.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // Doom an entry that is likely to be next in eviction.
    let (existing_key, index) = find_next_entry_to_evict(&store, num_entries);
    assert_eq!(
        sync_doom_entry(&store, &existing_key, res_ids[index]),
        Error::Ok
    );

    // Resume eviction. This would have previously triggered the DCHECK failure
    // because the entry count was double-decremented.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);
    assert!(!store.has_pending_eviction());
}

#[test]
fn resume_eviction_with_multiple_shards_biased_to_shard_zero() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_dbs, clock, store) = eviction_store_with_shards(2, max_bytes, features_with(&[]));

    // Fill up using keys only for Shard 0.
    let entry_size = 1024;
    let num_entries = 100;
    for i in 0..num_entries {
        let mut key_str = format!("key_{i}");
        let mut key = make_key(&key_str);
        while store.get_shard_id_for_hash(key.hash()).value() != 0 {
            key_str.push_str("_retry");
            key = make_key(&key_str);
        }
        let res_id = create_entry_at_now(&store, &clock, &key).res_id;
        let data = vec![b'a'; entry_size];
        write_data_and_assert_success(&store, &key, res_id, 0, 0, &data, false);
        let last_used = clock.time_now() + TimeDelta::from_millis(i as i64);
        assert_eq!(
            sync_update_entry_last_used_by_key(&store, &key, last_used),
            Error::Ok
        );
    }

    // Setup pause.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // Resume eviction should succeed.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);
    assert!(!store.has_pending_eviction());
}

#[test]
fn resume_eviction_with_multiple_shards() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_dbs, clock, store) = eviction_store_with_shards(2, max_bytes, features_with(&[]));

    // Fill up normally (should distribute across shards).
    populate_cache(&store, &clock, 100, 1024);

    // Setup pause.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // Resume eviction should succeed.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);
    assert!(!store.has_pending_eviction());
}

#[test]
fn idle_time_resume_eviction_aborts_during_eviction() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    // Fill with enough data to trigger the mandatory eviction.
    populate_cache(&store, &clock, 100, 1024);

    // 1. Start normal eviction and pause it.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // 2. Resume eviction as IDLE time eviction.
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);

    // Set hook to simulate activity.
    store.set_eviction_hook_for_testing(Rc::new(|| {
        set_scenarios(LoadingScenario::VisiblePageLoading, InputScenario::NoInput);
    }));

    // Resume eviction should return kOk (aborted).
    assert_eq!(sync_start_eviction(&store, Vec::new(), true), Error::Ok);

    // Since it aborted, we still have pending eviction.
    assert!(store.has_pending_eviction());

    // Resume a non-idle time eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);

    // All pending evictions are completed.
    assert!(!store.has_pending_eviction());
    assert!(store.get_size_of_all_entries() <= low_watermark(max_bytes));
}

#[test]
fn resume_eviction_sync_finish_on_abort_flag_set() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100000;
    let high = high_watermark(max_bytes);
    let (_db, clock, store) = eviction_store(max_bytes, features_with(&[]));

    // Add entries until just beyond the high water mark.
    let keys = fill_above_watermark(&store, &clock, high, None);
    assert_eq!(store.get_entry_count(), keys.len() as i32);

    // Setup pause.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);

    // StartAndPauseEviction() definitely deletes one entry, so the total size
    // becomes less than (or equal to) the high water mark.
    assert!(store.get_size_of_all_entries() <= high);
    assert_eq!(store.get_entry_count(), keys.len() as i32 - 1);

    // If the abort flag is true and the total size is less than (or equal to)
    // the high water mark, the resume eviction process synchronously returns OK.
    let error = run_sync(|callback| {
        store.start_eviction(Vec::new(), false, Arc::new(AtomicBool::new(true)), callback)
    });
    assert_eq!(error, Error::Ok);
}

/// The error that a callback from [`error_slot`] has stored, if it has run.
pub(super) type ErrorSlot = Rc<RefCell<Option<Error>>>;

/// A callback that stores its error, for a test that runs callbacks later.
pub(super) fn error_slot() -> (ErrorSlot, Box<dyn FnOnce(Error)>) {
    let slot = Rc::new(RefCell::new(None));
    let slot_for_callback = slot.clone();
    (
        slot,
        Box::new(move |error| *slot_for_callback.borrow_mut() = Some(error)),
    )
}

#[test]
fn in_memory_index_during_resume_pending_eviction() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 100 * 1024;
    let (_db, clock, store, pending) = deferring_eviction_store(max_bytes);

    let num_entries = 100;
    let res_ids = populate_cache(&store, &clock, num_entries, 1024);

    // Start eviction and pause it halfway so `HasPendingEviction()` becomes true
    // and the in-memory index is loaded and returned to the shard.
    assert_eq!(start_and_pause_eviction(&store), Error::Ok);
    assert!(store.has_pending_eviction());

    // Use the two newest entries, which will not be evicted.
    let hint_key = make_key(&format!("key_{}", num_entries - 1));
    let hint_res_id = res_ids[num_entries - 1];
    let doom_key = make_key(&format!("key_{}", num_entries - 2));
    let doom_res_id = res_ids[num_entries - 2];
    store.set_in_memory_entry_data_hints(
        hint_key.hash(),
        hint_res_id,
        MemoryEntryDataHints(HINT_HIGH_PRIORITY),
    );
    assert_eq!(
        store.get_index_state_for_hash(hint_key.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_in_memory_entry_data_hints(hint_key.hash()),
        Some(MemoryEntryDataHints(HINT_HIGH_PRIORITY))
    );
    assert_eq!(
        store.get_index_state_for_hash(doom_key.hash()),
        IndexState::HashFound
    );

    // Resume pending eviction asynchronously. This moves `index_` from
    // `BackendShard` to the background work.
    set_defer(&pending, true);
    let (eviction_result, eviction_callback) = error_slot();
    store.start_eviction(
        Vec::new(),
        false,
        Arc::new(AtomicBool::new(false)),
        eviction_callback,
    );

    // While the resume is running, the index is not visible, so its hints
    // are not either.
    assert_eq!(
        store.get_index_state_for_hash(hint_key.hash()),
        IndexState::NotReady
    );
    assert_eq!(store.get_in_memory_entry_data_hints(hint_key.hash()), None);

    // Dooming an entry while the resume is running must record it, and remove
    // it once the index returns.
    let (doom_result, doom_callback) = error_slot();
    store.doom_entry(&doom_key, doom_res_id, false, doom_callback);

    set_defer(&pending, false);
    flush_pending(&pending);
    assert_eq!(*eviction_result.borrow(), Some(Error::Ok));
    assert_eq!(*doom_result.borrow(), Some(Error::Ok));
    assert!(!store.has_pending_eviction());

    // After eviction completes, the index is visible again: `hint_key` keeps
    // its hints, and `doom_key` has been removed from the index.
    assert_eq!(
        store.get_index_state_for_hash(hint_key.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_in_memory_entry_data_hints(hint_key.hash()),
        Some(MemoryEntryDataHints(HINT_HIGH_PRIORITY))
    );
    assert_eq!(
        store.get_index_state_for_hash(doom_key.hash()),
        IndexState::HashNotFound
    );
}

#[test]
fn doom_entry_db_failure_eviction_race() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 10000;
    let high = high_watermark(max_bytes);
    let (_db, clock, store, pending) = deferring_eviction_store(max_bytes);

    // Load the in-memory index, which is necessary for the index recovery
    // mechanism.
    assert!(sync_load_in_memory_index(&store));

    let key = make_key("my-key");
    let res_id = create_entry_at_now(&store, &clock, &key).res_id;

    // Fill data to exceed the high watermark (9500 for 10000 max).
    fill_data_in_range(&store, &key, res_id, 0, 0, 9600, b'a');
    assert!(store.get_size_of_all_entries() > high);

    // The entry should be in the index.
    assert_eq!(
        store.get_index_state_for_hash(key.hash()),
        IndexState::HashFound
    );

    // Simulate a database failure.
    store.set_simulate_db_failure_for_testing(true);

    // Try to doom the entry, but don't wait for it to finish, and start an
    // eviction straight after it.
    set_defer(&pending, true);
    let (doom_result, doom_callback) = error_slot();
    store.doom_entry(&key, res_id, false, doom_callback);
    let (eviction_result, eviction_callback) = error_slot();
    store.start_eviction(
        Vec::new(),
        false,
        Arc::new(AtomicBool::new(false)),
        eviction_callback,
    );

    // Wait for both to finish.
    set_defer(&pending, false);
    flush_pending(&pending);
    assert_eq!(*doom_result.borrow(), Some(Error::FailedForTesting));
    assert_eq!(*eviction_result.borrow(), Some(Error::FailedForTesting));

    // Disable the failure simulation to ensure a successful cleanup.
    store.set_simulate_db_failure_for_testing(false);
}

#[test]
fn doomed_entry_during_eviction_removed_from_index_after_return() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 10000;
    let high = high_watermark(max_bytes);
    let (_db, clock, store, pending) = deferring_eviction_store(max_bytes);
    assert!(sync_load_in_memory_index(&store));

    let key1 = make_key("key1");
    let res_id1 = create_entry_at_now(&store, &clock, &key1).res_id;
    let key2 = make_key("key2");
    let res_id2 = create_entry_at_now(&store, &clock, &key2).res_id;

    // Fill data for key2 to exceed the high watermark.
    fill_data_in_range(&store, &key2, res_id2, 0, 0, 9600, b'a');
    assert!(store.get_size_of_all_entries() > high);

    // Trigger eviction. This moves the index to the work.
    // We exclude res_id1 to ensure it's not doomed by the eviction itself.
    let excluded = vec![ResIdAndShardId::new(res_id1, SqlPersistentStoreShardId(0))];
    set_defer(&pending, true);
    let (eviction_result, eviction_callback) = error_slot();
    store.start_eviction(
        excluded,
        false,
        Arc::new(AtomicBool::new(false)),
        eviction_callback,
    );

    // At this point, the index should be missing from the store.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::NotReady
    );

    // Doom key1 while the index is in the work.
    let (doom_result, doom_callback) = error_slot();
    store.doom_entry(&key1, res_id1, false, doom_callback);

    // Wait for eviction and doom to complete.
    set_defer(&pending, false);
    flush_pending(&pending);
    assert_eq!(*eviction_result.borrow(), Some(Error::Ok));
    assert_eq!(*doom_result.borrow(), Some(Error::Ok));

    // The index should be back, and key1 should be missing.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashNotFound
    );
}

#[test]
fn start_eviction_evicts_larger_entries_first() {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 10000;
    let high = high_watermark(max_bytes);
    let low = low_watermark(max_bytes);
    let (_db, clock, store) = eviction_store(
        max_bytes,
        features_with(&[("SqlDiskCacheSizeAndPriorityAwareEviction", "true")]),
    );

    // Add 9 entries of 600 bytes body.
    // Each entry size = 600 + 300 (overhead) + 4 (key size "keyN") = 904.
    // Total size = 8136.
    let mut keys = Vec::new();
    for i in 0..9 {
        let key = make_key(&format!("key{i}"));
        keys.push(key.clone());
        let res_id = create_entry_at_now(&store, &clock, &key).res_id;
        fill_data_in_range(&store, &key, res_id, 0, 0, 600, b'a');
    }

    // Add 1 entry of 1200 bytes body.
    // Entry size = 1200 + 300 + 9 (key size "large_key") = 1509.
    // Total size = 8136 + 1509 = 9645 (> 9500).
    let large_key = make_key("large_key");
    let large_res_id = create_entry_at_now(&store, &clock, &large_key).res_id;
    fill_data_in_range(&store, &large_key, large_res_id, 0, 0, 1200, b'b');

    // Set all entries to the same last_used time.
    let now = clock.time_now();
    for key in &keys {
        assert_eq!(
            sync_update_entry_last_used_by_key(&store, key, now),
            Error::Ok
        );
    }
    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &large_key, now),
        Error::Ok
    );

    // Advance clock so time_since_last_used > 0.
    clock.advance(TimeDelta::from_secs(10));
    assert!(store.get_size_of_all_entries() > high);
    assert_eq!(store.get_eviction_urgency(), EvictionUrgency::Needed);

    // Start eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);

    // After eviction, size should be <= low watermark (9000).
    // Target to remove = 9645 - 9000 = 645.
    // Evicting the 1509-byte entry should be enough.
    assert!(store.get_size_of_all_entries() <= low);
    assert_eq!(store.get_entry_count(), 9);

    // Verify the larger entry is gone.
    assert_eq!(
        sync_open_entry(&store, &large_key).err(),
        Some(Error::NotFound)
    );

    // Verify smaller entries are still there.
    for key in &keys {
        assert!(sync_open_entry(&store, key).is_ok());
    }
}

/// `RunStartEvictionEvictsOlderEntriesFirstTest()` of the fixture.
fn run_start_eviction_evicts_older_entries_first(features: FeatureList) {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 10000;
    let high = high_watermark(max_bytes);
    let low = low_watermark(max_bytes);
    let (_db, clock, store) = eviction_store(max_bytes, features);

    // Add 10 entries of same size.
    // Each entry size = 650 + 300 + 4 = 954.
    // Total size = 9540 (> 9500).
    let mut keys = Vec::new();
    let now = clock.time_now();
    for i in 0..10 {
        let key = make_key(&format!("key{i}"));
        keys.push(key.clone());
        let res_id = create_entry_at_now(&store, &clock, &key).res_id;
        fill_data_in_range(&store, &key, res_id, 0, 0, 650, b'a');
        // Vary last_used: key0 is oldest, key9 is newest.
        assert_eq!(
            sync_update_entry_last_used_by_key(&store, &key, now + TimeDelta::from_secs(i)),
            Error::Ok
        );
    }

    // Advance clock.
    clock.advance(TimeDelta::from_secs(20));
    assert!(store.get_size_of_all_entries() > high);

    // Start eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);

    // Size should be <= 9000. Target to remove = 9540 - 9000 = 540.
    // 1 entry (954 bytes) should be evicted.
    assert!(store.get_size_of_all_entries() <= low);
    assert_eq!(store.get_entry_count(), 9);

    // Verify the oldest entry (key0) is gone.
    assert_eq!(
        sync_open_entry(&store, &keys[0]).err(),
        Some(Error::NotFound)
    );

    // Verify newest entries are still there.
    for key in keys.iter().skip(1) {
        assert!(sync_open_entry(&store, key).is_ok());
    }
}

#[test]
fn start_eviction_evicts_older_entries_first_size_and_priority_aware_eviction() {
    run_start_eviction_evicts_older_entries_first(features_with(&[(
        "SqlDiskCacheSizeAndPriorityAwareEviction",
        "true",
    )]));
}

#[test]
fn start_eviction_evicts_older_entries_first_least_recently_used_eviction() {
    run_start_eviction_evicts_older_entries_first(features_with(&[(
        "SqlDiskCacheSizeAndPriorityAwareEviction",
        "false",
    )]));
}

/// `UpdateEntryHeaderAndLastUsed()` of the fixture, with no head and no body.
fn update_entry_hints_and_last_used(
    store: &SqlPersistentStore,
    key: &CacheEntryKey,
    res_id: ResId,
    last_used: Time,
    hints: MemoryEntryDataHints,
) -> Error {
    let buffer = EntryWriteBuffer::new(None, 0, 0);
    match sync_write_entry_data_and_metadata(
        store,
        key,
        Some(res_id),
        None,
        buffer,
        last_used,
        Some(hints),
        None,
        0,
        false,
    ) {
        Ok(_) => Error::Ok,
        Err(error) => error,
    }
}

/// The body of the two tests that prioritize entries with a high priority hint.
fn run_start_eviction_prioritizes_high_priority_entries(load_index: bool, consolidated: bool) {
    set_scenarios(LoadingScenario::NoPageLoading, InputScenario::NoInput);
    let max_bytes = 10000;
    let high = high_watermark(max_bytes);
    let low = low_watermark(max_bytes);
    let mut params = vec![("SqlDiskCacheSizeAndPriorityAwareEviction", "true")];
    if consolidated {
        params.push(("SqlDiskCacheConsolidatedInMemoryIndex", "true"));
    }
    let (_db, clock, store) = eviction_store(max_bytes, eviction_features(&params, true));
    if load_index {
        assert!(sync_load_in_memory_index(&store));
    }

    // Add 9 low priority entries.
    // Each entry size = 650 + 300 + 4 = 954. Total = 8586.
    let mut low_priority_keys = Vec::new();
    for i in 0..9 {
        let key = make_key(&format!("low{i}"));
        low_priority_keys.push(key.clone());
        let res_id = create_entry_at_now(&store, &clock, &key).res_id;
        fill_data_in_range(&store, &key, res_id, 0, 0, 650, b'a');
    }

    // Add 1 high priority entry, same size and age.
    // Size = 650 + 300 + 13 ("high_priority") = 963.
    // Total size = 8586 + 963 = 9549 (> 9500).
    let high_priority_key = make_key("high_priority");
    let high_priority_res_id = create_entry_at_now(&store, &clock, &high_priority_key).res_id;
    fill_data_in_range(
        &store,
        &high_priority_key,
        high_priority_res_id,
        0,
        0,
        650,
        b'b',
    );

    // Set hints to HINT_HIGH_PRIORITY.
    assert_eq!(
        update_entry_hints_and_last_used(
            &store,
            &high_priority_key,
            high_priority_res_id,
            clock.time_now(),
            MemoryEntryDataHints(HINT_HIGH_PRIORITY),
        ),
        Error::Ok
    );

    // Set all to same age.
    let now = clock.time_now();
    for key in &low_priority_keys {
        assert_eq!(
            sync_update_entry_last_used_by_key(&store, key, now),
            Error::Ok
        );
    }
    assert_eq!(
        sync_update_entry_last_used_by_key(&store, &high_priority_key, now),
        Error::Ok
    );

    // Advance clock.
    clock.advance(TimeDelta::from_secs(10));
    assert!(store.get_size_of_all_entries() > high);

    // Start eviction.
    assert_eq!(sync_start_eviction(&store, Vec::new(), false), Error::Ok);

    // One entry should be evicted. Target to remove = 9549 - 9000 = 549.
    assert!(store.get_size_of_all_entries() <= low);
    assert_eq!(store.get_entry_count(), 9);

    // Verify the high priority entry is still there.
    assert!(sync_open_entry(&store, &high_priority_key).is_ok());

    // Verify one of the low priority entries is gone.
    let gone_count = low_priority_keys
        .iter()
        .filter(|key| sync_open_entry(&store, key).is_err())
        .count();
    assert_eq!(gone_count, 1);
}

#[test]
fn start_eviction_prioritizes_high_priority_entries() {
    run_start_eviction_prioritizes_high_priority_entries(false, false);
}

#[test]
fn start_eviction_prioritizes_high_priority_entries_with_consolidated_index() {
    run_start_eviction_prioritizes_high_priority_entries(true, true);
}

/// `SetAndGetEntryInMemoryData`: the hints of the in-memory index are kept
/// across a store that is closed and opened again, since they are in the
/// database. This is not an eviction test, but it needs the same helpers.
#[test]
fn set_and_get_entry_in_memory_data() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("my-key");

    // 1. Create a new entry.
    let res_id = create_entry_and_get_res_id(&store, &key);

    // 2. Load the index.
    assert!(sync_load_in_memory_index(&store));

    // 3. Set in-memory data hints.
    let hints_value = 3;
    store.set_in_memory_entry_data_hints(key.hash(), res_id, MemoryEntryDataHints(hints_value));

    // 4. Get the hints and verify.
    assert_eq!(
        store.get_in_memory_entry_data_hints(key.hash()),
        Some(MemoryEntryDataHints(hints_value))
    );

    // 5. Persist the hints to the database.
    let head: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(Vec::new()));
    let buffer = EntryWriteBuffer::new(None, 0, 0);
    assert!(sync_write_entry_data_and_metadata(
        &store,
        &key,
        Some(res_id),
        None,
        buffer,
        SharedClock::new().time_now(),
        Some(MemoryEntryDataHints(hints_value)),
        Some(head),
        0,
        false,
    )
    .is_ok());

    // Verify hints are in the database.
    assert_eq!(resource_hints(&db, key.string()), Some(hints_value));

    // 6. Close and re-open the store.
    drop(store);
    let store = create_and_init_store(&db);
    assert!(sync_load_in_memory_index(&store));

    // 7. Get the hints again and verify they were loaded from the DB.
    assert_eq!(
        store.get_in_memory_entry_data_hints(key.hash()),
        Some(MemoryEntryDataHints(hints_value))
    );
}
