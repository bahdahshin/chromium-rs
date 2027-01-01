// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/input/input_event_ack_state.h` and `input_event_ack_state.cc`.

/// `blink::mojom::InputEventResultState` from
/// `third_party/blink/public/mojom/input/input_event_result.mojom`. No crate
/// has the generated type, so it is written out here in the declaration order
/// of the mojom enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEventResultState {
    /// Remove this eventually and use optional.
    Unknown,
    /// Was consumed.
    Consumed,
    /// Was not consumed.
    NotConsumed,
    /// Could not be targeted.
    NoConsumerExists,
    /// Discarded.
    Ignored,
    /// Consumed but forced to be non blocking.
    SetNonBlocking,
    /// Consumed but forced to be non blocking due to active fling.
    SetNonBlockingDueToFling,
}

/// `input::InputEventResultStateToString`: the name of the state, as used in
/// logs and traces. Every state has a name, so the C++ fallback that logs and
/// returns an empty string is unreachable for this enum.
pub fn input_event_result_state_to_string(ack_state: InputEventResultState) -> &'static str {
    match ack_state {
        InputEventResultState::Unknown => "UNKNOWN",
        InputEventResultState::Consumed => "CONSUMED",
        InputEventResultState::NotConsumed => "NOT_CONSUMED",
        InputEventResultState::NoConsumerExists => "NO_CONSUMER_EXISTS",
        InputEventResultState::Ignored => "IGNORED",
        InputEventResultState::SetNonBlocking => "SET_NON_BLOCKING",
        InputEventResultState::SetNonBlockingDueToFling => "SET_NON_BLOCKING_DUE_TO_FLING",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_has_its_name() {
        assert_eq!(
            input_event_result_state_to_string(InputEventResultState::Unknown),
            "UNKNOWN"
        );
        assert_eq!(
            input_event_result_state_to_string(InputEventResultState::Consumed),
            "CONSUMED"
        );
        assert_eq!(
            input_event_result_state_to_string(InputEventResultState::NotConsumed),
            "NOT_CONSUMED"
        );
        assert_eq!(
            input_event_result_state_to_string(InputEventResultState::NoConsumerExists),
            "NO_CONSUMER_EXISTS"
        );
        assert_eq!(
            input_event_result_state_to_string(InputEventResultState::Ignored),
            "IGNORED"
        );
        assert_eq!(
            input_event_result_state_to_string(InputEventResultState::SetNonBlocking),
            "SET_NON_BLOCKING"
        );
        assert_eq!(
            input_event_result_state_to_string(InputEventResultState::SetNonBlockingDueToFling),
            "SET_NON_BLOCKING_DUE_TO_FLING"
        );
    }
}
