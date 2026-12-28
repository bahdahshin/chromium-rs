// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/events/get_updates_response_event.h` and `.cc`.

use std::sync::Arc;

use chromium_base::time::Time;
use chromium_base::value::Dict;
use chromium_proto::components::sync::protocol::sync::ClientToServerResponse;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s2::engine::syncer_error::{SyncerError, SyncerErrorType};
use components_sync_s5::proto_value_conversions::{
    client_to_server_response_to_value, ProtoValueConversionOptions, UniquePositionDebugString,
};

use super::commit_request_event::dict_of;

/// `GetUpdatesResponseEvent`: a GetUpdates response from the server. The
/// response events do not vary with the kind of GetUpdates cycle.
#[derive(Clone)]
pub struct GetUpdatesResponseEvent {
    timestamp: Time,
    response: ClientToServerResponse,
    error: SyncerError,
    positions: Arc<dyn UniquePositionDebugString + Send + Sync>,
}

impl GetUpdatesResponseEvent {
    /// `GetUpdatesResponseEvent(timestamp, response, error)`.
    pub fn new(
        timestamp: Time,
        response: ClientToServerResponse,
        error: SyncerError,
        positions: Arc<dyn UniquePositionDebugString + Send + Sync>,
    ) -> Self {
        Self {
            timestamp,
            response,
            error,
            positions,
        }
    }
}

impl ProtocolEvent for GetUpdatesResponseEvent {
    fn clone_event(&self) -> Box<dyn ProtocolEvent> {
        Box::new(self.clone())
    }

    fn timestamp(&self) -> Time {
        self.timestamp
    }

    fn event_type(&self) -> String {
        "GetUpdates Response".to_owned()
    }

    fn details(&self) -> String {
        match self.error.type_() {
            SyncerErrorType::Success => {
                let get_updates = self.response.get_updates();
                let mut details = format!("Received {} update(s).", get_updates.entries.len());
                if get_updates.changes_remaining.unwrap_or(0) != 0 {
                    details.push_str(" Some updates remain.");
                }
                details
            }
            SyncerErrorType::NetworkError
            | SyncerErrorType::HttpError
            | SyncerErrorType::ProtocolError
            | SyncerErrorType::ProtocolViolationError => {
                format!("Received error: {}", self.error)
            }
        }
    }

    fn proto_message(&self, include_specifics: bool) -> Dict {
        let options = ProtoValueConversionOptions {
            include_specifics,
            include_full_get_update_triggers: false,
        };
        dict_of(client_to_server_response_to_value(
            &self.response,
            options,
            self.positions.as_ref(),
        ))
    }
}
