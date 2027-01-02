// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_weave_packet_generator.{h,cc}`.

use chromeos_ash_s43::ble_weave_defines::{
    ControlCommand, Packet, PacketType, ReasonForClose, DEFAULT_MAX_PACKET_SIZE,
    MAX_CONNECTION_CLOSE_SIZE, MAX_PACKET_COUNTER, MIN_CONNECTION_REQUEST_SIZE,
    MIN_CONNECTION_RESPONSE_SIZE, SELECT_MAX_PACKET_SIZE, WEAVE_VERSION,
};

/// `weave::BluetoothLowEnergyWeavePacketGenerator`: generates the messages sent
/// using the uWeave protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothLowEnergyWeavePacketGenerator {
    /// The default max packet length is 20 unless `set_max_packet_size` is
    /// called and specifies otherwise.
    max_packet_size: u16,
    /// Counter for the number of packets sent, starting at 0.
    next_packet_counter: u8,
}

impl Default for BluetoothLowEnergyWeavePacketGenerator {
    fn default() -> Self {
        Self::new()
    }
}

/// Sets the byte at `index` of `packet`. The callers keep the index inside the
/// packet, as the C++ `DCHECK`s require.
fn set_byte(packet: &mut Packet, index: usize, value: u8) {
    if let Some(slot) = packet.get_mut(index) {
        *slot = value;
    }
    debug_assert!(index < packet.len());
}

/// The byte at `index` of `packet`, or 0 past its end.
fn byte(packet: &Packet, index: usize) -> u8 {
    packet.get(index).copied().unwrap_or(0)
}

/// The C++ destructor is the default one, so there is nothing to release here.
impl Drop for BluetoothLowEnergyWeavePacketGenerator {
    fn drop(&mut self) {}
}

impl BluetoothLowEnergyWeavePacketGenerator {
    /// Creates a generator with the default packet size and the counter at 0.
    pub fn new() -> Self {
        Self {
            max_packet_size: DEFAULT_MAX_PACKET_SIZE,
            next_packet_counter: 0,
        }
    }

    /// `CreateConnectionRequest()`.
    pub fn create_connection_request(&mut self) -> Packet {
        let mut packet = vec![0; usize::from(MIN_CONNECTION_REQUEST_SIZE)];
        self.set_packet_type_bit(PacketType::Control, &mut packet);
        // Since it only make sense for connection request to be the 0th packet,
        // resets the packet counter.
        self.next_packet_counter = 1;
        self.set_control_command(ControlCommand::ConnectionRequest, &mut packet);
        set_short_field(1, WEAVE_VERSION, &mut packet);
        set_short_field(3, WEAVE_VERSION, &mut packet);
        set_short_field(5, SELECT_MAX_PACKET_SIZE, &mut packet);
        packet
    }

    /// `CreateConnectionResponse()`.
    pub fn create_connection_response(&mut self) -> Packet {
        let mut packet = vec![0; usize::from(MIN_CONNECTION_RESPONSE_SIZE)];
        self.set_packet_type_bit(PacketType::Control, &mut packet);
        // Since it only make sense for connection response to be the 0th packet,
        // resets the next packet counter.
        self.next_packet_counter = 1;
        self.set_control_command(ControlCommand::ConnectionResponse, &mut packet);
        set_short_field(1, WEAVE_VERSION, &mut packet);
        set_short_field(3, self.max_packet_size, &mut packet);
        packet
    }

    /// `CreateConnectionClose(reason_for_close)`.
    pub fn create_connection_close(&mut self, reason_for_close: ReasonForClose) -> Packet {
        let mut packet = vec![0; usize::from(MAX_CONNECTION_CLOSE_SIZE)];
        self.set_packet_type_bit(PacketType::Control, &mut packet);
        self.set_packet_counter(&mut packet);
        self.set_control_command(ControlCommand::ConnectionClose, &mut packet);
        set_short_field(1, reason_for_close as u16, &mut packet);
        packet
    }

