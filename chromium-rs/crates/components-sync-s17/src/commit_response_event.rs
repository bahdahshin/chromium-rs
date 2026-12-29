// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `CommitResponseEvent`, from `components/sync/engine/events/commit_response_event.h`
//! and `.cc`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::sync::protocol::sync::ClientToServerResponse;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s2::engine::syncer_error::SyncerError;
use components_sync_s5::proto_value_conversions::{
    client_to_server_response_to_value, ProtoValueConversionOptions,
};

use crate::protocol_debug::PositionDebugStrings;

/// `CommitResponseEvent`: the response to a commit, and its result.
#[derive(Clone, Debug)]
pub struct CommitResponseEvent {
    timestamp: Time,
    result: SyncerError,
    response: ClientToServerResponse,
}

impl CommitResponseEvent {
    /// `CommitResponseEvent(timestamp, result, response)`.
    pub fn new(timestamp: Time, result: SyncerError, response: ClientToServerResponse) -> Self {
        Self {
            timestamp,
            result,
            response,
        }
    }
}

impl ProtocolEvent for CommitResponseEvent {
    fn clone_event(&self) -> Box<dyn ProtocolEvent> {
        Box::new(self.clone())
    }

    fn timestamp(&self) -> Time {
        self.timestamp
    }

    fn event_type(&self) -> String {
        "Commit Response".to_string()
    }

    fn details(&self) -> String {
        format!("Result: {}", self.result)
    }

    fn proto_message(&self, include_specifics: bool) -> Dict {
        let options = ProtoValueConversionOptions {
            include_specifics,
            include_full_get_update_triggers: false,
        };
        match client_to_server_response_to_value(&self.response, options, &PositionDebugStrings) {
            Value::Dict(dict) => dict,
            _ => Dict::new(),
        }
    }
}
