// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_weave_packet_receiver.{h,cc}`.
//!
//! Receives the messages that are sent with the uWeave protocol, one packet at
//! a time. The packet types, commands and reasons for close come from
//! [`chromeos_ash_s43::ble_weave_defines`].

use chromeos_ash_s43::ble_weave_defines::{
    ControlCommand, Packet, PacketType, ReasonForClose, MAX_CONNECTION_CLOSE_SIZE,
    MAX_PACKET_COUNTER, MIN_CONNECTION_REQUEST_SIZE, MIN_CONNECTION_RESPONSE_SIZE,
    SELECT_MAX_PACKET_SIZE, WEAVE_VERSION,
};

#[cfg(test)]
mod tests;

/// `kMaxInitControlPacketSize`.
const MAX_INIT_CONTROL_PACKET_SIZE: usize = 20;
/// `kMaxPacketSizeLowerBound`.
const MAX_PACKET_SIZE_LOWER_BOUND: u16 = 20;

const MIN_REQUEST_SIZE: usize = MIN_CONNECTION_REQUEST_SIZE as usize;
const MIN_RESPONSE_SIZE: usize = MIN_CONNECTION_RESPONSE_SIZE as usize;
const MAX_CLOSE_SIZE: usize = MAX_CONNECTION_CLOSE_SIZE as usize;

/// The value of `ControlCommand::CONNECTION_REQUEST`, for matching raw bytes.
const COMMAND_CONNECTION_REQUEST: u8 = ControlCommand::ConnectionRequest as u8;
/// The value of `ControlCommand::CONNECTION_RESPONSE`, for matching raw bytes.
const COMMAND_CONNECTION_RESPONSE: u8 = ControlCommand::ConnectionResponse as u8;
/// The value of `ControlCommand::CONNECTION_CLOSE`, for matching raw bytes.
const COMMAND_CONNECTION_CLOSE: u8 = ControlCommand::ConnectionClose as u8;

/// `BluetoothLowEnergyWeavePacketReceiver::ReceiverType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiverType {
    Client,
    Server,
}

/// `BluetoothLowEnergyWeavePacketReceiver::State`.
///
/// - `Connecting`: the connection is not established. A connection request is
///   accepted by a server, and a connection response by a client. The state
///   moves to `Waiting`, or to `DataReady` if the request or response carries
///   data. It is never entered again.
/// - `Waiting`: ready, with no data yet. The first data packet moves the
///   receiver to `ReceivingData`. It is never entered again.
/// - `ReceivingData`: a data message is being received. The last data packet
///   moves the receiver to `DataReady`.
/// - `DataReady`: a complete data message can be taken with
///   [`BluetoothLowEnergyWeavePacketReceiver::get_data_message`]. The next packet
///   that moves the receiver on loses the data.
/// - `ConnectionClosed`: the other side closed the connection. No more messages
///   are accepted, and the reason can be read.
/// - `ErrorDetected`: something went wrong. The reason to close and the specific
///   error can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    Connecting = 0x00,
    Waiting = 0x01,
    ReceivingData = 0x02,
    DataReady = 0x03,
    ConnectionClosed = 0x04,
    ErrorDetected = 0x05,
}

/// `BluetoothLowEnergyWeavePacketReceiver::ReceiverError`: the specific error
/// that moved the receiver into `ErrorDetected`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiverError {
    NoErrorDetected,
    EmptyPacket,
    ReceivedPacketInConnectionClosed,
    ReceivedDataInConnecting,
    ServerReceivedConnectionResponse,
    ClientReceivedConnectionRequest,
    ReceivedConnectionCloseInConnecting,
    UnrecognizedControlCommand,
    InvalidControlCommandInDataTransaction,
    InvalidDataPacketSize,
    DataHeaderLowBitsNotCleared,
    IncorrectDataFirstBit,
    InvalidConnectionRequestSize,
    InvalidRequestedMaxPacketSize,
    NotSupportedRequestedVersion,
    InvalidConnectionResponseSize,
    InvalidSelectedMaxPacketSize,
    NotSupportedSelectedVersion,
    InvalidConnectionCloseSize,
    UnrecognizedReasonForClose,
    PacketOutOfSequence,
}

/// The reason for close values that a connection close packet may carry.
fn reason_for_close_from_wire(value: u16) -> Option<ReasonForClose> {
    match value {
        0x00 => Some(ReasonForClose::CloseWithoutError),
        0x01 => Some(ReasonForClose::UnknownError),
        0x02 => Some(ReasonForClose::NoCommonVersionSupported),
        0x03 => Some(ReasonForClose::ReceivedPacketOutOfSequence),
        0x80 => Some(ReasonForClose::ApplicationError),
        _ => None,
    }
}

