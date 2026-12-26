// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_engine_event_listener.h`.

use chromium_base::time::Time;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s2::engine::sync_protocol_error::SyncProtocolError;

/// The events that the sync engine sends to its listeners.
///
/// The C++ `SyncCycleEvent` is not ported by any crate. It is an associated
/// type here.
pub trait SyncEngineEventListener {
    /// The C++ `SyncCycleEvent`.
    type SyncCycleEvent;

    /// Sent at various points during the sync cycle.
    fn on_sync_cycle_event(&mut self, event: &Self::SyncCycleEvent);

    /// Sent when an actionable error is received. The listeners work out the
    /// action to take from the error.
    fn on_actionable_protocol_error(&mut self, error: &SyncProtocolError);

    /// Sent when the scheduler waits before the next request, because the server
    /// throttled sync or sync backed off after a failed request.
    fn on_retry_time_changed(&mut self, retry_time: Time);

    /// Sent when types are throttled or unthrottled.
    fn on_throttled_types_changed(&mut self, throttled_types: DataTypeSet);

    /// Sent when types are backed off or unbacked off.
    fn on_backed_off_types_changed(&mut self, backed_off_types: DataTypeSet);

    /// Sent when the server requests a migration.
    fn on_migration_requested(&mut self, migration_types: DataTypeSet);

    /// Sent when sync communicates with the server.
    fn on_protocol_event(&mut self, event: &dyn ProtocolEvent);
}
