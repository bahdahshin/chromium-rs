// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_client.h`.

use std::sync::Arc;

use chromium_base::time::Time;
use components_history_s1::history_backend_client::HistoryBackendClient;
use sql_s1::init_status::InitStatus;
use url_s2::gurl::GURL;

/// `history::CanAddURLCallback`: decides whether a URL is added to history. It
/// must be safe to call from any thread, so it is `Send` and `Sync`.
pub type CanAddURLCallback = Arc<dyn Fn(&GURL) -> bool + Send + Sync>;

/// `history::HistoryClient`: the operations of the history service that
/// depend on the embedder, such as Chrome.
pub trait HistoryClient {
    /// `history::HistoryService`, which is defined in another slice.
    type HistoryService: ?Sized;

    /// Called upon the creation of the `HistoryService`.
    fn on_history_service_created(&mut self, history_service: &mut Self::HistoryService);

    /// Returns true if the embedder defers the `HistoryBackend` initialization
    /// during startup, and guarantees that
    /// `HistoryService::EnsureBackendInitScheduled()` runs once startup
    /// completes.
    fn can_defer_backend_init(&self) -> bool;

    /// Called before the `HistoryService` is shut down.
    fn shutdown(&mut self);

    /// Returns a callback that decides whether a URL is added to history.
    fn get_thread_safe_can_add_url_callback(&self) -> CanAddURLCallback;

    /// Notifies the embedder that there was a problem reading the database.
    /// `diagnostics` is the text that the embedder shows.
    fn notify_profile_error(&mut self, init_status: InitStatus, diagnostics: &str);

    /// Returns a new `HistoryBackendClient`.
    fn create_backend_client(&mut self) -> Box<dyn HistoryBackendClient>;

    /// Updates the last used `time` of the bookmark with `bookmark_node_id`.
    fn update_bookmark_last_used_time(&mut self, bookmark_node_id: i64, time: Time);
}
