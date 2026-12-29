// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/sync_engine_factory.h`.

use components_signin_s1::gaia_id_hash::GaiaIdHash;

/// `SyncEngineFactory`.
pub trait SyncEngineFactory {
    /// `SyncEngine`: the engine that the factory creates. The class is not in
    /// any crate yet, so the caller names it.
    type SyncEngine;
    /// `SyncInvalidationsService`, which the engine uses.
    type SyncInvalidationsService;

    /// `CreateSyncEngine`: an engine for the account `gaia_id_hash`. `name` is
    /// for logs only.
    fn create_sync_engine(
        &mut self,
        name: &str,
        gaia_id_hash: &GaiaIdHash,
        sync_invalidation_service: &mut Self::SyncInvalidationsService,
    ) -> Box<Self::SyncEngine>;

    /// `HasTransportDataIncludingFirstSync`: whether the local transport data
    /// shows that an engine has initialized before. It also shows that the
    /// client reached the server at least once.
    fn has_transport_data_including_first_sync(&mut self, gaia_id_hash: &GaiaIdHash) -> bool;

    /// `CleanupOnDisableSync`: removes leftover sync data, when sync is disabled
    /// while no engine exists.
    fn cleanup_on_disable_sync(&mut self);

    /// `ClearTransportDataForAccount`: clears the local transport data (cache
    /// GUID and the like) of the account.
    fn clear_transport_data_for_account(&mut self, gaia_id_hash: &GaiaIdHash);
}
