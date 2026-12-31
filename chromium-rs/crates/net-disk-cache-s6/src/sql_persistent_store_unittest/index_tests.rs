//! Tests of the in-memory index: loading it, and the entries that are doomed
//! while it loads or is in flight. These are the C++ tests of the same names
//! in `sql_persistent_store_unittest.cc`.

use super::eviction_tests::{deferring_eviction_store, error_slot};
use super::*;

#[test]
fn doom_entry_while_index_loading() {
    let (_db, _clock, store, pending) = deferring_eviction_store(DEFAULT_MAX_BYTES);
    let key1 = make_key("my-key1");
    let key2 = make_key("my-key2");
    let key3 = make_key("my-key3");

    // 1. Create three entries.
    let res_id1 = create_entry_and_get_res_id(&store, &key1);
    let res_id2 = create_entry_and_get_res_id(&store, &key2);
    let res_id3 = create_entry_and_get_res_id(&store, &key3);

    // 2. Ensure index is not loaded.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::NotReady
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::NotReady
    );
    assert_eq!(
        store.get_index_state_for_hash(key3.hash()),
        IndexState::NotReady
    );

    // 3. Start loading the index.
    set_defer(&pending, true);
    let (load_result, load_callback) = error_slot();
    store.maybe_load_in_memory_index(load_callback);

    // 4. Doom two entries while index loading is in flight.
    let (doom_result1, doom_callback1) = error_slot();
    store.doom_entry(&key1, res_id1, false, doom_callback1);
    let (doom_result3, doom_callback3) = error_slot();
    store.doom_entry(&key3, res_id3, false, doom_callback3);

    // 5. Wait for index loading to complete.
    set_defer(&pending, false);
    flush_pending(&pending);
    assert_eq!(*load_result.borrow(), Some(Error::Ok));

    // 6. The index is now loaded. The doomed entries should not be in the index
    //    because they were added to `pending_doomed_hash_and_res_ids_` and
    //    removed after the index was loaded.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashNotFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key3.hash()),
        IndexState::HashNotFound
    );

    // 7. Wait for the doom operations to complete.
    assert_eq!(*doom_result1.borrow(), Some(Error::Ok));
    assert_eq!(*doom_result3.borrow(), Some(Error::Ok));

    // 8. The index state should remain the same.
    assert_eq!(
        store.get_index_state_for_hash(key1.hash()),
        IndexState::HashNotFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key2.hash()),
        IndexState::HashFound
    );
    assert_eq!(
        store.get_index_state_for_hash(key3.hash()),
        IndexState::HashNotFound
    );

    // 9. Verify that the doomed entries are gone and the other entry is still
    //    accessible.
    assert_eq!(sync_open_entry(&store, &key1).err(), Some(Error::NotFound));
    match sync_open_entry(&store, &key2) {
        Ok(info) => assert_eq!(info.res_id, res_id2),
        Err(error) => panic!("open of key2 failed: {error:?}"),
    }
    assert_eq!(sync_open_entry(&store, &key3).err(), Some(Error::NotFound));
}

#[test]
fn doomed_entry_before_index_load_not_incorrectly_cleaned_up() {
    let db = new_db();
    let store = create_and_init_store(&db);
    let key = make_key("my-key");
    let data = b"hello world";
    let res_id = create_entry_and_get_res_id(&store, &key);
    write_data_and_assert_success(&store, &key, res_id, 0, 0, data, false);

    // 1. Doom the entry before the index is loaded. This adds it to
    // `pending_doomed_hash_and_res_ids_`.
    assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);

    // Verify that the entry's data is still readable before index load.
    read_and_verify_data(
        &store,
        &key,
        res_id,
        0,
        i32::try_from(data.len()).unwrap_or(0),
        i64::try_from(data.len()).unwrap_or(0),
        false,
        data,
    );

    // 2. Load the index. The entry should be filtered out from the background
    // cleanup list by the logic in `LoadInMemoryIndex`.
    assert!(sync_load_in_memory_index(&store));

    // 3. Run background cleanup. It should return false if the entry was
    // correctly filtered out.
    let (cleanup_result, cleanup_callback) = error_slot();
    assert!(!store.maybe_run_cleanup_doomed_entries(cleanup_callback));
    assert_eq!(*cleanup_result.borrow(), None);

    // 4. Verify data is still readable, ensuring it wasn't incorrectly deleted.
    read_and_verify_data(
        &store,
        &key,
        res_id,
        0,
        i32::try_from(data.len()).unwrap_or(0),
        i64::try_from(data.len()).unwrap_or(0),
        false,
        data,
    );
}

