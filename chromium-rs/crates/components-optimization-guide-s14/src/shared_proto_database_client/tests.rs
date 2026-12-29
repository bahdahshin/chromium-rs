// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `shared_proto_database_client_unittest.cc`.
//!
//! The C++ fixture runs the shared database on its own sequence and waits with
//! `RunLoop`. Here every queue is a [`TaskQueue`], and [`Fixture::drive`] runs
//! the queues until the awaited result is there. The LevelDB files are in a
//! [`MemoryEnv`].
//!
//! `components-leveldb-proto-s2` hands out its own part of a client, so the
//! fixture builds the client of this crate from the LevelDB of the shared
//! database, after the shared database has initialized the client.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_proto::components::leveldb_proto::internal::proto::shared_db_metadata::SharedDBMetadataProto_MigrationStatus;
use components_history_s1::proto_database::{
    InitStatus, KeyFilter, KeyIteratorAction, KeyIteratorController,
};
use components_leveldb_proto_s1::leveldb::{MemoryEnv, ReadOptions};
use components_leveldb_proto_s1::leveldb_database::{
    DbContext, KeyValueMap, KeyValueVector, KeyVector, SharedLevelDb,
};
use components_leveldb_proto_s1::proto_leveldb_wrapper::ProtoLevelDbWrapper;
use components_leveldb_proto_s2::shared_proto_database::SharedProtoDatabase;
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use super::{SharedClientsCleaner, SharedProtoDatabaseClient};

type MigrationStatus = SharedDBMetadataProto_MigrationStatus;

const NOT_ATTEMPTED: MigrationStatus = MigrationStatus::MIGRATION_NOT_ATTEMPTED;

/// The fixture of `SharedProtoDatabaseClientTest`.
struct Fixture {
    /// The test's own queue, which gets the callbacks.
    main: TaskQueue,
    db: Rc<SharedProtoDatabase>,
    context: DbContext,
}

impl Fixture {
    fn new() -> Self {
        let context = DbContext {
            env: Rc::new(MemoryEnv::default()),
            features: FeatureList::default(),
        };
        let db = SharedProtoDatabase::new(
            "client",
            PathBuf::from("/shared_db"),
            context.clone(),
            Rc::new(SharedClientsCleaner),
            Histograms::default(),
        );
        Self {
            main: TaskQueue::default(),
            db,
            context,
        }
    }

    /// Runs the queues until `done` is true. The test fails if nothing is left
    /// to run first.
    fn drive(&self, done: impl Fn() -> bool) {
        let db_queue = self.db.database_task_runner_for_testing();
        for _ in 0..10_000 {
            if done() {
                return;
            }
            self.main.run_until_idle();
            db_queue.run_until_idle();
        }
        assert!(done(), "the wait did not finish");
    }