/// The first byte of a packet. The callers check that the packet is not empty.
fn first_byte(packet: &[u8]) -> u8 {
    debug_assert!(!packet.is_empty());
    packet.first().copied().unwrap_or(0)
}

/// `BluetoothLowEnergyWeavePacketReceiver`.
pub struct BluetoothLowEnergyWeavePacketReceiver {
    receiver_type: ReceiverType,
    // Packet size of the connection. Zero means the server selects the size
    // from the ATT_MTU of the client.
    max_packet_size: u16,
    // The counter of the next packet, starting at 0.
    next_packet_counter: u8,
    state: State,
    reason_for_close: ReasonForClose,
    reason_to_close: ReasonForClose,
    data_message: Packet,
    receiver_error: ReceiverError,
}

impl BluetoothLowEnergyWeavePacketReceiver {
    /// Creates a receiver of `receiver_type` in the `Connecting` state.
    pub fn new(receiver_type: ReceiverType) -> Self {
        let mut receiver = Self {
            receiver_type,
            max_packet_size: 0,
            next_packet_counter: 0,
            state: State::Connecting,
            reason_for_close: ReasonForClose::CloseWithoutError,
            reason_to_close: ReasonForClose::CloseWithoutError,
            data_message: Vec::new(),
            receiver_error: ReceiverError::NoErrorDetected,
        };
        receiver.set_max_packet_size(MAX_PACKET_SIZE_LOWER_BOUND);
        receiver
    }

    /// The state of the receiver.
    pub fn get_state(&self) -> State {
        self.state
    }

    /// The packet size that the receiver parsed out of the request or response.
    /// It is defined in every state.
    pub fn get_max_packet_size(&self) -> u16 {
        self.max_packet_size
    }

    /// The reason that the other side gave in its connection close packet. It
    /// is only meaningful in `ConnectionClosed`.
    pub fn get_reason_for_close(&self) -> ReasonForClose {
        debug_assert!(self.state == State::ConnectionClosed);
        self.reason_for_close
    }

    /// The reason that the receiver moved to `ErrorDetected`, which the user can
    /// send in a connection close packet.
    pub fn get_reason_to_close(&self) -> ReasonForClose {
        self.reason_to_close
    }

    /// The complete data message. It is only meaningful in `DataReady`: if it
    /// is not taken in that state, it is lost when the state changes.
    pub fn get_data_message(&self) -> Vec<u8> {
        debug_assert!(self.state == State::DataReady);
        self.data_message.clone()
    }

    /// The specific error, from any state. `NoErrorDetected` if none occurred.
    pub fn get_receiver_error(&self) -> ReceiverError {
        self.receiver_error
    }

    /// Adds a packet that was just received over the connection, and returns the
    /// new state.
    pub fn receive_packet(&mut self, packet: &[u8]) -> State {
        if self.state == State::ErrorDetected {
            // The packet is dropped without checking its counter.
        } else if packet.is_empty() {
            self.move_to_error_state(ReasonForClose::UnknownError, ReceiverError::EmptyPacket);
        } else {
            self.verify_packet_counter(packet);

            // The counter check can move the receiver into ErrorDetected. The
            // switch then uses that new state.
            match self.state {
                State::Connecting => self.receive_first_packet(packet),
                State::Waiting | State::ReceivingData => self.receive_non_first_packet(packet),
                State::DataReady => {
                    self.data_message.clear();
                    self.receive_non_first_packet(packet);
                }
                State::ConnectionClosed => self.move_to_error_state(
                    ReasonForClose::UnknownError,
                    ReceiverError::ReceivedPacketInConnectionClosed,
                ),
                State::ErrorDetected => {}
            }
        }
        self.state
    }

