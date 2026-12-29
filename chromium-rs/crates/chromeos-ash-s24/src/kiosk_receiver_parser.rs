// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/receiver/kiosk_receiver_parser.{h,cc}`.

use chromium_proto::chromeos::ash::components::boca::proto::receiver::ReceiverConnectionState;

/// `kReceiverStateUknown`: the string of an unknown state.
pub const RECEIVER_STATE_UNKNOWN: &str = "RECEIVER_STATE_UNKNOWN";

/// `kStateStringProtoPairs`: the state names and their proto values.
const STATE_STRING_PROTO_PAIRS: [(&str, ReceiverConnectionState); 7] = [
    (
        RECEIVER_STATE_UNKNOWN,
        ReceiverConnectionState::RECEIVER_CONNECTION_STATE_UNKNOWN,
    ),
    ("START_REQUESTED", ReceiverConnectionState::START_REQUESTED),
    ("STOP_REQUESTED", ReceiverConnectionState::STOP_REQUESTED),
    ("CONNECTING", ReceiverConnectionState::CONNECTING),
    ("CONNECTED", ReceiverConnectionState::CONNECTED),
    ("DISCONNECTED", ReceiverConnectionState::DISCONNECTED),
    ("ERROR", ReceiverConnectionState::ERROR),
];

/// `ReceiverConnectionStateProtoFromJson`: an unknown string gives
/// `RECEIVER_CONNECTION_STATE_UNKNOWN`.
pub fn receiver_connection_state_proto_from_json(state: &str) -> ReceiverConnectionState {
    STATE_STRING_PROTO_PAIRS
        .iter()
        .find(|(state_string, _)| *state_string == state)
        .map(|(_, state_proto)| *state_proto)
        .unwrap_or(ReceiverConnectionState::RECEIVER_CONNECTION_STATE_UNKNOWN)
}

/// `ReceiverConnectionStateStringFromProto`: a value that is not in the table
/// gives the unknown string.
pub fn receiver_connection_state_string_from_proto(state: ReceiverConnectionState) -> String {
    STATE_STRING_PROTO_PAIRS
        .iter()
        .find(|(_, state_proto)| *state_proto == state)
        .map_or(RECEIVER_STATE_UNKNOWN, |(state_string, _)| *state_string)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pairs of `kStateStringProtoPairs` as the test lists them.
    fn pairs() -> Vec<(&'static str, ReceiverConnectionState)> {
        vec![
            (
                "RECEIVER_STATE_UNKNOWN",
                ReceiverConnectionState::RECEIVER_CONNECTION_STATE_UNKNOWN,
            ),
            ("START_REQUESTED", ReceiverConnectionState::START_REQUESTED),
            ("STOP_REQUESTED", ReceiverConnectionState::STOP_REQUESTED),
            ("CONNECTING", ReceiverConnectionState::CONNECTING),
            ("CONNECTED", ReceiverConnectionState::CONNECTED),
            ("DISCONNECTED", ReceiverConnectionState::DISCONNECTED),
            ("ERROR", ReceiverConnectionState::ERROR),
        ]
    }

    #[test]
    fn proto_from_json_handles_unknown_string() {
        assert_eq!(
            receiver_connection_state_proto_from_json("some_unknown_state"),
            ReceiverConnectionState::RECEIVER_CONNECTION_STATE_UNKNOWN
        );
    }

    #[test]
    fn receiver_connection_state_proto_from_json_all() {
        for (state_string, state_proto) in pairs() {
            assert_eq!(
                receiver_connection_state_proto_from_json(state_string),
                state_proto
            );
        }
    }

    #[test]
    fn receiver_connection_state_string_from_proto_all() {
        for (state_string, state_proto) in pairs() {
            assert_eq!(
                receiver_connection_state_string_from_proto(state_proto),
                state_string
            );
        }
    }
}