    /// `RunLoop` around a callback API: `start` gets a callback that stores the
    /// result, and the queues run until it is there.
    fn wait_for<T: 'static>(&self, start: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
        let slot: Rc<RefCell<Option<T>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        start(Box::new(move |value: T| {
            *sink.borrow_mut() = Some(value);
        }));
        self.drive(|| slot.borrow().is_some());
        let value = slot.borrow_mut().take();
        value.expect("the callback ran")
    }

    /// `GetClientAndWait`: the shared database initializes the client and this
    /// returns the status. The client is then built on the same LevelDB, with
    /// the migration status that the shared database reported.
    fn get_client(
        &self,
        db_type: ProtoDbType,
        create_if_missing: bool,
        expected_migration_status: MigrationStatus,
    ) -> (InitStatus, SharedProtoDatabaseClient) {
        let reported: Rc<Cell<Option<(InitStatus, MigrationStatus)>>> = Rc::new(Cell::new(None));
        let sink = Rc::clone(&reported);
        // The client that the shared database returns is its own part of a
        // client, so it is dropped here.
        let _shared_client = self.db.get_client_for_testing(
            db_type,
            create_if_missing,
            Box::new(move |status, migration_status| {
                assert_eq!(expected_migration_status, migration_status);
                sink.set(Some((status, migration_status)));
            }),
            self.main.clone(),
        );
        self.drive(|| reported.get().is_some());
        let (status, migration_status) = reported.get().expect("the status is reported");
        let mut client = SharedProtoDatabaseClient::new(
            ProtoLevelDbWrapper::with_database(
                self.db.database_task_runner_for_testing(),
                self.db.get_level_db_for_testing(),
            ),
            db_type,
            Rc::clone(&self.db),
            self.context.clone(),
        );
        client.set_migration_status(migration_status);
        (status, client)
    }

    /// `GetClientAndWait` for a test that needs only the client and asserts the
    /// status.
    fn client(&self, db_type: ProtoDbType, create_if_missing: bool) -> SharedProtoDatabaseClient {
        let (status, client) = self.get_client(db_type, create_if_missing, NOT_ATTEMPTED);
        assert_eq!(status, InitStatus::Ok);
        client
    }

    /// The LevelDB of the shared database, for the tests that read it directly.
    fn level_db(&self) -> SharedLevelDb {
        self.db.get_level_db_for_testing()
    }

    /// `db->LoadKeys(&keys)` on the LevelDB.
    fn load_all_keys(&self) -> KeyVector {
        let mut keys = KeyVector::new();
        assert!(self.level_db().borrow_mut().load_keys(&mut keys));
        keys
    }

    /// `UpdateEntries` of the test: the values are the prefixed keys.
    fn update_entries(
        &self,
        client: &SharedProtoDatabaseClient,
        keys: &[Vec<u8>],
        keys_to_remove: &[Vec<u8>],
        expect_success: bool,
    ) {
        let entries: KeyValueVector = keys
            .iter()
            .map(|key| {
                let mut value = client.client_db_id().as_bytes().to_vec();
                value.extend_from_slice(key);
                (key.clone(), value)
            })
            .collect();
        let remove: KeyVector = keys_to_remove.to_vec();
        let success = self.wait_for(|done| {
            client.update_entries(
                entries,
                remove,
                Box::new(move |success: bool| done(success)),
            )
        });
        assert_eq!(success, expect_success);
    }

    /// `UpdateEntriesWithRemoveFilter` of the test.
    fn update_entries_with_remove_filter(
        &self,
        client: &SharedProtoDatabaseClient,
        keys: &[Vec<u8>],
        delete_key_filter: Option<KeyFilter>,
        expect_success: bool,
    ) {
        let entries: KeyValueVector = keys
            .iter()
            .map(|key| {
                let mut value = client.client_db_id().as_bytes().to_vec();
                value.extend_from_slice(key);
                (key.clone(), value)
            })
            .collect();
        let success = self.wait_for(|done| {
            client.update_entries_with_remove_filter(
                entries,
                delete_key_filter,
                Box::new(move |success: bool| done(success)),
            )
        });
        assert_eq!(success, expect_success);
    }

    /// `LoadEntriesWithFilter` of the test. It fills in for all the
    /// `LoadEntries` functions, since they all call this one.
    fn load_entries_with_filter(
        &self,
        client: &SharedProtoDatabaseClient,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        expect_success: bool,
    ) -> Option<KeyVector> {
        let (success, entries) = self.wait_for(|done| {
            client.load_entries_with_filter_and_options(
                key_filter,
                options,
                target_prefix,
                Box::new(move |success: bool, entries: Option<KeyVector>| done((success, entries))),
            )
        });
        assert_eq!(success, expect_success);
        entries
    }

    /// `LoadKeysAndEntriesInRange` of the test.
    fn load_keys_and_entries_in_range(
        &self,
        client: &SharedProtoDatabaseClient,
        start: &[u8],
        end: &[u8],
        expect_success: bool,
    ) -> Option<KeyValueMap> {
        let (success, entries) = self.wait_for(|done| {
            client.load_keys_and_entries_in_range(
                start,
                end,
                Box::new(move |success: bool, entries: Option<KeyValueMap>| {
                    done((success, entries))
                }),
            )
        });
        assert_eq!(success, expect_success);
        entries
    }

    /// `LoadKeysAndEntriesWhile` of the test.
    fn load_keys_and_entries_while(
        &self,
        client: &SharedProtoDatabaseClient,
        start: &[u8],
        controller: KeyIteratorController,
        expect_success: bool,
    ) -> Option<KeyValueMap> {
        let (success, entries) = self.wait_for(|done| {
            client.load_keys_and_entries_while(
                start,
                controller,
                Box::new(move |success: bool, entries: Option<KeyValueMap>| {
                    done((success, entries))
                }),
            )
        });
        assert_eq!(success, expect_success);
        entries
    }

    /// `LoadKeys` of the test.
    fn load_keys(
        &self,
        client: &SharedProtoDatabaseClient,
        expect_success: bool,
    ) -> Option<KeyVector> {
        let (success, keys) = self.wait_for(|done| {
            client.load_keys(Box::new(move |success: bool, keys: Option<KeyVector>| {
                done((success, keys))
            }))
        });
        assert_eq!(success, expect_success);
        keys
    }

    /// `GetEntry` of the test.
    fn get_entry(
        &self,
        client: &SharedProtoDatabaseClient,
        key: &[u8],
        expect_success: bool,
    ) -> Option<Vec<u8>> {
        let (success, entry) = self.wait_for(|done| {
            client.get_entry(
                key,
                Box::new(move |success: bool, entry: Option<Vec<u8>>| done((success, entry))),
            )
        });
        assert_eq!(success, expect_success);
        entry
    }

    /// `Destroy` of the test.
    fn destroy(&self, client: &SharedProtoDatabaseClient, expect_success: bool) {
        let success =
            self.wait_for(|done| client.destroy(Box::new(move |success: bool| done(success))));
        assert_eq!(success, expect_success);
    }

    /// `DestroyObsoleteClientsAndWait`: sets the obsolete list, runs the clean
    /// up and waits for it.
    fn destroy_obsolete_clients_and_wait(&self, client_list: Option<&[ProtoDbType]>) {
        SharedProtoDatabaseClient::set_obsolete_client_list_for_testing(client_list);
        let wrapper = ProtoLevelDbWrapper::with_database(
            self.db.database_task_runner_for_testing(),
            self.level_db(),
        );
        self.wait_for(|done| {
            SharedProtoDatabaseClient::destroy_obsolete_shared_proto_database_clients(
                wrapper,
                Box::new(move |success: bool| {
                    assert!(success);
                    done(())
                }),
            )
        });
        SharedProtoDatabaseClient::set_obsolete_client_list_for_testing(None);
    }

    /// `UpdateMetadataAsync` of the test.
    fn update_metadata_async(
        &self,
        client: &mut SharedProtoDatabaseClient,
        status: MigrationStatus,
    ) {
        client.set_migration_status(status);
        let parent = Rc::clone(client.parent_db());
        let client_db_id = client.client_db_id().to_string();
        self.wait_for(|done| {
            SharedProtoDatabaseClient::update_client_metadata_async(
                &parent,
                &client_db_id,
                status,
                Box::new(move |success: bool| {
                    assert!(success);
                    done(())
                }),
            )
        });
    }
}