    /// `SetMaxPacketSize(size)`. The size must be at least 20.
    pub fn set_max_packet_size(&mut self, size: u16) {
        debug_assert!(size >= DEFAULT_MAX_PACKET_SIZE);
        self.max_packet_size = size;
    }

    /// `EncodeDataMessage(message)`. The message must not be empty: the C++
    /// code crashes on an empty message.
    ///
    /// # Panics
    ///
    /// Panics if `message` is empty.
    pub fn encode_data_message(&mut self, message: &[u8]) -> Vec<Packet> {
        assert!(!message.is_empty(), "EncodeDataMessage needs a message");
        // The first byte of a packet is used by the uWeave protocol,
        // hence the payload is 1 byte smaller than the packet size.
        // The size is at least 20 (`set_max_packet_size`), so the payload is not
        // empty. The `max(1)` only keeps a size below 2 from dividing by zero.
        let packet_payload_size = u32::from(self.max_packet_size).saturating_sub(1).max(1);
        let message_length = message.len() as u32;
        let num_packets = message_length.div_ceil(packet_payload_size);

        let mut weave_message: Vec<Packet> = Vec::with_capacity(num_packets as usize);
        for i in 0..num_packets {
            let mut packet: Packet = vec![0];
            let begin = packet_payload_size * i;
            let end = (begin + packet_payload_size).min(message_length);
            self.set_packet_type_bit(PacketType::Data, &mut packet);
            self.set_packet_counter(&mut packet);
            let payload = message
                .get(begin as usize..end as usize)
                .unwrap_or_default();
            packet.extend_from_slice(payload);
            weave_message.push(packet);
        }

        // Guaranteed to have at least one packet since message is not empty.
        if let Some(first) = weave_message.first_mut() {
            self.set_data_first_bit(first);
        }
        if let Some(last) = weave_message.last_mut() {
            self.set_data_last_bit(last);
        }
        weave_message
    }

    /// `SetPacketTypeBit`: the highest bit of the first byte.
    fn set_packet_type_bit(&self, packet_type: PacketType, packet: &mut Packet) {
        // Type bit is the highest bit of the first byte of the packet.
        // So clear the highest bit and set it according to val.
        let first = byte(packet, 0);
        set_byte(packet, 0, (first & 0x7F) | ((packet_type as u8) << 7));
    }

    /// `SetControlCommand`: the lower 4 bits of the first byte.
    fn set_control_command(&self, command: ControlCommand, packet: &mut Packet) {
        // Control Command is the lower 4 bits of the packet's first byte.
        // So clear the lower 4 bites and set it according to val.
        let first = byte(packet, 0);
        set_byte(packet, 0, (first & 0xF0) | command as u8);
    }

    /// `SetPacketCounter`: bits 4, 5 and 6 of the first byte.
    fn set_packet_counter(&mut self, packet: &mut Packet) {
        let counter = self.next_packet_counter % MAX_PACKET_COUNTER;
        // Packet counter is the bits 4, 5, and 6 of the packet's first byte.
        // So clear those bits and set them according to current packet counter
        // modular max packet counter.
        let first = byte(packet, 0);
        set_byte(packet, 0, (first & 0x8F) | (counter << 4));
        self.next_packet_counter = self.next_packet_counter.wrapping_add(1);
    }

    /// `SetDataFirstBit`: bit 3 of the first byte.
    fn set_data_first_bit(&self, packet: &mut Packet) {
        let first = byte(packet, 0);
        set_byte(packet, 0, first | (1 << 3));
    }

    /// `SetDataLastBit`: bit 2 of the first byte.
    fn set_data_last_bit(&self, packet: &mut Packet) {
        let first = byte(packet, 0);
        set_byte(packet, 0, first | (1 << 2));
    }
}

