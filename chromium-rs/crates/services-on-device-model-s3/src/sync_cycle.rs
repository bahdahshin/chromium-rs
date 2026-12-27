// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/cycle/sync_cycle.h` and `sync_cycle.cc`.
//!
//! A [`SyncCycle`] is one attempt to synchronize the local store with the
//! sync server. It borrows the cycle context and the delegate, as the C++ does
//! with raw pointers that outlive the cycle.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use chromium_proto::wire::Message;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::data_type::{DataType, DataTypeSet};
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s10::engine::sync_cycle_event::{EventCause, SyncCycleEvent};
use components_sync_s12::cycle::sync_cycle_context::SyncCycleContext;
use components_sync_s2::engine::sync_protocol_error::SyncProtocolError;
use components_sync_s2::engine::update_handler::UpdateHandler;
use components_sync_s4::engine::cycle::status_controller::StatusController;
use components_sync_s7::base::progress_marker_map::ProgressMarkerMap;
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use components_sync_s7::engine::net::server_connection_manager::PostBufferTransport;

/// `SyncCycle::Delegate`: services the events of a cycle that need an action
/// for the whole client, not only a record in the cycle state.
///
/// The C++ delegate is shared by every cycle through a raw pointer, and its
/// methods are not const. Here the methods take `&self`, so that a cycle can
/// read it while it holds the snapshot. An implementation that changes state
/// uses interior mutability.
pub trait Delegate {
    /// `OnThrottled`: the client was throttled and must stop syncing until the
    /// throttle expires.
    fn on_throttled(&self, throttle_duration: TimeDelta);

    /// `OnTypesThrottled`: some types were throttled.
    fn on_types_throttled(&self, types: DataTypeSet, throttle_duration: TimeDelta);

    /// `OnTypesBackedOff`: some types were backed off.
    fn on_types_backed_off(&self, types: DataTypeSet);

    /// `IsAnyThrottleOrBackoff`: whether syncing is silenced at this moment.
    fn is_any_throttle_or_backoff(&self) -> bool;

    /// `OnReceivedPollIntervalUpdate`: the server changed the poll interval.
    fn on_received_poll_interval_update(&self, new_interval: TimeDelta);

    /// `OnReceivedCustomNudgeDelays`: the server changed some nudge delays.
    fn on_received_custom_nudge_delays(&self, nudge_delays: &BTreeMap<DataType, TimeDelta>);

    /// `OnSyncProtocolError`: the server sent an error.
    fn on_sync_protocol_error(&self, sync_protocol_error: &SyncProtocolError);

    /// `OnReceivedMigrationRequest`: the server asked for a migration of types.
    fn on_received_migration_request(&self, types: DataTypeSet);

    /// `OnReceivedQuotaParamsForExtensionTypes`. An empty option means the
    /// client-side default.
    fn on_received_quota_params_for_extension_types(
        &self,
        max_tokens: Option<i32>,
        refill_interval: Option<TimeDelta>,
        depleted_quota_nudge_delay: Option<TimeDelta>,
    );
}

/// `SyncCycle`: the state of one sync cycle. A cycle is not reused: each cycle
/// starts with a new one.
pub struct SyncCycle<'c, 'a, 'd, T: PostBufferTransport> {
    /// `context_`: outlives the cycle.
    context: &'c mut SyncCycleContext<'a, T>,
    /// `delegate_`: never absent.
    delegate: &'d dyn Delegate,
    /// `access_token_info_`.
    access_token_info: AccessTokenInfo,
    /// `status_controller_`.
    status_controller: StatusController,
}

impl<'c, 'a, 'd, T: PostBufferTransport> SyncCycle<'c, 'a, 'd, T> {
    /// `SyncCycle(context, delegate, access_token_info)`.
    pub fn new(
        context: &'c mut SyncCycleContext<'a, T>,
        delegate: &'d dyn Delegate,
        access_token_info: AccessTokenInfo,
    ) -> Self {
        SyncCycle {
            context,
            delegate,
            access_token_info,
            status_controller: StatusController::new(),
        }
    }