impl Drop for Fixture {
    /// `TearDown`: shuts the shared database down.
    fn drop(&mut self) {
        self.db.shutdown();
    }
}

/// `ContainsKeys`: whether every key is in the database, with the prefix of
/// `db_type` when there is one.
fn contains_keys(db_keys: &[Vec<u8>], keys: &[Vec<u8>], db_type: Option<ProtoDbType>) -> bool {
    let key_set: BTreeSet<&[u8]> = db_keys.iter().map(Vec::as_slice).collect();
    keys.iter().all(|key| {
        let full_key = match db_type {
            None => key.clone(),
            Some(db_type) => {
                let mut full = SharedProtoDatabaseClient::prefix_for_database(db_type)
                    .value()
                    .to_vec();
                full.extend_from_slice(key);
                full
            }
        };
        key_set.contains(full_key.as_slice())
    })
}

/// `ContainsEntries`: the entries are the prefixed keys of `db_keys`.
fn contains_entries(db_keys: &[Vec<u8>], entries: &[Vec<u8>], db_type: ProtoDbType) -> bool {
    let entry_set: BTreeSet<&[u8]> = entries.iter().map(Vec::as_slice).collect();
    // Entry IDs don't include the full prefix, so we don't look for that here.
    let prefix = SharedProtoDatabaseClient::prefix_for_database(db_type)
        .value()
        .to_vec();
    db_keys.iter().all(|key| {
        let mut full = prefix.clone();
        full.extend_from_slice(key);
        entry_set.contains(full.as_slice())
    })
}

