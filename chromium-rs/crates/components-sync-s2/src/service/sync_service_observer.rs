// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/sync_service_observer.h` and `.cc`.
//!
//! The C++ `SyncService` class is not in this slice. The trait takes it as the
//! associated type `SyncService`.

/// `SyncServiceObserver`: an observer that is notified whenever any state in
/// the sync service changes. The observers must be removed before the service
/// shuts down. An observer that cannot do that implements
/// [`SyncServiceObserver::on_sync_shutdown`].
pub trait SyncServiceObserver {
    /// `SyncService`.
    type SyncService: ?Sized;

    /// Called when one of these events happens: the service initialized, the
    /// sync servers are unavailable, credentials are in flight, the configuration
    /// started or ended, sync shut down, a sync error happened, or the encryption
    /// changed. Observers query the service to find out what happened.
    fn on_state_changed(&self, _sync: &Self::SyncService) {}

    /// Called when a sync cycle completed. By default it calls
    /// [`SyncServiceObserver::on_state_changed`].
    fn on_sync_cycle_completed(&self, sync: &Self::SyncService) {
        self.on_state_changed(sync);
    }

    /// Called when the sync service is shut down permanently, so that the
    /// longer-lived observers can drop their references to it.
    fn on_sync_shutdown(&self, sync: &Self::SyncService);
}