#[test]
fn doom_entry_recovers_index_on_db_failure() {
    let db = new_db();
    let store = create_and_init_store(&db);

    // Load the in-memory index, which is necessary for the index recovery
    // mechanism.
    assert!(sync_load_in_memory_index(&store));

    let key = make_key("my-key");
    let res_id = create_entry_and_get_res_id(&store, &key);

    // The entry should be in the index.
    assert_eq!(
        store.get_index_state_for_hash(key.hash()),
        IndexState::HashFound
    );

    // Simulate a database failure.
    store.set_simulate_db_failure_for_testing(true);

    // Try to doom the entry. The database operation will fail.
    assert_eq!(
        sync_doom_entry(&store, &key, res_id),
        Error::FailedForTesting
    );

    // Because the DB operation failed, the entry should have been re-added to
    // the in-memory index.
    assert_eq!(
        store.get_index_state_for_hash(key.hash()),
        IndexState::HashFound
    );

    // Disable the failure simulation.
    store.set_simulate_db_failure_for_testing(false);

    // The entry should still be openable.
    match sync_open_entry(&store, &key) {
        Ok(info) => assert_eq!(info.res_id, res_id),
        Err(error) => panic!("open failed: {error:?}"),
    }

    // Doom the entry again. This time it should succeed.
    assert_eq!(sync_doom_entry(&store, &key, res_id), Error::Ok);

    // The entry should now be gone from the index.
    assert_eq!(
        store.get_index_state_for_hash(key.hash()),
        IndexState::HashNotFound
    );

    // The entry should not be openable.
    assert_eq!(sync_open_entry(&store, &key).err(), Some(Error::NotFound));
}

// Tests that when `DoomEntry` is called with a `res_id` that is present in the
// in-memory index for the key's hash bucket but belongs to a different
// `cache_key` in the database (so the operation returns `kNotFound`), the
// optimistic in-memory index removal is rolled back to keep the index
// consistent with the database.
#[test]
fn doom_entry_recovers_index_on_not_found() {
    let db = new_db();
    let store = create_and_init_store(&db);
    assert!(sync_load_in_memory_index(&store));

    // Two distinct keys with the same `CacheEntryKey::hash()`.
    let existing_key = make_key("colliding-key-2018");
    let colliding_key = make_key("colliding-key-3000");
    assert_ne!(existing_key, colliding_key);
    assert_eq!(existing_key.hash(), colliding_key.hash());

    let res_id = create_entry_and_get_res_id(&store, &existing_key);
    assert_eq!(
        store.get_index_state_for_hash(existing_key.hash()),
        IndexState::HashFound
    );

    // Attempt to doom `colliding_key` using `existing_key`'s `res_id`. The
    // database row's `cache_key` does not match, so the operation must report
    // `kNotFound` without modifying the database.
    assert_eq!(
        sync_doom_entry(&store, &colliding_key, res_id),
        Error::NotFound
    );

    // The existing entry must remain in the in-memory index.
    assert_eq!(
        store.get_index_state_for_hash(existing_key.hash()),
        IndexState::HashFound
    );

    // The existing entry must remain unaffected in the database as well.
    assert_eq!(store.get_entry_count(), 1);
    match sync_open_entry(&store, &existing_key) {
        Ok(info) => assert_eq!(info.res_id, res_id),
        Err(error) => panic!("open failed: {error:?}"),
    }
}