/// Keys of the test, as bytes.
fn keys(items: &[&str]) -> KeyVector {
    items.iter().map(|item| item.as_bytes().to_vec()).collect()
}

/// The values of a key map, in key order.
fn values_of(map: &KeyValueMap) -> KeyVector {
    map.values().cloned().collect()
}

/// `case-insensitive ASCII StartsWith`.
fn starts_with_ascii_insensitive(key: &[u8], prefix: &[u8]) -> bool {
    key.len() >= prefix.len() && key[..prefix.len()].eq_ignore_ascii_case(prefix)
}

#[test]
fn init_success() {
    let fixture = Fixture::new();
    let (status, _client) = fixture.get_client(ProtoDbType::TestDatabase0, true, NOT_ATTEMPTED);
    assert_eq!(status, InitStatus::Ok);
}

#[test]
fn init_fail() {
    let fixture = Fixture::new();
    let (status, _client) = fixture.get_client(ProtoDbType::TestDatabase0, false, NOT_ATTEMPTED);
    assert_eq!(status, InitStatus::InvalidOperation);
}

/// Ensure that our LevelDB contains the properly prefixed entries and also
/// removes prefixed entries correctly.
#[test]
fn update_entries_appropriate_prefix() {
    let fixture = Fixture::new();
    let client = fixture.client(ProtoDbType::TestDatabase0, true);

    let key_list = keys(&["entry1", "entry2", "entry3"]);
    fixture.update_entries(&client, &key_list, &[], true);

    // Make sure those entries are in the LevelDB with the appropriate prefix.
    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 3);
    assert!(contains_keys(
        &db_keys,
        &key_list,
        Some(ProtoDbType::TestDatabase0)
    ));

    let remove_keys = keys(&["entry1"]);
    // Now try to delete one entry.
    fixture.update_entries(&client, &[], &remove_keys, true);

    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 2);
    assert!(contains_keys(
        &db_keys,
        &keys(&["entry2", "entry3"]),
        Some(ProtoDbType::TestDatabase0)
    ));
}

#[test]
fn update_entries_deletes_correct_client_entries() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase2, true);

    let key_list = keys(&["entry1", "entry2", "entry3"]);
    fixture.update_entries(&client_a, &key_list, &[], true);
    fixture.update_entries(&client_b, &key_list, &[], true);

    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 6);
    assert!(contains_keys(
        &db_keys,
        &key_list,
        Some(ProtoDbType::TestDatabase0)
    ));
    assert!(contains_keys(
        &db_keys,
        &key_list,
        Some(ProtoDbType::TestDatabase2)
    ));

    // Now delete from client_b and ensure only client A's values exist.
    fixture.update_entries(&client_b, &[], &key_list, true);
    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 3);
    assert!(contains_keys(
        &db_keys,
        &key_list,
        Some(ProtoDbType::TestDatabase0)
    ));
}

