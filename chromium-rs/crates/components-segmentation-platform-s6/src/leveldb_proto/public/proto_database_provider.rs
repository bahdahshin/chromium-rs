// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/public/proto_database_provider.{h,cc}`.
//!
//! `ProtoDatabaseProvider` gives out the proto databases of one profile
//! directory. The C++ builds `ProtoDatabaseImpl` and `SharedProtoDatabase`
//! objects, and neither is in any crate. They come from a
//! [`ProtoDatabaseFactory`], which the caller supplies.
//!
//! Differences from the C++:
//! - The constructor takes the queue of the client, which the C++ reads as the
//!   current sequence.
//! - `GetUniqueDB` is a method, because it needs the factory. The C++ is static.
//! - The shared database is shared through `Rc`, and is not locked. The
//!   provider runs on one thread.
//! - A database in memory uses `GetUniqueDB`. The C++ logs an error first, which
//!   this port does not do.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_history_s1::proto_database::{ProtoDatabase, SimpleOptions};
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use crate::leveldb_proto::internal::shared_proto_database_provider::{
    GetSharedDbInstanceCallback, SharedProtoDatabase, SharedProtoDatabaseProvider,
};

/// `kSharedProtoDatabaseClientName`.
const SHARED_PROTO_DATABASE_CLIENT_NAME: &str = "SharedProtoDB";
/// `kSharedProtoDatabaseDirectory`.
const SHARED_PROTO_DATABASE_DIRECTORY: &str = "shared_proto_db";

/// A proto database, as `ProtoDatabase<P, T>` is in C++, with the read options
/// and the database options of this port.
pub type BoxedProtoDatabase<P, T> =
    Box<dyn ProtoDatabase<P, T, ReadOptions = (), DbOptions = SimpleOptions>>;

/// The constructors of the classes that the provider needs and that no crate
/// has: `ProtoDatabaseImpl<P, T>` and `SharedProtoDatabase`.
pub trait ProtoDatabaseFactory {
    /// `ProtoDatabaseImpl<P, T>(db_type, db_dir, task_runner)` with no shared
    /// provider.
    fn unique_db<P: 'static, T: 'static>(
        &self,
        db_type: ProtoDbType,
        db_dir: PathBuf,
        task_queue: TaskQueue,
    ) -> BoxedProtoDatabase<P, T>;

    /// `ProtoDatabaseImpl<P, T>(db_type, db_dir, task_runner, shared)`.
    fn shared_db<P: 'static, T: 'static>(
        &self,
        db_type: ProtoDbType,
        unique_db_dir: PathBuf,
        task_queue: TaskQueue,
        shared: SharedProtoDatabaseProvider,
    ) -> BoxedProtoDatabase<P, T>;

    /// `new SharedProtoDatabase(client_name, db_dir)`.
    fn shared_proto_database(
        &self,
        client_name: &str,
        db_dir: PathBuf,
    ) -> Rc<dyn SharedProtoDatabase>;
}

/// The state of a provider. It is shared with the [`SharedProtoDatabaseProvider`]
/// helpers through a `Weak` reference.
pub struct ProtoDatabaseProviderState<F: ProtoDatabaseFactory> {
    profile_dir: PathBuf,
    is_in_memory: bool,
    factory: F,
    client_task_queue: TaskQueue,
    db: RefCell<Option<Rc<dyn SharedProtoDatabase>>>,
}

/// The internal interface that [`SharedProtoDatabaseProvider`] calls, as the
/// C++ `ProtoDatabaseProvider::GetSharedDBInstance` is private to its friends.
pub trait GetSharedDbInstance {
    /// `ProtoDatabaseProvider::GetSharedDBInstance`. Creates the shared
    /// database if needed, and gives it to the callback on `callback_task_queue`.
    fn get_shared_db_instance(
        &self,
        callback: GetSharedDbInstanceCallback,
        callback_task_queue: TaskQueue,
    );
}

impl<F: ProtoDatabaseFactory> GetSharedDbInstance for ProtoDatabaseProviderState<F> {
    fn get_shared_db_instance(
        &self,
        callback: GetSharedDbInstanceCallback,
        callback_task_queue: TaskQueue,
    ) {
        let db = {
            let mut db = self.db.borrow_mut();
            db.get_or_insert_with(|| {
                self.factory.shared_proto_database(
                    SHARED_PROTO_DATABASE_CLIENT_NAME,
                    self.profile_dir.join(SHARED_PROTO_DATABASE_DIRECTORY),
                )
            })
            .clone()
        };
        let _task = callback_task_queue.post(move || callback(db));
    }
}

impl<F: ProtoDatabaseFactory> Drop for ProtoDatabaseProviderState<F> {
    fn drop(&mut self) {
        // ~ProtoDatabaseProvider: shuts down the shared database.
        if let Some(db) = self.db.borrow().as_ref() {
            db.shutdown();
        }
    }
}

/// Class that provides instances of ProtoDatabase tied to the current profile
/// directory.
pub struct ProtoDatabaseProvider<F: ProtoDatabaseFactory + 'static> {
    state: Rc<ProtoDatabaseProviderState<F>>,
}

impl<F: ProtoDatabaseFactory + 'static> ProtoDatabaseProvider<F> {
    /// `ProtoDatabaseProvider::ProtoDatabaseProvider`. `client_task_queue` is
    /// the queue that all the requests of the shared database run on.
    pub fn new(
        profile_dir: PathBuf,
        is_in_memory: bool,
        factory: F,
        client_task_queue: TaskQueue,
    ) -> Self {
        ProtoDatabaseProvider {
            state: Rc::new(ProtoDatabaseProviderState {
                profile_dir,
                is_in_memory,
                factory,
                client_task_queue,
                db: RefCell::new(None),
            }),
        }
    }

    /// `ProtoDatabaseProvider::GetUniqueDB`. Retrieves a unique database in
    /// `db_dir`. `db_type` is used to record metrics. The operations run on
    /// `task_queue`. Use it only for data that is not tied to a profile.
    pub fn get_unique_db<P: 'static, T: 'static>(
        &self,
        db_type: ProtoDbType,
        db_dir: PathBuf,
        task_queue: TaskQueue,
    ) -> BoxedProtoDatabase<P, T> {
        self.state
            .factory
            .unique_db::<P, T>(db_type, db_dir, task_queue)
    }

    /// `ProtoDatabaseProvider::GetDB`. The database shares the profile's
    /// shared database, unless the provider is in memory. An in-memory
    /// provider gives a unique database, with no directory.
    pub fn get_db<P: 'static, T: 'static>(
        &self,
        db_type: ProtoDbType,
        unique_db_dir: PathBuf,
        task_queue: TaskQueue,
    ) -> BoxedProtoDatabase<P, T> {
        if self.state.is_in_memory {
            return self.get_unique_db::<P, T>(db_type, PathBuf::new(), task_queue);
        }
        let provider: Weak<dyn GetSharedDbInstance> =
            Rc::downgrade(&self.state) as Weak<dyn GetSharedDbInstance>;
        let shared =
            SharedProtoDatabaseProvider::new(self.state.client_task_queue.clone(), provider);
        self.state
            .factory
            .shared_db::<P, T>(db_type, unique_db_dir, task_queue, shared)
    }

    /// `ProtoDatabaseProvider::SetSharedDBDeleteObsoleteDelayForTesting`. Does
    /// nothing if the shared database has not been created.
    pub fn set_shared_db_delete_obsolete_delay_for_testing(&self, delay: TimeDelta) {
        if let Some(db) = self.state.db.borrow().as_ref() {
            db.set_delete_obsolete_delay_for_testing(delay);
        }
    }
}
