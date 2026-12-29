// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/shared_proto_database_provider.{h,cc}`.
//!
//! The C++ `SharedProtoDatabase` class is not in any crate. Its interface is
//! the trait [`SharedProtoDatabase`] below, with the calls that the provider
//! makes.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::leveldb_proto::public::proto_database_provider::GetSharedDbInstance;

/// `leveldb_proto::SharedProtoDatabase`. Shared by all the clients of one
/// profile. `Shutdown` and the delete delay for tests are the calls that
/// `ProtoDatabaseProvider` makes.
pub trait SharedProtoDatabase {
    /// `SharedProtoDatabase::Shutdown`.
    fn shutdown(&self);

    /// `SharedProtoDatabase::SetDeleteObsoleteDelayForTesting`.
    fn set_delete_obsolete_delay_for_testing(&self, delay: TimeDelta);
}

/// `SharedProtoDatabaseProvider::GetSharedDBInstanceCallback`.
pub type GetSharedDbInstanceCallback = Box<dyn FnOnce(Rc<dyn SharedProtoDatabase>)>;

/// Helper that a shared database client uses to reach the main provider. It is
/// made for each request. `client_task_queue` is the queue of the main
/// provider, so the weak reference is always checked on the right sequence.
pub struct SharedProtoDatabaseProvider {
    client_task_queue: TaskQueue,
    provider: Weak<dyn GetSharedDbInstance>,
}

impl SharedProtoDatabaseProvider {
    /// `SharedProtoDatabaseProvider::SharedProtoDatabaseProvider`. The C++
    /// constructor is private to its friend, the main provider.
    pub(crate) fn new(
        client_task_queue: TaskQueue,
        provider: Weak<dyn GetSharedDbInstance>,
    ) -> Self {
        SharedProtoDatabaseProvider {
            client_task_queue,
            provider,
        }
    }

    /// `SharedProtoDatabaseProvider::GetDBInstance`. The request runs on the
    /// client queue. If the main provider is gone, the request and the callback
    /// are dropped, as a `WeakPtr`-bound call does in C++.
    pub fn get_db_instance(
        &self,
        callback: GetSharedDbInstanceCallback,
        callback_task_queue: TaskQueue,
    ) {
        let provider = self.provider.clone();
        let _task = self.client_task_queue.post(move || {
            if let Some(provider) = provider.upgrade() {
                provider.get_shared_db_instance(callback, callback_task_queue);
            }
        });
    }
}