#[test]
fn update_entries_with_remove_filter_deletes_correct_entries() {
    let fixture = Fixture::new();
    let client = fixture.client(ProtoDbType::TestDatabase0, true);

    let key_list = keys(&["entry1", "entry2", "testentry3"]);
    fixture.update_entries(&client, &key_list, &[], true);

    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 3);

    fixture.update_entries_with_remove_filter(
        &client,
        &[],
        Some(Rc::new(|key: &[u8]| {
            starts_with_ascii_insensitive(key, b"test")
        })),
        true,
    );

    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 2);
    // Make sure "testentry3" was removed.
    assert!(contains_keys(
        &db_keys,
        &keys(&["entry1", "entry2"]),
        Some(ProtoDbType::TestDatabase0)
    ));
}

#[test]
fn load_entries_with_filter() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase2, true);

    let key_list_a = keys(&["entry123", "entry2123", "testentry3"]);
    fixture.update_entries(&client_a, &key_list_a, &[], true);
    let key_list_b = keys(&["testentry124", "entry2124", "testentry4"]);
    fixture.update_entries(&client_b, &key_list_b, &[], true);

    let entries = fixture
        .load_entries_with_filter(&client_a, None, ReadOptions::default(), &[], true)
        .expect("entries are loaded");
    assert_eq!(entries.len(), 3);
    assert!(contains_entries(
        &key_list_a,
        &entries,
        ProtoDbType::TestDatabase0
    ));

    let entries = fixture
        .load_entries_with_filter(&client_b, None, ReadOptions::default(), &[], true)
        .expect("entries are loaded");
    assert_eq!(entries.len(), 3);
    assert!(contains_entries(
        &key_list_b,
        &entries,
        ProtoDbType::TestDatabase2
    ));

    // Now test the actual filtering functionality.
    // Strips the entries that start with "test" from |key_list_b|.
    let entries = fixture
        .load_entries_with_filter(
            &client_b,
            Some(Rc::new(|key: &[u8]| {
                !starts_with_ascii_insensitive(key, b"test")
            })),
            ReadOptions::default(),
            &[],
            true,
        )
        .expect("entries are loaded");
    assert_eq!(entries.len(), 1);
    assert!(contains_entries(
        &keys(&["entry2124"]),
        &entries,
        ProtoDbType::TestDatabase2
    ));
}

#[test]
fn load_keys_and_entries_in_range() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase2, true);

    let key_list_a = keys(&[
        "entry0",
        "entry1",
        "entry2",
        "entry3",
        "entry3notinrange",
        "entry4",
        "entry5",
    ]);
    fixture.update_entries(&client_a, &key_list_a, &[], true);
    let key_list_b = keys(&["entry2", "entry3", "entry4"]);
    fixture.update_entries(&client_b, &key_list_b, &[], true);

    let keys_and_entries_a = fixture
        .load_keys_and_entries_in_range(&client_a, b"entry1", b"entry3", true)
        .expect("entries are loaded");
    let keys_and_entries_b = fixture
        .load_keys_and_entries_in_range(&client_b, b"entry0", b"entry1", true)
        .expect("entries are loaded");

    let entries = values_of(&keys_and_entries_a);

    assert_eq!(keys_and_entries_a.len(), 3);
    assert_eq!(keys_and_entries_b.len(), 0);
    assert!(contains_entries(
        &keys(&["entry1", "entry2", "entry3"]),
        &entries,
        ProtoDbType::TestDatabase0
    ));
}

