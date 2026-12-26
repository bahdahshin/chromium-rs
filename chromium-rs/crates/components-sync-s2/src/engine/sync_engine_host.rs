// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_engine_host.h`.

use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::engine::connection_status::ConnectionStatus;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;

use super::sync_protocol_error::SyncProtocolError;

/// `SyncEngineHost`: the interface that a sync engine uses to talk to the
/// entity that created it. It is an observer, except that the engine always has
/// exactly one host.
pub trait SyncEngineHost {
    /// The snapshot of a sync cycle. The C++ `SyncCycleSnapshot` is not in
    /// this slice.
    type CycleSnapshot;

    /// The engine has completed initialization and can accept and process
    /// changes. If `success` is false, initialization could not be completed and
    /// should be retried.
    fn on_engine_initialized(&mut self, success: bool, is_first_time_sync_configure: bool);

    /// The engine queried the server recently and received some updates.
    fn on_sync_cycle_completed(&mut self, snapshot: &Self::CycleSnapshot);

    /// Informs the host of a network event. These notifications are disabled by
    /// default and must be enabled through an explicit request to the engine.
    fn on_protocol_event(&mut self, event: &dyn ProtocolEvent);

    /// The status of the connection to the sync server has changed.
    fn on_connection_status_change(&mut self, status: ConnectionStatus);

    /// Called to perform migration of `types`.
    fn on_migration_needed_for_types(&mut self, types: DataTypeSet);

    /// Called when the sync cycle returns a user-actionable error.
    fn on_actionable_protocol_error(&mut self, error: &SyncProtocolError);

    /// Called when the set of backed off types is changed.
    fn on_backed_off_types_changed(&mut self);

    /// Called when invalidations are enabled or disabled.
    fn on_invalidation_status_changed(&mut self);

    /// Called when there are new data types with pending invalidations.
    fn on_new_invalidated_data_types(&mut self);

    /// Called to get an access token from the host. The host calls `callback`
    /// with the token.
    fn fetch_access_token(&mut self, callback: Box<dyn FnOnce(AccessTokenInfo)>);
}
