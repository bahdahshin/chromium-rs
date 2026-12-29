// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `shared_proto_database_unittest.cc`.
//!
//! The C++ fixture runs the database on its own sequence and waits with
//! `RunLoop`. Here every queue is a [`TaskQueue`], and [`Fixture::drive`] runs
//! the queues until the awaited result is there. The LevelDB files are in a
//! [`MemoryEnv`].

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::components::leveldb_proto::internal::proto::shared_db_metadata::SharedDBMetadataProto_MigrationStatus;
use components_history_s1::proto_database::{InitStatus, UpdateCallback};
use components_leveldb_proto_s1::leveldb::MemoryEnv;
use components_leveldb_proto_s1::leveldb_database::DbContext;
use components_leveldb_proto_s1::proto_leveldb_wrapper::ProtoLevelDbWrapper;
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use crate::proto_database_selector::{ProtoDatabaseInitState, SHARED_DB_INIT_STATUS_HISTOGRAM};
use crate::shared_proto_database::SharedProtoDatabase;
use crate::shared_proto_database_client::ObsoleteClientsCleaner;

const NOT_ATTEMPTED: SharedDBMetadataProto_MigrationStatus =
    SharedDBMetadataProto_MigrationStatus::MIGRATION_NOT_ATTEMPTED;

/// `MockSharedDb::DestroyObsoleteSharedProtoDatabaseClients`: the mock counts
/// the calls and does not run `done`, as the gmock mock does not.
#[derive(Default)]
struct CountingCleaner {
    calls: Cell<u32>,
}

impl ObsoleteClientsCleaner for CountingCleaner {
    fn destroy_obsolete_shared_proto_database_clients(
        &self,
        _db_wrapper: ProtoLevelDbWrapper,
        _done: UpdateCallback,
    ) {
        self.calls.set(self.calls.get() + 1);
    }
}

/// The fixture of `SharedProtoDatabaseTest`.
struct Fixture {
    /// The test's own queue, which gets the callbacks.
    main: TaskQueue,
    /// Another queue, which stands for the other thread of the C++ test.
    other: TaskQueue,
    db: Option<Rc<SharedProtoDatabase>>,
    cleaner: Rc<CountingCleaner>,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        let cleaner = Rc::new(CountingCleaner::default());
        let context = DbContext {
            env: Rc::new(MemoryEnv::default()),
            features: FeatureList::default(),
        };
        let histograms = Histograms::default();
        let db = SharedProtoDatabase::new(
            "client",
            PathBuf::from("/shared_db"),
            context,
            cleaner.clone(),
            histograms.clone(),
        );
        Self {
            main: TaskQueue::default(),
            other: TaskQueue::default(),
            db: Some(db),
            cleaner,
            histograms,
        }
    }

    fn db(&self) -> Rc<SharedProtoDatabase> {
        self.db.clone().expect("the database was killed")
    }

    /// Runs the queues until `done` is true. The test fails if nothing is left to
    /// run first.
    fn drive(&self, done: impl Fn() -> bool) {
        let db_queue = self.db().database_task_runner_for_testing();
        let queues = [&self.main, &self.other, &db_queue];
        for _ in 0..10_000 {
            if done() {
                return;
            }
            for queue in queues {
                queue.run_until_idle();
            }
        }
        assert!(done(), "the wait did not finish");
    }

    /// `GetClientAndWait`: asks for a client and waits for the status.
    fn get_client_and_wait(
        &self,
        db_type: ProtoDbType,
        create_if_missing: bool,
    ) -> Option<InitStatus> {
        let status = Rc::new(Cell::new(None));
        let status_out = status.clone();
        let _client = self.db().get_client_for_testing(
            db_type,
            create_if_missing,
            Box::new(move |status, migration_status| {
                assert_eq!(migration_status, NOT_ATTEMPTED);
                status_out.set(Some(status));
            }),
            self.main.clone(),
        );
        self.drive(|| status.get().is_some());
        status.get()
    }

    /// `InitDB`: posts an `Init` to the database queue. The callback gets
    /// `callback`, which runs on the test queue.
    fn init_db(
        &self,
        create_if_missing: bool,
        client_name: &str,
        callback: Box<dyn FnOnce(InitStatus, SharedDBMetadataProto_MigrationStatus)>,
    ) {
        let db = self.db();
        let main = self.main.clone();
        let client_name = client_name.to_string();
        db.database_task_runner_for_testing().post(move || {
            db.init(create_if_missing, client_name, callback, main);
        });
    }

    /// `KillDB`.
    fn kill_db(&mut self) {
        if let Some(db) = self.db.take() {
            db.shutdown();
        }
    }
}

#[test]
fn create_client_succeeds_with_create() {
    let fixture = Fixture::new();
    let status = fixture.get_client_and_wait(ProtoDbType::TestDatabase0, true);
    assert_eq!(status, Some(InitStatus::Ok));
}

#[test]
fn create_client_fails_without_create() {
    let fixture = Fixture::new();
    let status = fixture.get_client_and_wait(ProtoDbType::TestDatabase0, false);
    assert_eq!(status, Some(InitStatus::InvalidOperation));
}

#[test]
fn create_client_succeeds_without_create_if_already_created() {
    let fixture = Fixture::new();
    let status = fixture.get_client_and_wait(ProtoDbType::TestDatabase2, true);
    assert_eq!(status, Some(InitStatus::Ok));
    let status = fixture.get_client_and_wait(ProtoDbType::TestDatabase0, false);
    assert_eq!(status, Some(InitStatus::Ok));
}