#[test]
fn load_keys_and_entries_while() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase2, true);

    let key_list_a = keys(&[
        "entry0",
        "entry1",
        "entry2",
        "entry3",
        "entry3notinrange",
        "entry4",
        "entry5",
    ]);
    fixture.update_entries(&client_a, &key_list_a, &[], true);
    let key_list_b = keys(&["entry2", "entry3", "entry4"]);
    fixture.update_entries(&client_b, &key_list_b, &[], true);

    {
        let controller_a: KeyIteratorController = Rc::new(|key: &[u8]| {
            if key >= b"entry3".as_slice() {
                KeyIteratorAction::LoadAndStop
            } else {
                KeyIteratorAction::LoadAndContinue
            }
        });
        let keys_and_entries_a = fixture
            .load_keys_and_entries_while(&client_a, b"entry1", controller_a, true)
            .expect("entries are loaded");

        let entries = values_of(&keys_and_entries_a);

        assert_eq!(keys_and_entries_a.len(), 3);
        assert!(contains_entries(
            &keys(&["entry1", "entry2", "entry3"]),
            &entries,
            ProtoDbType::TestDatabase0
        ));
    }

    {
        let controller_b: KeyIteratorController = Rc::new(|key: &[u8]| {
            if key > b"entry1".as_slice() {
                KeyIteratorAction::SkipAndStop
            } else {
                KeyIteratorAction::LoadAndContinue
            }
        });
        let keys_and_entries_b = fixture
            .load_keys_and_entries_while(&client_b, b"entry0", controller_b, true)
            .expect("entries are loaded");
        assert_eq!(keys_and_entries_b.len(), 0);
    }

    {
        let controller_c: KeyIteratorController =
            Rc::new(|_key: &[u8]| KeyIteratorAction::LoadAndContinue);
        let keys_and_entries_c = fixture
            .load_keys_and_entries_while(&client_a, b"", controller_c, true)
            .expect("entries are loaded");

        let entries = values_of(&keys_and_entries_c);

        assert_eq!(keys_and_entries_c.len(), key_list_a.len());
        assert!(contains_entries(
            &key_list_a,
            &entries,
            ProtoDbType::TestDatabase0
        ));
    }
}

#[test]
fn load_keys() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase2, true);

    let key_list_a = keys(&["entry123", "entry2123", "testentry3", "testing"]);
    fixture.update_entries(&client_a, &key_list_a, &[], true);
    let key_list_b = keys(&["testentry124", "entry2124", "testentry4"]);
    fixture.update_entries(&client_b, &key_list_b, &[], true);

    let loaded = fixture.load_keys(&client_a, true).expect("keys are loaded");
    assert_eq!(loaded.len(), 4);
    assert!(contains_keys(&loaded, &key_list_a, None));
    let loaded = fixture.load_keys(&client_b, true).expect("keys are loaded");
    assert_eq!(loaded.len(), 3);
    assert!(contains_keys(&loaded, &key_list_b, None));
}

#[test]
fn get_entry() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase2, true);

    let key_list = keys(&["a", "b", "c"]);
    // Add the same entries to both because we want to make sure we only get the
    // entries from the proper client.
    fixture.update_entries(&client_a, &key_list, &[], true);
    fixture.update_entries(&client_b, &key_list, &[], true);

    let a_prefix = SharedProtoDatabaseClient::prefix_for_database(ProtoDbType::TestDatabase0);
    let b_prefix = SharedProtoDatabaseClient::prefix_for_database(ProtoDbType::TestDatabase2);

    for key in &key_list {
        let mut expected_a = a_prefix.value().to_vec();
        expected_a.extend_from_slice(key);
        let entry = fixture.get_entry(&client_a, key, true);
        assert_eq!(entry, Some(expected_a));

        let mut expected_b = b_prefix.value().to_vec();
        expected_b.extend_from_slice(key);
        let entry = fixture.get_entry(&client_b, key, true);
        assert_eq!(entry, Some(expected_b));
    }
}

