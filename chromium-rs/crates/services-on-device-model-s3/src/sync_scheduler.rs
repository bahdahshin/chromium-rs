// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/sync_scheduler.h`.
//!
//! `SyncScheduler` is an interface. The C++ class `SyncSchedulerImpl` is not
//! ported in this crate, so only the interface is here.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_sync_base_2::data_type::{DataType, DataTypeSet};
use net_base_s5::network_change_notifier::ConnectionType;

use crate::sync_cycle::Delegate;

/// `SyncScheduler::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `CONFIGURATION_MODE`: the scheduler runs configuration cycles.
    ConfigurationMode,
    /// `NORMAL_MODE`: the scheduler runs normal nudges and polls.
    NormalMode,
}

/// `SyncScheduler`: schedules sync cycles. It is also the delegate of the
/// cycles that it starts, as `SyncCycle::Delegate` is its base class.
pub trait SyncScheduler: Delegate {
    /// `Start(mode, last_poll_time)`.
    fn start(&mut self, mode: Mode, last_poll_time: Time);

    /// `ScheduleConfiguration(origin, types_to_download, ready_task)`. The
    /// `ready_task` runs when the configuration cycle is done.
    fn schedule_configuration(
        &mut self,
        origin: SyncEnums_GetUpdatesOrigin,
        types_to_download: DataTypeSet,
        ready_task: Box<dyn FnOnce()>,
    );

    /// `Stop()`.
    fn stop(&mut self);

    /// `ScheduleLocalNudge(type)`.
    fn schedule_local_nudge(&mut self, data_type: DataType);

    /// `ScheduleLocalRefreshRequest(types)`.
    fn schedule_local_refresh_request(&mut self, types: DataTypeSet);

    /// `ScheduleInvalidationNudge(type)`.
    fn schedule_invalidation_nudge(&mut self, data_type: DataType);

    /// `ScheduleInitialSyncNudge(data_type)`.
    fn schedule_initial_sync_nudge(&mut self, data_type: DataType);

    /// `SetNotificationsEnabled(notifications_enabled)`.
    fn set_notifications_enabled(&mut self, notifications_enabled: bool);

    /// `OnCredentialsUpdated()`.
    fn on_credentials_updated(&mut self);

    /// `OnConnectionStatusChange(type)`.
    fn on_connection_status_change(&mut self, connection_type: ConnectionType);

    /// `SetHasPendingInvalidations(type, has_pending_invalidations)`.
    fn set_has_pending_invalidations(
        &mut self,
        data_type: DataType,
        has_pending_invalidations: bool,
    );
}