    fn receive_first_packet(&mut self, packet: &[u8]) {
        debug_assert!(!packet.is_empty());
        debug_assert!(self.state == State::Connecting);

        if self.get_packet_type(packet) != PacketType::Control {
            self.move_to_error_state(
                ReasonForClose::UnknownError,
                ReceiverError::ReceivedDataInConnecting,
            );
            return;
        }

        match self.get_control_command(packet) {
            COMMAND_CONNECTION_REQUEST => {
                if self.receiver_type == ReceiverType::Server {
                    self.receive_connection_request(packet);
                } else {
                    self.move_to_error_state(
                        ReasonForClose::UnknownError,
                        ReceiverError::ServerReceivedConnectionResponse,
                    );
                }
            }
            COMMAND_CONNECTION_RESPONSE => {
                if self.receiver_type == ReceiverType::Client {
                    self.receive_connection_response(packet);
                } else {
                    self.move_to_error_state(
                        ReasonForClose::UnknownError,
                        ReceiverError::ClientReceivedConnectionRequest,
                    );
                }
            }
            COMMAND_CONNECTION_CLOSE => {
                self.move_to_error_state(
                    ReasonForClose::UnknownError,
                    ReceiverError::ReceivedConnectionCloseInConnecting,
                );
            }
            _ => {
                self.move_to_error_state(
                    ReasonForClose::UnknownError,
                    ReceiverError::UnrecognizedControlCommand,
                );
            }
        }
    }

    fn receive_non_first_packet(&mut self, packet: &[u8]) {
        debug_assert!(!packet.is_empty());

        let expect_first_packet = self.state != State::ReceivingData;

        match self.get_packet_type(packet) {
            PacketType::Control => {
                if self.get_control_command(packet) == COMMAND_CONNECTION_CLOSE {
                    self.receive_connection_close(packet);
                } else {
                    self.move_to_error_state(
                        ReasonForClose::UnknownError,
                        ReceiverError::InvalidControlCommandInDataTransaction,
                    );
                }
            }
            PacketType::Data => {
                if packet.len() > usize::from(self.get_conceptual_max_packet_size()) {
                    self.move_to_error_state(
                        ReasonForClose::UnknownError,
                        ReceiverError::InvalidDataPacketSize,
                    );
                } else if !self.are_lower_two_bits_cleared(packet) {
                    self.move_to_error_state(
                        ReasonForClose::UnknownError,
                        ReceiverError::DataHeaderLowBitsNotCleared,
                    );
                } else if expect_first_packet != self.is_first_data_packet(packet) {
                    self.move_to_error_state(
                        ReasonForClose::ReceivedPacketOutOfSequence,
                        ReceiverError::IncorrectDataFirstBit,
                    );
                } else {
                    self.append_data(packet, 1);
                    self.state = if self.is_last_data_packet(packet) {
                        State::DataReady
                    } else {
                        State::ReceivingData
                    };
                }
            }
        }
    }

    fn receive_connection_request(&mut self, packet: &[u8]) {
        debug_assert!(!packet.is_empty());
        debug_assert!(self.state == State::Connecting);

        if packet.len() < MIN_REQUEST_SIZE || packet.len() > MAX_INIT_CONTROL_PACKET_SIZE {
            self.move_to_error_state(
                ReasonForClose::UnknownError,
                ReceiverError::InvalidConnectionRequestSize,
            );
            return;
        }

        let packet_size = get_short_field(packet, 5);
        // A packet size of 0 means the server observes the ATT_MTU and selects
        // the size itself.
        if packet_size != SELECT_MAX_PACKET_SIZE && packet_size < MAX_PACKET_SIZE_LOWER_BOUND {
            self.move_to_error_state(
                ReasonForClose::UnknownError,
                ReceiverError::InvalidRequestedMaxPacketSize,
            );
            return;
        }
        self.set_max_packet_size(packet_size);

        let min_version = get_short_field(packet, 1);
        let max_version = get_short_field(packet, 3);
        if WEAVE_VERSION < min_version || WEAVE_VERSION > max_version {
            self.move_to_error_state(
                ReasonForClose::NoCommonVersionSupported,
                ReceiverError::NotSupportedRequestedVersion,
            );
            return;
        }

        if packet.len() > MIN_REQUEST_SIZE {
            self.append_data(packet, MIN_REQUEST_SIZE);
            self.state = State::DataReady;
        } else {
            self.state = State::Waiting;
        }
    }

    fn receive_connection_response(&mut self, packet: &[u8]) {
        debug_assert!(!packet.is_empty());
        debug_assert!(self.state == State::Connecting);

        if packet.len() < MIN_RESPONSE_SIZE || packet.len() > MAX_INIT_CONTROL_PACKET_SIZE {
            self.move_to_error_state(
                ReasonForClose::UnknownError,
                ReceiverError::InvalidConnectionResponseSize,
            );
            return;
        }

        let selected_packet_size = get_short_field(packet, 3);
        if selected_packet_size < MAX_PACKET_SIZE_LOWER_BOUND {
            self.move_to_error_state(
                ReasonForClose::UnknownError,
                ReceiverError::InvalidSelectedMaxPacketSize,
            );
            return;
        }
        self.set_max_packet_size(selected_packet_size);

        let selected_version = get_short_field(packet, 1);
        if selected_version != WEAVE_VERSION {
            self.move_to_error_state(
                ReasonForClose::NoCommonVersionSupported,
                ReceiverError::NotSupportedSelectedVersion,
            );
            return;
        }

        if packet.len() > MIN_RESPONSE_SIZE {
            self.append_data(packet, MIN_RESPONSE_SIZE);
            self.state = State::DataReady;
        } else {
            self.state = State::Waiting;
        }
    }