#[test]
fn test_cleanup_obsolete_clients() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase1, true);
    let client_c = fixture.client(ProtoDbType::TestDatabase2, true);

    let test_keys = keys(&["a", "b", "c"]);
    fixture.update_entries(&client_a, &test_keys, &[], true);
    fixture.update_entries(&client_b, &test_keys, &[], true);
    fixture.update_entries(&client_c, &test_keys, &[], true);

    // Check that the original list does not clear any data from test DBs.
    fixture.destroy_obsolete_clients_and_wait(None);

    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), test_keys.len() * 3);

    // Mark some DBs obsolete.
    let obsolete_list_1 = [ProtoDbType::TestDatabase0, ProtoDbType::TestDatabase1];
    fixture.destroy_obsolete_clients_and_wait(Some(&obsolete_list_1[..]));

    let db_keys = fixture.load_all_keys();

    assert_eq!(db_keys.len(), test_keys.len());
    assert!(!contains_keys(
        &db_keys,
        &test_keys,
        Some(ProtoDbType::TestDatabase0)
    ));
    assert!(!contains_keys(
        &db_keys,
        &test_keys,
        Some(ProtoDbType::TestDatabase1)
    ));
    assert!(contains_keys(
        &db_keys,
        &test_keys,
        Some(ProtoDbType::TestDatabase2)
    ));

    // Make all the DBs obsolete.
    let obsolete_list_2 = [
        ProtoDbType::TestDatabase0,
        ProtoDbType::TestDatabase1,
        ProtoDbType::TestDatabase2,
    ];
    fixture.destroy_obsolete_clients_and_wait(Some(&obsolete_list_2[..]));

    // Nothing should remain.
    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 0);
}

#[test]
fn test_destroy() {
    let fixture = Fixture::new();
    let client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    let client_b = fixture.client(ProtoDbType::TestDatabase2, true);

    let key_list = keys(&["a", "b", "c"]);
    // Add the same entries to both because we want to make sure we only destroy
    // the entries from the proper client.
    fixture.update_entries(&client_a, &key_list, &[], true);
    fixture.update_entries(&client_b, &key_list, &[], true);

    // Delete only client A.
    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), key_list.len() * 2);
    assert!(contains_keys(
        &db_keys,
        &key_list,
        Some(ProtoDbType::TestDatabase0)
    ));
    assert!(contains_keys(
        &db_keys,
        &key_list,
        Some(ProtoDbType::TestDatabase2)
    ));
    fixture.destroy(&client_a, true);

    // Make sure only client B remains and delete client B.
    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), key_list.len());
    assert!(contains_keys(
        &db_keys,
        &key_list,
        Some(ProtoDbType::TestDatabase2)
    ));
    fixture.destroy(&client_b, true);

    // Nothing should remain.
    let db_keys = fixture.load_all_keys();
    assert_eq!(db_keys.len(), 0);
}

#[test]
fn update_client_metadata_async() {
    let fixture = Fixture::new();
    let mut client_a = fixture.client(ProtoDbType::TestDatabase0, true);
    assert_eq!(client_a.migration_status(), NOT_ATTEMPTED);

    let mut client_b = fixture.client(ProtoDbType::TestDatabase1, true);
    assert_eq!(client_b.migration_status(), NOT_ATTEMPTED);

    let client_c = fixture.client(ProtoDbType::TestDatabase2, true);
    assert_eq!(client_c.migration_status(), NOT_ATTEMPTED);

    fixture.update_metadata_async(&mut client_a, MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL);
    fixture.update_metadata_async(
        &mut client_b,
        MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED,
    );

    drop(client_a);
    drop(client_b);
    drop(client_c);

    let (status, mut client_d) = fixture.get_client(
        ProtoDbType::TestDatabase0,
        true,
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
    );
    assert_eq!(status, InitStatus::Ok);

    let (status, mut client_e) = fixture.get_client(
        ProtoDbType::TestDatabase1,
        true,
        MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED,
    );
    assert_eq!(status, InitStatus::Ok);

    let (status, client_f) = fixture.get_client(ProtoDbType::TestDatabase2, true, NOT_ATTEMPTED);
    assert_eq!(status, InitStatus::Ok);
    drop(client_f);

    fixture.update_metadata_async(&mut client_d, NOT_ATTEMPTED);
    fixture.update_metadata_async(&mut client_e, NOT_ATTEMPTED);
}
