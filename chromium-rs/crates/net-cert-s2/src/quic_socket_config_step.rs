// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_socket_config_step.h` and `.cc`.

/// A step in configuring a QUIC socket, `QuicSocketConfigStep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuicSocketConfigStep {
    Connect = 0,
    SetReceiveBufferSize = 1,
    SetDoNotFragment = 2,
    SetReceiveEcn = 3,
    SetSendBufferSize = 4,
}

impl QuicSocketConfigStep {
    /// `kMaxValue`, the largest value of the enum.
    pub const MAX_VALUE: QuicSocketConfigStep = QuicSocketConfigStep::SetSendBufferSize;
}

/// The name of a step, `QuicSocketConfigStepToString`.
pub fn quic_socket_config_step_to_string(step: QuicSocketConfigStep) -> &'static str {
    match step {
        QuicSocketConfigStep::Connect => "Connect",
        QuicSocketConfigStep::SetReceiveBufferSize => "SetReceiveBufferSize",
        QuicSocketConfigStep::SetDoNotFragment => "SetDoNotFragment",
        QuicSocketConfigStep::SetReceiveEcn => "SetReceiveEcn",
        QuicSocketConfigStep::SetSendBufferSize => "SetSendBufferSize",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            quic_socket_config_step_to_string(QuicSocketConfigStep::Connect),
            "Connect"
        );
        assert_eq!(
            quic_socket_config_step_to_string(QuicSocketConfigStep::SetSendBufferSize),
            "SetSendBufferSize"
        );
        assert_eq!(
            quic_socket_config_step_to_string(QuicSocketConfigStep::SetReceiveEcn),
            "SetReceiveEcn"
        );
    }
}