#[test]
fn get_client_different_threads() {
    // The C++ asks for the client from another thread. Here `other` is the
    // other sequence: the request is made on it, and its callback runs on it.
    let fixture = Fixture::new();
    let status = fixture.get_client_and_wait(ProtoDbType::TestDatabase0, true);
    assert_eq!(status, Some(InitStatus::Ok));

    let done = Rc::new(Cell::new(None));
    let done_out = done.clone();
    let db = fixture.db();
    let other = fixture.other.clone();
    fixture.other.post(move || {
        let _client = db.get_client_for_testing(
            ProtoDbType::TestDatabase2,
            true,
            Box::new(move |status, migration_status| {
                assert_eq!(migration_status, NOT_ATTEMPTED);
                done_out.set(Some(status));
            }),
            other,
        );
    });
    fixture.drive(|| done.get().is_some());
    assert_eq!(done.get(), Some(InitStatus::Ok));
}

#[test]
fn init_not_create_db() {
    let fixture = Fixture::new();
    let result = Rc::new(Cell::new(None));
    let result_out = result.clone();
    fixture.init_db(
        false,
        "TestDatabaseUMA",
        Box::new(move |status, migration_status| {
            assert_eq!(migration_status, NOT_ATTEMPTED);
            result_out.set(Some(status));
        }),
    );
    fixture.drive(|| result.get().is_some());
    assert_eq!(result.get(), Some(InitStatus::InvalidOperation));
}

#[test]
fn init_with_different_create_if_missing() {
    let fixture = Fixture::new();
    let first = Rc::new(Cell::new(None));
    let first_out = first.clone();
    fixture.init_db(
        false,
        "TestDatabaseUMA1",
        Box::new(move |status, migration_status| {
            assert_eq!(migration_status, NOT_ATTEMPTED);
            first_out.set(Some(status));
        }),
    );
    let second = Rc::new(Cell::new(None));
    let second_out = second.clone();
    fixture.init_db(
        true,
        "TestDatabaseUMA2",
        Box::new(move |status, migration_status| {
            assert_eq!(migration_status, NOT_ATTEMPTED);
            second_out.set(Some(status));
        }),
    );
    fixture.drive(|| first.get().is_some() && second.get().is_some());
    assert_eq!(first.get(), Some(InitStatus::Ok));
    assert_eq!(second.get(), Some(InitStatus::Ok));
}

#[test]
fn test_db_destruction_after_init() {
    let mut fixture = Fixture::new();
    let result = Rc::new(Cell::new(None));
    let result_out = result.clone();
    fixture.init_db(
        true,
        "TestDatabaseUMA",
        Box::new(move |status, migration_status| {
            assert_eq!(migration_status, NOT_ATTEMPTED);
            result_out.set(Some(status));
        }),
    );
    fixture.drive(|| result.get().is_some());
    assert_eq!(result.get(), Some(InitStatus::Ok));
    fixture.kill_db();
}

#[test]
fn cancel_delete_obsolete_clients() {
    let mut fixture = Fixture::new();
    let result = Rc::new(Cell::new(None));
    let result_out = result.clone();
    fixture.init_db(
        true,
        "TestDatabaseUMA",
        Box::new(move |status, migration_status| {
            assert_eq!(migration_status, NOT_ATTEMPTED);
            result_out.set(Some(status));
        }),
    );
    fixture.drive(|| result.get().is_some());
    assert_eq!(result.get(), Some(InitStatus::Ok));

    let db_queue = fixture.db().database_task_runner_for_testing();
    fixture.kill_db();
    // The removal was cancelled, so it never runs, even after a wait.
    db_queue.run_until_idle();
    assert_eq!(fixture.cleaner.calls.get(), 0);
}

#[test]
fn delete_obsolete_clients() {
    let mut fixture = Fixture::new();
    fixture
        .db()
        .set_delete_obsolete_delay_for_testing(TimeDelta::ZERO);
    let result = Rc::new(Cell::new(None));
    let result_out = result.clone();
    fixture.init_db(
        true,
        "TestDatabaseUMA",
        Box::new(move |status, migration_status| {
            assert_eq!(migration_status, NOT_ATTEMPTED);
            assert_eq!(status, InitStatus::Ok);
            result_out.set(Some(status));
        }),
    );
    fixture.drive(|| result.get().is_some());

    // Wait for the queue of the database, so that the removal has run.
    let db_queue = fixture.db().database_task_runner_for_testing();
    db_queue.run_until_idle();
    assert_eq!(fixture.cleaner.calls.get(), 1);
    fixture.kill_db();
}

/// `RecordInitState`: a request that finds no shared database records the
/// `SharedLevelDbInitFailure` state, as the C++ does in
/// `CheckCorruptionAndRunInitCallback`. The state is `24` in the enum.
#[test]
fn init_records_the_init_state_in_the_histogram() {
    let fixture = Fixture::new();
    let result = Rc::new(Cell::new(None));
    let result_out = result.clone();
    fixture.init_db(
        false,
        "TestDatabaseUMA",
        Box::new(move |status, _migration_status| {
            result_out.set(Some(status));
        }),
    );
    fixture.drive(|| result.get().is_some());
    assert_eq!(result.get(), Some(InitStatus::InvalidOperation));
    assert_eq!(
        fixture.histograms.samples(SHARED_DB_INIT_STATUS_HISTOGRAM),
        vec![ProtoDatabaseInitState::SharedLevelDbInitFailure as i64],
    );
}
