// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PollGetUpdatesRequestEvent`, from
//! `components/sync/engine/events/poll_get_updates_request_event.h` and `.cc`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::sync::protocol::sync::ClientToServerMessage;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s5::proto_value_conversions::{
    client_to_server_message_to_value, ProtoValueConversionOptions,
};

use crate::protocol_debug::PositionDebugStrings;

/// `PollGetUpdatesRequestEvent`: a periodic GetUpdates request.
#[derive(Clone, Debug)]
pub struct PollGetUpdatesRequestEvent {
    timestamp: Time,
    request: ClientToServerMessage,
}

impl PollGetUpdatesRequestEvent {
    /// `PollGetUpdatesRequestEvent(timestamp, request)`.
    pub fn new(timestamp: Time, request: ClientToServerMessage) -> Self {
        Self { timestamp, request }
    }
}

impl ProtocolEvent for PollGetUpdatesRequestEvent {
    fn clone_event(&self) -> Box<dyn ProtocolEvent> {
        Box::new(self.clone())
    }

    fn timestamp(&self) -> Time {
        self.timestamp
    }

    fn event_type(&self) -> String {
        "Poll GetUpdate request".to_string()
    }

    fn details(&self) -> String {
        String::new()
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