    fn receive_connection_close(&mut self, packet: &[u8]) {
        debug_assert!(!packet.is_empty());

        let reason: u16 = if packet.len() > MAX_CLOSE_SIZE {
            self.move_to_error_state(
                ReasonForClose::UnknownError,
                ReceiverError::InvalidConnectionCloseSize,
            );
            return;
        } else if packet.len() < MAX_CLOSE_SIZE {
            // A close packet without a reason is a legacy packet.
            ReasonForClose::UnknownError as u16
        } else {
            get_short_field(packet, 1)
        };

        match reason_for_close_from_wire(reason) {
            Some(reason_for_close) => {
                self.reason_for_close = reason_for_close;
                self.state = State::ConnectionClosed;
            }
            None => {
                self.move_to_error_state(
                    ReasonForClose::UnknownError,
                    ReceiverError::UnrecognizedReasonForClose,
                );
            }
        }
    }

    fn append_data(&mut self, packet: &[u8], byte_offset: usize) {
        debug_assert!(!packet.is_empty());
        // Appends bytes from `byte_offset` to the end of the packet. The callers
        // keep the offset within the packet.
        self.data_message
            .extend_from_slice(packet.get(byte_offset..).unwrap_or(&[]));
    }

    fn get_packet_type(&self, packet: &[u8]) -> PacketType {
        // The packet type is the highest bit of the first byte.
        if (first_byte(packet) >> 7) & 1 == 1 {
            PacketType::Control
        } else {
            PacketType::Data
        }
    }

    fn get_control_command(&self, packet: &[u8]) -> u8 {
        // The control command is in the lower four bits of the first byte.
        first_byte(packet) & 0x0F
    }

    fn verify_packet_counter(&mut self, packet: &[u8]) {
        debug_assert!(!packet.is_empty());
        debug_assert!(self.state != State::ErrorDetected);

        // The packet counter is bits 4, 5 and 6 of the first byte.
        let count = (first_byte(packet) >> 4) & 7;

        if count == self.next_packet_counter % MAX_PACKET_COUNTER {
            self.next_packet_counter = self.next_packet_counter.wrapping_add(1);
        } else {
            self.move_to_error_state(
                ReasonForClose::ReceivedPacketOutOfSequence,
                ReceiverError::PacketOutOfSequence,
            );
        }
    }

    fn is_first_data_packet(&self, packet: &[u8]) -> bool {
        // Bit 3 says whether the packet is the first one of the message.
        (first_byte(packet) >> 3) & 1 == 1
    }

    fn is_last_data_packet(&self, packet: &[u8]) -> bool {
        // Bit 2 says whether the packet is the last one of the message.
        (first_byte(packet) >> 2) & 1 == 1
    }

    fn are_lower_two_bits_cleared(&self, packet: &[u8]) -> bool {
        first_byte(packet) & 3 == 0
    }

    fn move_to_error_state(
        &mut self,
        reason_to_close: ReasonForClose,
        receiver_error: ReceiverError,
    ) {
        self.state = State::ErrorDetected;
        self.reason_to_close = reason_to_close;
        self.receiver_error = receiver_error;
    }

    fn set_max_packet_size(&mut self, packet_size: u16) {
        debug_assert!(
            packet_size == SELECT_MAX_PACKET_SIZE || packet_size >= MAX_PACKET_SIZE_LOWER_BOUND
        );
        self.max_packet_size = packet_size;
    }

    fn get_conceptual_max_packet_size(&self) -> u16 {
        if self.max_packet_size == 0 {
            return MAX_PACKET_SIZE_LOWER_BOUND;
        }
        self.max_packet_size
    }
}

/// Reads the big-endian 16-bit field at `byte_offset`. The callers check the
/// length of the packet first, so both bytes are there.
fn get_short_field(packet: &[u8], byte_offset: usize) -> u16 {
    debug_assert!(byte_offset + 1 < packet.len());
    let high = packet.get(byte_offset).copied().unwrap_or(0);
    let low = packet.get(byte_offset + 1).copied().unwrap_or(0);
    u16::from_be_bytes([high, low])
}