/// `SetShortField`: writes `val` in network (big-endian) order at `byte_offset`.
fn set_short_field(byte_offset: usize, val: u16, packet: &mut Packet) {
    let network_val = val.to_be_bytes();
    set_byte(packet, byte_offset, network_val[0]);
    set_byte(packet, byte_offset + 1, network_val[1]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kEmptyUpperByte` of the tests.
    const EMPTY_UPPER_BYTE: u8 = 0;
    /// `kByteWeaveVersion` of the tests.
    const BYTE_WEAVE_VERSION: u8 = 1;
    /// `kByteSelectMaxPacketSize` of the tests.
    const BYTE_SELECT_MAX_PACKET_SIZE: u8 = 0;
    /// `kByteDefaultMaxPacketSize` of the tests.
    const BYTE_DEFAULT_MAX_PACKET_SIZE: u8 = 20;

    fn get_counter_from_header(header: u8) -> u8 {
        (header >> 4) & 7
    }

    fn get_packet_type(header: u8) -> u8 {
        (header >> 7) & 1
    }

    fn test_connection_close_with_reason(reason_for_close: ReasonForClose, expected_reason: u8) {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let packet = generator.create_connection_close(reason_for_close);
        // uWeave Header:
        // 1--- ---- : type = 1 (control packet)
        // -000 ---- : counter = 0
        // ---- 0010 : command = 2 (close)
        // 1000 0010 = 0x82
        let expected = vec![0x82, EMPTY_UPPER_BYTE, expected_reason];
        assert_eq!(expected, packet);
    }

    #[test]
    fn create_connection_request_test() {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let packet = generator.create_connection_request();
        // uWeave Header:
        // 1--- ---- :  type = 1 (control packet)
        // -000 ---- : counter = 0
        // ---- 0000 : command = 0 (request)
        // 1000 0000 = 0x80
        let expected = vec![
            0x80,
            EMPTY_UPPER_BYTE,
            BYTE_WEAVE_VERSION,
            EMPTY_UPPER_BYTE,
            BYTE_WEAVE_VERSION,
            EMPTY_UPPER_BYTE,
            BYTE_SELECT_MAX_PACKET_SIZE,
        ];
        assert_eq!(expected, packet);
    }

    #[test]
    fn create_connection_response_with_default_packet_size_test() {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let packet = generator.create_connection_response();
        // uWeave Header:
        // 1--- ---- : type = 1 (control packet)
        // -000 ---- : counter = 0
        // ---- 0001 : command = 1 (response)
        // 1000 0001 = 0x81
        let expected_default = vec![
            0x81,
            EMPTY_UPPER_BYTE,
            BYTE_WEAVE_VERSION,
            EMPTY_UPPER_BYTE,
            BYTE_DEFAULT_MAX_PACKET_SIZE,
        ];
        assert_eq!(expected_default, packet);
    }

    #[test]
    fn create_connection_response_with_selected_packet_size_test() {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let selected_packet_size: u8 = 30;
        generator.set_max_packet_size(u16::from(selected_packet_size));
        let packet = generator.create_connection_response();
        // uWeave Header:
        // 1--- ---- : type = 1 (control packet)
        // -000 ---- : counter = 0
        // ---- 0001 : command = 1 (response)
        // 1000 0001 = 0x81
        let expected_selected = vec![
            0x81,
            EMPTY_UPPER_BYTE,
            BYTE_WEAVE_VERSION,
            EMPTY_UPPER_BYTE,
            selected_packet_size,
        ];
        assert_eq!(expected_selected, packet);
    }

    #[test]
    fn create_connection_close_test() {
        // Reason for close spec of uWeave.
        // 0x00: Close without error
        // 0x01: Unknown error
        // 0x02: No common version supported
        // 0x03: Received packet out of sequence
        // 0x80: Application error
        test_connection_close_with_reason(ReasonForClose::CloseWithoutError, 0x00);
        test_connection_close_with_reason(ReasonForClose::UnknownError, 0x01);
        test_connection_close_with_reason(ReasonForClose::NoCommonVersionSupported, 0x02);
        test_connection_close_with_reason(ReasonForClose::ReceivedPacketOutOfSequence, 0x03);
        test_connection_close_with_reason(ReasonForClose::ApplicationError, 0x80);
    }

    #[test]
    fn encode_data_message_with_default_packet_size_test() {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let data = b"abcdefghijklmnopqrstuvwxyz";
        let packets = generator.encode_data_message(data);
        // uWeave Header:
        // 0--- ---- : type = 0 (data packet)
        // -000 ---- : counter = 0
        // ---- 1--- : first packet = true
        // ---- -0-- : last packet = false
        // ---- --00 : defined by uWeave to be 0
        // 0000 1000 = 0x08
        let mut first = vec![0x08];
        first.extend_from_slice(b"abcdefghijklmnopqrs");
        // uWeave Header:
        // 0--- ---- : type = 0 (data packet)
        // -001 ---- : counter = 1
        // ---- 0--- : first packet = false
        // ---- -1-- : last packet = true
        // ---- --00 : defined by uWeave to be 0
        // 0001 0100 = 0x14
        let mut second = vec![0x14];
        second.extend_from_slice(b"tuvwxyz");
        assert_eq!(vec![first, second], packets);
    }

    #[test]
    fn encode_data_message_with_selected_packet_size_test() {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let packet_size: u8 = 30;
        let residual_packet_size: u8 = 2;
        let a = vec![b'a'; usize::from(packet_size - 1)];
        let b = vec![b'b'; usize::from(packet_size - 1)];
        let c = vec![b'c'; usize::from(residual_packet_size - 1)];
        let data = [a, b, c].concat();
        generator.set_max_packet_size(u16::from(packet_size));
        let packets = generator.encode_data_message(&data);

        let mut expected0 = vec![b'a'; usize::from(packet_size)];
        // uWeave Header:
        // 0--- ---- : type = 0 (data packet)
        // -000 ---- : counter = 0
        // ---- 1--- : first packet = true
        // ---- -0-- : last packet = false
        // ---- --00 : defined by uWeave to be 0
        // 0000 1000 = 0x08
        expected0[0] = 0x08;
        let mut expected1 = vec![b'b'; usize::from(packet_size)];
        // uWeave Header:
        // 0--- ---- : type = 0 (data packet)
        // -001 ---- : counter = 1
        // ---- 0--- : first packet = false
        // ---- -0-- : last packet = false
        // ---- --00 : defined by uWeave to be 0
        // 0001 0000 = 0x10
        expected1[0] = 0x10;
        let mut expected2 = vec![b'c'; usize::from(residual_packet_size)];
        // uWeave Header:
        // 0--- ---- : type = 0 (data packet)
        // -010 ---- : counter = 2
        // ---- 0--- : first packet = false
        // ---- -1-- : last packet = true
        // ---- --00 : defined by uWeave to be 0
        // 0010 0100 = 0x24
        expected2[0] = 0x24;
        assert_eq!(vec![expected0, expected1, expected2], packets);
    }

    #[test]
    fn packet_counter_for_mixed_packet_types_test() {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let packet = generator.create_connection_request();
        assert_eq!(0, get_counter_from_header(packet[0]));

        let data = b"a";
        let packets = generator.encode_data_message(data);
        assert_eq!(1, get_counter_from_header(packets[0][0]));

        let packet = generator.create_connection_close(ReasonForClose::UnknownError);
        assert_eq!(2, get_counter_from_header(packet[0]));
    }

    #[test]
    fn packet_counter_wrapped_around_test() {
        let mut generator = BluetoothLowEnergyWeavePacketGenerator::new();
        let num_packets: u8 = 100;
        let data = vec![b'a'; usize::from(num_packets) * usize::from(BYTE_DEFAULT_MAX_PACKET_SIZE)];
        let packets = generator.encode_data_message(&data);
        let data_type: u8 = 0;
        for i in 0..num_packets {
            let header = packets[usize::from(i)][0];
            assert_eq!(i % MAX_PACKET_COUNTER, get_counter_from_header(header));
            assert_eq!(data_type, get_packet_type(header));
        }
    }
}
