// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/sync_manager_factory.h` and `.cc`.
//!
//! The C++ factory returns a `std::unique_ptr<SyncManager>`. This port returns
//! the `Rc<RefCell<SyncManagerImpl>>` that [`SyncManagerImpl::new`] returns,
//! because the sync manager is used through the concrete type in this crate.

use std::cell::RefCell;
use std::rc::Rc;

use crate::sync_manager_impl::{NetworkConnectionTrackerPort, SyncManagerImpl};

/// `SyncManagerFactory`: creates the sync managers of the engine.
pub struct SyncManagerFactory {
    network_connection_tracker: Rc<RefCell<dyn NetworkConnectionTrackerPort>>,
    /// The value of the feature `kSyncUsePropagatedAccessToken`, which the
    /// managers read.
    use_propagated_access_token: bool,
}

impl SyncManagerFactory {
    /// `SyncManagerFactory(network_connection_tracker)`.
    pub fn new(
        network_connection_tracker: Rc<RefCell<dyn NetworkConnectionTrackerPort>>,
        use_propagated_access_token: bool,
    ) -> Self {
        Self {
            network_connection_tracker,
            use_propagated_access_token,
        }
    }

    /// `CreateSyncManager(name)`: a manager that is not initialized yet.
    pub fn create_sync_manager(&self, name: &str) -> Rc<RefCell<SyncManagerImpl>> {
        SyncManagerImpl::new(
            name,
            self.network_connection_tracker.clone(),
            self.use_propagated_access_token,
        )
    }
}
