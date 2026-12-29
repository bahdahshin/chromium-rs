// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/events/commit_request_event.h` and `.cc`.

use std::sync::Arc;

use chromium_base::time::Time;
use chromium_base::value::Dict;
use chromium_proto::components::sync::protocol::sync::ClientToServerMessage;
use components_sync_base_2::data_type::{data_type_set_to_debug_string, DataTypeSet};
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s5::proto_value_conversions::{
    client_to_server_message_to_value, ProtoValueConversionOptions, UniquePositionDebugString,
};

/// `CommitRequestEvent`: a commit request message sent to the server.
///
/// `positions` gives the debug text of the unique positions in the message. The
/// C++ code reads them from the protocol buffer itself.
#[derive(Clone)]
pub struct CommitRequestEvent {
    timestamp: Time,
    num_items: usize,
    contributing_types: DataTypeSet,
    request: ClientToServerMessage,
    positions: Arc<dyn UniquePositionDebugString + Send + Sync>,
}

impl CommitRequestEvent {
    /// `CommitRequestEvent(timestamp, num_items, contributing_types, request)`.
    pub fn new(
        timestamp: Time,
        num_items: usize,
        contributing_types: DataTypeSet,
        request: ClientToServerMessage,
        positions: Arc<dyn UniquePositionDebugString + Send + Sync>,
    ) -> Self {
        Self {
            timestamp,
            num_items,
            contributing_types,
            request,
            positions,
        }
    }
}

impl ProtocolEvent for CommitRequestEvent {
    fn clone_event(&self) -> Box<dyn ProtocolEvent> {
        Box::new(self.clone())
    }

    fn timestamp(&self) -> Time {
        self.timestamp
    }

    fn event_type(&self) -> String {
        "Commit Request".to_owned()
    }

    fn details(&self) -> String {
        format!(
            "Item count: {}\nContributing types: {}",
            self.num_items,
            data_type_set_to_debug_string(self.contributing_types)
        )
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

/// `Value::TakeDict()`: the dictionary of a value that is known to be one.
pub(crate) fn dict_of(value: chromium_base::value::Value) -> Dict {
    match value {
        chromium_base::value::Value::Dict(dict) => dict,
        _ => Dict::new(),
    }
}
