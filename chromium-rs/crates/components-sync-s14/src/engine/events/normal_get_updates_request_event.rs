// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/events/normal_get_updates_request_event.h` and `.cc`.

use std::sync::Arc;

use chromium_base::time::{Clock, Time};
use chromium_base::value::Dict;
use chromium_proto::components::sync::protocol::sync::ClientToServerMessage;
use components_sync_base_2::data_type::{data_type_set_to_debug_string, DataTypeSet};
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s4::engine::cycle::nudge_tracker::NudgeTracker;
use components_sync_s5::proto_value_conversions::{
    client_to_server_message_to_value, ProtoValueConversionOptions, UniquePositionDebugString,
};

use super::commit_request_event::dict_of;

/// `NormalGetUpdatesRequestEvent`: a normal-mode GetUpdates request to the
/// server.
#[derive(Clone)]
pub struct NormalGetUpdatesRequestEvent {
    timestamp: Time,
    nudged_types: DataTypeSet,
    notified_types: DataTypeSet,
    refresh_requested_types: DataTypeSet,
    request: ClientToServerMessage,
    positions: Arc<dyn UniquePositionDebugString + Send + Sync>,
}

impl NormalGetUpdatesRequestEvent {
    /// `NormalGetUpdatesRequestEvent(timestamp, nudge_tracker, request)`: takes
    /// the types from `nudge_tracker`.
    pub fn from_nudge_tracker<C: Clock + Clone>(
        timestamp: Time,
        nudge_tracker: &NudgeTracker<C>,
        request: ClientToServerMessage,
        positions: Arc<dyn UniquePositionDebugString + Send + Sync>,
    ) -> Self {
        Self::new(
            timestamp,
            nudge_tracker.get_nudged_types(),
            nudge_tracker.get_notified_types(),
            nudge_tracker.get_refresh_requested_types(),
            request,
            positions,
        )
    }

    /// `NormalGetUpdatesRequestEvent(timestamp, nudged, notified, refresh,
    /// request)`.
    pub fn new(
        timestamp: Time,
        nudged_types: DataTypeSet,
        notified_types: DataTypeSet,
        refresh_requested_types: DataTypeSet,
        request: ClientToServerMessage,
        positions: Arc<dyn UniquePositionDebugString + Send + Sync>,
    ) -> Self {
        Self {
            timestamp,
            nudged_types,
            notified_types,
            refresh_requested_types,
            request,
            positions,
        }
    }
}

impl ProtocolEvent for NormalGetUpdatesRequestEvent {
    fn clone_event(&self) -> Box<dyn ProtocolEvent> {
        Box::new(self.clone())
    }

    fn timestamp(&self) -> Time {
        self.timestamp
    }

    fn event_type(&self) -> String {
        "Normal GetUpdate request".to_owned()
    }

    fn details(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        if !self.nudged_types.empty() {
            lines.push(format!(
                "Nudged types: {}",
                data_type_set_to_debug_string(self.nudged_types)
            ));
        }
        if !self.notified_types.empty() {
            lines.push(format!(
                "Notified types: {}",
                data_type_set_to_debug_string(self.notified_types)
            ));
        }
        if !self.refresh_requested_types.empty() {
            lines.push(format!(
                "Refresh requested types: {}",
                data_type_set_to_debug_string(self.refresh_requested_types)
            ));
        }
        lines.join("\n")
    }

    fn proto_message(&self, include_specifics: bool) -> Dict {
        let options = ProtoValueConversionOptions {
            include_specifics,
            include_full_get_update_triggers: false,
        };
        dict_of(client_to_server_message_to_value(
            &self.request,
            options,
            self.positions.as_ref(),
        ))
    }
}
