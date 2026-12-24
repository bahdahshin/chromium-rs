// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `DriveFsSearchQueryDelegate`: what a search query needs from its owner.

use crate::mojom::QueryParameters;
use crate::search_query::SearchQueryRemote;

/// Delegate for `DriveFsSearchQuery`. The query holds it weakly, so the
/// delegate can be dropped while a query is still alive.
pub trait DriveFsSearchQueryDelegate {
    /// Whether the device is offline. Used to change non-local queries to be
    /// local only.
    fn is_offline(&mut self) -> bool;

    /// Called when a cloud-only, shared-with-me, no-text, no-title query
    /// successfully fetches a page. Used for updating the "shared with me"
    /// cache.
    fn update_last_shared_with_me_response(&mut self);

    /// Whether the last "shared with me" query within the TTL is cached. Used
    /// to change the source of a cloud-only, shared-with-me, no-text, no-title
    /// query to local only.
    fn within_query_cache_ttl(&mut self) -> bool;

    /// Starts a query with the given parameters and returns the remote end the
    /// query uses. This stands in for binding a `PendingReceiver` in
    /// `mojom::DriveFs::StartSearchQuery`.
    fn start_mojo_search_query(
        &mut self,
        query_params: QueryParameters,
    ) -> Box<dyn SearchQueryRemote>;
}
