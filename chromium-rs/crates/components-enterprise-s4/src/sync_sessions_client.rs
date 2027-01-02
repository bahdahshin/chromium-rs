// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync_sessions/sync_sessions_client.h` and `.cc`: the
//! interface through which the sync sessions data type reaches its services.
//!
//! The services are associated types, because their classes are in other
//! slices. The `.cc` only has the constructor and destructor, which Rust does
//! not need.

use std::rc::{Rc, Weak};

use url_s2::gurl::GURL;

/// `sync_sessions::SyncSessionsClient`.
pub trait SyncSessionsClient {
    /// `sync_sessions::SessionSyncPrefs`.
    type SessionSyncPrefs: ?Sized;
    /// `syncer::RepeatingDataTypeStoreFactory`.
    type StoreFactory;
    /// `sync_sessions::SyncedWindowDelegatesGetter`.
    type SyncedWindowDelegatesGetter: ?Sized;
    /// `sync_sessions::LocalSessionEventRouter`.
    type LocalSessionEventRouter: ?Sized;

    /// The display name of the session with `session_tag`, from DEVICE_INFO.
    /// If it is `Some`, it replaces the session name in SESSIONS. If it is
    /// `None`, the original name is used.
    fn get_session_display_name_from_device_info(&self, session_tag: &str) -> Option<String>;

    /// The sync prefs, or `None` if the client has none.
    fn get_session_sync_prefs(&self) -> Option<&Self::SessionSyncPrefs>;

    fn get_store_factory(&self) -> Self::StoreFactory;

    /// Clears all on-demand favicons, which were downloaded for synced history.
    fn clear_all_on_demand_favicons(&self);

    /// Whether `url` is worth syncing. Most URLs are. Invalid URLs, files and
    /// chrome-internal pages are not.
    fn should_sync_url(&self, url: &GURL) -> bool;

    /// Whether `cache_guid` is the local device's current cache GUID, or one
    /// that was used in the past.
    fn is_recent_local_cache_guid(&self, cache_guid: &str) -> bool;

    /// The window delegates getter, or `None`.
    fn get_synced_window_delegates_getter(&self) -> Option<&Self::SyncedWindowDelegatesGetter>;

    /// The event router that the embedder customizes, or `None`.
    fn get_local_session_event_router(&self) -> Option<&Self::LocalSessionEventRouter>;

    /// Vends a weak pointer to the implementer, which holds the `Rc`.
    fn as_weak_ptr(self: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized,
    {
        Rc::downgrade(self)
    }
}
