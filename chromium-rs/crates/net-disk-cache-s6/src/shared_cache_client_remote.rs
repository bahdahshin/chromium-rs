// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/shared_cache_client_remote.h`.

/// `disk_cache::SharedCacheClientRemote`: the calls that the cache makes to a
/// remote client of the shared cache.
pub trait SharedCacheClientRemote {
    /// The read-only file set of the isolated cache database
    /// (`sqlite_vfs::PendingFileSet`). That type is in no crate yet, so the
    /// implementor names it.
    type PendingFileSet;

    /// Sends the read-only file set for the isolated cache database to the
    /// remote client, allowing it to initialize its local database connection.
    /// `set_disconnect_handler` must be called before `initialize`.
    fn initialize(&mut self, pending_file_set: Self::PendingFileSet);

    /// Notifies the remote client that new resources matching the given URL
    /// hashes have been added to the shared cache.
    fn on_resources_added(&mut self, new_hashes: &[u32]);

    /// Sets the disconnect handler that is invoked when the remote client
    /// connection is severed. Must be called before `initialize`.
    fn set_disconnect_handler(&mut self, disconnect_handler: Box<dyn FnOnce()>);
}
