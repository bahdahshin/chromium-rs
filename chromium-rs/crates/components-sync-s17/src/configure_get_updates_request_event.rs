// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ConfigureGetUpdatesRequestEvent`, from
//! `components/sync/engine/events/configure_get_updates_request_event.h` and `.cc`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::sync::protocol::sync::ClientToServerMessage;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s5::proto_value_conversions::{
    client_to_server_message_to_value, ProtoValueConversionOptions,
};
use components_sync_s8::proto_enum_conversions::ProtoEnumToString;

use crate::protocol_debug::PositionDebugStrings;

/// `ConfigureGetUpdatesRequestEvent`: the initial GetUpdates of a
/// configuration, and the reason for it.
#[derive(Clone, Debug)]
pub struct ConfigureGetUpdatesRequestEvent {
    timestamp: Time,
    origin: SyncEnums_GetUpdatesOrigin,
    request: ClientToServerMessage,
}

impl ConfigureGetUpdatesRequestEvent {
    /// `ConfigureGetUpdatesRequestEvent(timestamp, origin, request)`.
    pub fn new(
        timestamp: Time,
        origin: SyncEnums_GetUpdatesOrigin,
        request: ClientToServerMessage,
    ) -> Self {
        Self {
            timestamp,
            origin,
            request,
        }
    }
}

impl ProtocolEvent for ConfigureGetUpdatesRequestEvent {
    fn clone_event(&self) -> Box<dyn ProtocolEvent> {
        Box::new(self.clone())
    }

    fn timestamp(&self) -> Time {
        self.timestamp
    }

    fn event_type(&self) -> String {
        "Initial GetUpdates".to_string()
    }

    fn details(&self) -> String {
        format!("Reason: {}", self.origin.proto_enum_to_string())
    }

    fn proto_message(&self, include_specifics: bool) -> Dict {
        let options = ProtoValueConversionOptions {
            include_specifics,
            include_full_get_update_triggers: false,
        };
        match client_to_server_message_to_value(&self.request, options, &PositionDebugStrings) {
            Value::Dict(dict) => dict,
            _ => Dict::new(),
        }
    }
}
