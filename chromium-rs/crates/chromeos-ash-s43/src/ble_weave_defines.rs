// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_weave_defines.h`: the
//! constants and enums of the Weave packet format.

/// `weave::PacketType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PacketType {
    Data = 0x00,
    Control = 0x01,
}

/// `weave::ControlCommand`: the action a control packet asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ControlCommand {
    ConnectionRequest = 0x00,
    ConnectionResponse = 0x01,
    ConnectionClose = 0x02,
}

/// `weave::ReasonForClose`: sent with a ConnectionClose control packet to say
/// why the client or server wants to close the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ReasonForClose {
    CloseWithoutError = 0x00,
    UnknownError = 0x01,
    NoCommonVersionSupported = 0x02,
    ReceivedPacketOutOfSequence = 0x03,
    ApplicationError = 0x80,
}

/// `weave::Packet`.
pub type Packet = Vec<u8>;

/// Smallest ConnectionRequest packet.
pub const MIN_CONNECTION_REQUEST_SIZE: u16 = 7;
/// Smallest ConnectionResponse packet.
pub const MIN_CONNECTION_RESPONSE_SIZE: u16 = 5;
/// Largest ConnectionClose packet.
pub const MAX_CONNECTION_CLOSE_SIZE: u16 = 3;
/// Packet size used when none is negotiated.
pub const DEFAULT_MAX_PACKET_SIZE: u16 = 20;
/// The Weave protocol version.
pub const WEAVE_VERSION: u16 = 1;
/// Defers the choice of the max packet size to the server.
pub const SELECT_MAX_PACKET_SIZE: u16 = 0;
/// The number of packets that may be in flight.
pub const MAX_PACKET_COUNTER: u8 = 8;
/// `kByteDefaultMaxPacketSize`, used only for tests.
pub const BYTE_DEFAULT_MAX_PACKET_SIZE: u8 = 20;
/// `kByteWeaveVersion`, used only for tests.
pub const BYTE_WEAVE_VERSION: u8 = 1;
/// `kByteSelectMaxPacketSize`, used only for tests.
pub const BYTE_SELECT_MAX_PACKET_SIZE: u8 = 0;
/// The upper byte of a 16-bit field that is always zero.
pub const EMPTY_UPPER_BYTE: u8 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(0x00, PacketType::Data as u8);
        assert_eq!(0x01, PacketType::Control as u8);
        assert_eq!(0x00, ControlCommand::ConnectionRequest as u8);
        assert_eq!(0x01, ControlCommand::ConnectionResponse as u8);
        assert_eq!(0x02, ControlCommand::ConnectionClose as u8);
        assert_eq!(0x00, ReasonForClose::CloseWithoutError as u8);
        assert_eq!(0x01, ReasonForClose::UnknownError as u8);
        assert_eq!(0x02, ReasonForClose::NoCommonVersionSupported as u8);
        assert_eq!(0x03, ReasonForClose::ReceivedPacketOutOfSequence as u8);
        assert_eq!(0x80, ReasonForClose::ApplicationError as u8);
    }

    #[test]
    fn constants() {
        assert_eq!(7, MIN_CONNECTION_REQUEST_SIZE);
        assert_eq!(5, MIN_CONNECTION_RESPONSE_SIZE);
        assert_eq!(3, MAX_CONNECTION_CLOSE_SIZE);
        assert_eq!(20, DEFAULT_MAX_PACKET_SIZE);
        assert_eq!(1, WEAVE_VERSION);
        assert_eq!(0, SELECT_MAX_PACKET_SIZE);
        assert_eq!(8, MAX_PACKET_COUNTER);
        assert_eq!(20, BYTE_DEFAULT_MAX_PACKET_SIZE);
        assert_eq!(1, BYTE_WEAVE_VERSION);
        assert_eq!(0, BYTE_SELECT_MAX_PACKET_SIZE);
        assert_eq!(0, EMPTY_UPPER_BYTE);
    }
}