    /// `TakeSnapshot()`: a read-only copy of the cycle state, with an unknown
    /// origin.
    pub fn take_snapshot(&self) -> SyncCycleSnapshot {
        self.take_snapshot_with_origin(SyncEnums_GetUpdatesOrigin::UNKNOWN_ORIGIN)
    }

    /// `TakeSnapshotWithOrigin(get_updates_origin)`.
    pub fn take_snapshot_with_origin(
        &self,
        get_updates_origin: SyncEnums_GetUpdatesOrigin,
    ) -> SyncCycleSnapshot {
        let registry = self.context.data_type_registry();
        let mut download_progress_markers = ProgressMarkerMap::new();
        for data_type in DataTypeSet::all().iter() {
            // Copy the handle out, so that the registry is not borrowed while
            // the marker is read.
            let update_handler = registry.borrow().get_update_handler(data_type);
            let Some(update_handler) = update_handler else {
                continue;
            };
            let progress_marker = update_handler.borrow().get_download_progress().encode();
            download_progress_markers.insert(data_type, progress_marker);
        }

        let has_unsynced_items = registry.borrow().has_unsynced_items();
        SyncCycleSnapshot::with_values(
            self.context.birthday().to_owned(),
            self.context.bag_of_chips().as_bytes().to_vec(),
            self.status_controller.model_neutral_state().clone(),
            download_progress_markers,
            self.delegate.is_any_throttle_or_backoff(),
            self.status_controller.num_server_conflicts(),
            self.context.notifications_enabled(),
            self.status_controller.sync_start_time(),
            self.status_controller.poll_finish_time(),
            get_updates_origin,
            self.context.poll_interval(),
            has_unsynced_items,
        )
    }

    /// `SendSyncCycleEndEventNotification(get_updates_origin)`: sends the
    /// `SYNC_CYCLE_ENDED` event with a snapshot to every listener.
    pub fn send_sync_cycle_end_event_notification(
        &mut self,
        get_updates_origin: SyncEnums_GetUpdatesOrigin,
    ) {
        let mut event = SyncCycleEvent::new(EventCause::SyncCycleEnded);
        event.snapshot = self.take_snapshot_with_origin(get_updates_origin);
        for observer in self.context.listeners().iter_mut() {
            observer.on_sync_cycle_event(&event);
        }
    }

    /// `SendEventNotification(cause)`: sends an event with a snapshot to every
    /// listener.
    pub fn send_event_notification(&mut self, cause: EventCause) {
        let mut event = SyncCycleEvent::new(cause);
        event.snapshot = self.take_snapshot();
        for observer in self.context.listeners().iter_mut() {
            observer.on_sync_cycle_event(&event);
        }
    }

    /// `SendProtocolEvent(event)`: forwards a protocol event to every listener.
    pub fn send_protocol_event(&mut self, event: &dyn ProtocolEvent) {
        for observer in self.context.listeners().iter_mut() {
            observer.on_protocol_event(event);
        }
    }

    /// `context()`.
    pub fn context(&self) -> &SyncCycleContext<'a, T> {
        self.context
    }

    /// `context()` for a mutable caller: the cycle context is borrowed
    /// mutably, as the C++ mutates it through the same pointer.
    pub fn context_mut(&mut self) -> &mut SyncCycleContext<'a, T> {
        self.context
    }

    /// `delegate()`.
    pub fn delegate(&self) -> &'d dyn Delegate {
        self.delegate
    }

    /// `status_controller()`.
    pub fn status_controller(&self) -> &StatusController {
        &self.status_controller
    }

    /// `mutable_status_controller()`.
    pub fn mutable_status_controller(&mut self) -> &mut StatusController {
        &mut self.status_controller
    }

    /// `access_token_info()`.
    pub fn access_token_info(&self) -> &AccessTokenInfo {
        &self.access_token_info
    }
}
