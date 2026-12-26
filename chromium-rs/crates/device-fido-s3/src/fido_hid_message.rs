// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/hid/fido_hid_message.h` and `.cc`: a CTAP HID message, split
//! into packets of at most one HID report each, and reassembled from them.

use std::collections::VecDeque;

use crate::fido_hid_packet::{FidoHidContinuationPacket, FidoHidInitPacket, FidoHidPacket};
use device_fido_s1::fido_constants::{
    FidoHidDeviceCommand, HID_CONTINUATION_PACKET_HEADER_SIZE, HID_INIT_PACKET_HEADER_SIZE,
    HID_MAX_LOCK_SECONDS, HID_MAX_MESSAGE_SIZE, HID_MAX_PACKET_SIZE,
};

/// `FidoHidMessage`: a message that is made of an initialization packet and
/// zero or more continuation packets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FidoHidMessage {
    channel_id: u32,
    cmd: FidoHidDeviceCommand,
    packets: VecDeque<FidoHidPacket>,
    remaining_size: usize,
}

impl FidoHidMessage {
    /// `FidoHidMessage::Create()`. Returns `None` if the data is too long for
    /// a message, or if it does not fit the command.
    ///
    /// # Panics
    ///
    /// Panics if `max_report_size` is not larger than the initialization
    /// header and at most `HID_MAX_PACKET_SIZE`. The C++ code `CHECK`s both.
    pub fn create(
        channel_id: u32,
        cmd: FidoHidDeviceCommand,
        max_report_size: usize,
        data: &[u8],
    ) -> Option<Self> {
        if data.len() > HID_MAX_MESSAGE_SIZE {
            return None;
        }
        // Unsupported devices should have been dropped in fido_hid_discovery.cc.
        assert!(max_report_size > HID_INIT_PACKET_HEADER_SIZE);
        assert!(max_report_size <= HID_MAX_PACKET_SIZE);
        match cmd {
            FidoHidDeviceCommand::Ping => {}
            FidoHidDeviceCommand::Msg | FidoHidDeviceCommand::Cbor => {
                if data.is_empty() {
                    return None;
                }
            }
            FidoHidDeviceCommand::Cancel | FidoHidDeviceCommand::Wink => {
                if !data.is_empty() {
                    return None;
                }
            }
            FidoHidDeviceCommand::Lock => match data {
                [seconds] if *seconds <= HID_MAX_LOCK_SECONDS => {}
                _ => return None,
            },
            FidoHidDeviceCommand::Init => {
                if data.len() != 8 {
                    return None;
                }
            }
            FidoHidDeviceCommand::KeepAlive | FidoHidDeviceCommand::Error => {
                if data.len() != 1 {
                    return None;
                }
            }
        }
        Some(Self::from_data(channel_id, cmd, max_report_size, data))
    }

    /// `FidoHidMessage::CreateFromSerializedData()`: reconstructs the message
    /// from its initialization packet. Returns `None` if the data is too short
    /// or too long for one packet, or if the packet is not valid.
    pub fn create_from_serialized_data(serialized_data: &[u8]) -> Option<Self> {
        if serialized_data.len() > HID_MAX_PACKET_SIZE
            || serialized_data.len() < HID_INIT_PACKET_HEADER_SIZE
        {
            return None;
        }
        let mut remaining_size = 0;
        let init_packet =
            FidoHidInitPacket::create_from_serialized_data(serialized_data, &mut remaining_size)?;
        Some(Self::from_init_packet(init_packet, remaining_size))
    }

    /// `FidoHidMessage::MessageComplete()`.
    pub fn message_complete(&self) -> bool {
        self.remaining_size == 0
    }

    /// `FidoHidMessage::GetMessagePayload()`: the payload of all packets.
    pub fn get_message_payload(&self) -> Vec<u8> {
        let data_size: usize = self
            .packets
            .iter()
            .map(|packet| packet.get_packet_payload().len())
            .sum();
        let mut data = Vec::with_capacity(data_size);
        for packet in &self.packets {
            data.extend_from_slice(packet.get_packet_payload());
        }
        data
    }

    /// `FidoHidMessage::PopNextPacket()`: removes the first packet and returns
    /// its serialized form. Returns an empty vector if there is no packet.
    pub fn pop_next_packet(&mut self) -> Vec<u8> {
        let Some(packet) = self.packets.front() else {
            return Vec::new();
        };
        let data = packet.get_serialized_data();
        self.packets.pop_front();
        data
    }

    /// `FidoHidMessage::AddContinuationPacket()`. Returns false, and changes
    /// nothing, if the packet is invalid or belongs to another channel.
    pub fn add_continuation_packet(&mut self, packet_buf: &[u8]) -> bool {
        let mut remaining_size = self.remaining_size;
        let Some(cont_packet) =
            FidoHidContinuationPacket::create_from_serialized_data(packet_buf, &mut remaining_size)
        else {
            return false;
        };
        // Reject packets with a different channel id.
        if self.channel_id != cont_packet.channel_id() {
            return false;
        }
        self.remaining_size = remaining_size;
        self.packets
            .push_back(FidoHidPacket::Continuation(cont_packet));
        true
    }

    /// `FidoHidMessage::NumPackets()`.
    pub fn num_packets(&self) -> usize {
        self.packets.len()
    }

    /// `FidoHidMessage::channel_id()`.
    pub fn channel_id(&self) -> u32 {
        self.channel_id
    }

    /// `FidoHidMessage::cmd()`.
    pub fn cmd(&self) -> FidoHidDeviceCommand {
        self.cmd
    }

    /// `FidoHidMessage::GetPacketsForTesting()`.
    pub fn get_packets_for_testing(&self) -> &VecDeque<FidoHidPacket> {
        &self.packets
    }

    /// The private constructor that splits `data` into packets. The C++ code
    /// does the same in `FidoHidMessage(channel_id, type, max_report_size, data)`.
    /// The caller has checked `max_report_size`.
    fn from_data(
        channel_id: u32,
        cmd: FidoHidDeviceCommand,
        max_report_size: usize,
        data: &[u8],
    ) -> Self {
        let init_packet_data_size = max_report_size - HID_INIT_PACKET_HEADER_SIZE;
        let continuation_packet_data_size = max_report_size - HID_CONTINUATION_PACKET_HEADER_SIZE;
        let mut packets = VecDeque::new();
        let (init_data, mut rest) = data.split_at(data.len().min(init_packet_data_size));
        // The C++ narrows the length to uint16_t as well.
        packets.push_back(FidoHidPacket::Init(FidoHidInitPacket::new(
            channel_id,
            cmd,
            init_data.to_vec(),
            data.len() as u16,
        )));
        let mut sequence: u8 = 0;
        while !rest.is_empty() {
            let (chunk, tail) = rest.split_at(rest.len().min(continuation_packet_data_size));
            packets.push_back(FidoHidPacket::Continuation(FidoHidContinuationPacket::new(
                channel_id,
                sequence,
                chunk.to_vec(),
            )));
            sequence = sequence.wrapping_add(1);
            rest = tail;
        }
        // The C++ constructor sets only `channel_id_`: `cmd_` keeps its default
        // value, `kMsg`, and `cmd()` returns it. The packets carry `cmd`.
        Self {
            channel_id,
            cmd: FidoHidDeviceCommand::Msg,
            packets,
            remaining_size: 0,
        }
    }

    /// The private constructor from an initialization packet that was read.
    fn from_init_packet(init_packet: FidoHidInitPacket, remaining_size: usize) -> Self {
        let mut packets = VecDeque::new();
        let channel_id = init_packet.channel_id();
        let cmd = init_packet.command();
        packets.push_back(FidoHidPacket::Init(init_packet));
        Self {
            channel_id,
            cmd,
            packets,
            remaining_size,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use device_fido_s1::fido_constants::HID_BROADCAST_CHANNEL;

    const DEFAULT_INIT_DATA_SIZE: usize = HID_MAX_PACKET_SIZE - HID_INIT_PACKET_HEADER_SIZE;
    const DEFAULT_CONTINUATION_DATA_SIZE: usize =
        HID_MAX_PACKET_SIZE - HID_CONTINUATION_PACKET_HEADER_SIZE;

    /// U2f Init Packets are of the format:
    /// Byte 0:    0
    /// Byte 1-4:  Channel ID
    /// Byte 5:    Command byte
    /// Byte 6-7:  Big Endian size of data
    /// Byte 8-n:  Data block
    /// Remaining buffer is padded with 0
    #[test]
    fn test_packet_data() {
        let channel_id: u32 = 0xF506_0708;
        let data = vec![10u8, 11];
        let cmd = FidoHidDeviceCommand::Wink;
        let init_packet = FidoHidInitPacket::new(channel_id, cmd, data.clone(), data.len() as u16);
        let serialized = init_packet.get_serialized_data();
        let mut index = 0;
        let mut next = || {
            let value = serialized[index];
            index += 1;
            value
        };
        assert_eq!(((channel_id >> 24) & 0xff) as u8, next());
        assert_eq!(((channel_id >> 16) & 0xff) as u8, next());
        assert_eq!(((channel_id >> 8) & 0xff) as u8, next());
        assert_eq!((channel_id & 0xff) as u8, next());
        assert_eq!(cmd as u8, next() & 0x7f);
        assert_eq!((data.len() >> 8) as u8, next());
        assert_eq!((data.len() & 0xff) as u8, next());
        assert_eq!(data[0], next());
        assert_eq!(data[1], next());
        for (offset, value) in serialized.iter().enumerate().skip(index) {
            assert_eq!(0, *value, "mismatch at index {offset}");
        }
    }

    #[test]
    fn test_packet_constructors() {
        let channel_id: u32 = 0x0506_0708;
        let data = vec![10u8, 11];
        let cmd = FidoHidDeviceCommand::Wink;
        let orig_packet = FidoHidInitPacket::new(channel_id, cmd, data.clone(), data.len() as u16);
        let mut payload_length = usize::from(orig_packet.payload_length());
        let orig_data = orig_packet.get_serialized_data();
        let reconstructed_packet =
            FidoHidInitPacket::create_from_serialized_data(&orig_data, &mut payload_length)
                .expect("valid packet");
        assert_eq!(orig_packet.command(), reconstructed_packet.command());
        assert_eq!(
            orig_packet.payload_length(),
            reconstructed_packet.payload_length()
        );
        assert_eq!(
            orig_packet.get_packet_payload(),
            reconstructed_packet.get_packet_payload()
        );
        assert_eq!(channel_id, reconstructed_packet.channel_id());
        assert_eq!(
            orig_packet.get_serialized_data(),
            reconstructed_packet.get_serialized_data()
        );
    }

    #[test]
    fn test_max_length_packet_constructors() {
        let channel_id: u32 = 0xAAAB_ACAD;
        let data: Vec<u8> = (0..HID_MAX_MESSAGE_SIZE)
            .map(|i| (i % 0xff) as u8)
            .collect();
        for report_size in (HID_INIT_PACKET_HEADER_SIZE + 1)..=HID_MAX_PACKET_SIZE {
            let orig_msg =
                FidoHidMessage::create(channel_id, FidoHidDeviceCommand::Msg, report_size, &data)
                    .expect("valid message");
            let original_msg_packets = orig_msg.get_packets_for_testing();
            let mut orig_it = original_msg_packets.iter();
            let first = orig_it.next().expect("first packet");
            let mut new_msg =
                FidoHidMessage::create_from_serialized_data(&first.get_serialized_data())
                    .expect("valid init packet");
            for packet in orig_it.clone() {
                assert!(new_msg.add_continuation_packet(&packet.get_serialized_data()));
            }
            assert_eq!(new_msg.num_packets(), orig_msg.num_packets());
            let new_msg_packets = new_msg.get_packets_for_testing();
            assert_eq!(original_msg_packets.len(), new_msg_packets.len());
            for (orig, new) in original_msg_packets.iter().zip(new_msg_packets.iter()) {
                assert_eq!(orig.get_packet_payload(), new.get_packet_payload());
                assert_eq!(orig.channel_id(), new.channel_id());
                assert_eq!(orig.get_serialized_data(), new.get_serialized_data());
            }
        }
    }

    #[test]
    fn test_message_partitoning() {
        let channel_id: u32 = 0x0101_0203;
        let mut data = vec![0u8; DEFAULT_INIT_DATA_SIZE + 1];
        let two_packet_message = FidoHidMessage::create(
            channel_id,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE,
            &data,
        )
        .expect("valid message");
        assert_eq!(2, two_packet_message.num_packets());

        data.resize(DEFAULT_INIT_DATA_SIZE, 0);
        let one_packet_message = FidoHidMessage::create(
            channel_id,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE,
            &data,
        )
        .expect("valid message");
        assert_eq!(1, one_packet_message.num_packets());

        data.resize(
            DEFAULT_INIT_DATA_SIZE + DEFAULT_CONTINUATION_DATA_SIZE + 1,
            0,
        );
        let three_packet_message = FidoHidMessage::create(
            channel_id,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE,
            &data,
        )
        .expect("valid message");
        assert_eq!(3, three_packet_message.num_packets());

        // With the minimal report size, only a single byte of data will fit in
        // an init message, followed by three bytes in each continuation message.
        data.resize(1 + 3 + 3, 0);
        let three_small_messages = FidoHidMessage::create(
            channel_id,
            FidoHidDeviceCommand::Ping,
            HID_INIT_PACKET_HEADER_SIZE + 1,
            &data,
        )
        .expect("valid message");
        assert_eq!(3, three_small_messages.num_packets());
    }

    /// The C++ test uses `EXPECT_DEATH_IF_SUPPORTED` for a report size that is
    /// too small.
    #[test]
    #[should_panic]
    fn too_large_report_size_too_small_panics() {
        let data: [u8; 0] = [];
        let _ = FidoHidMessage::create(
            HID_BROADCAST_CHANNEL,
            FidoHidDeviceCommand::Ping,
            HID_INIT_PACKET_HEADER_SIZE,
            &data,
        );
    }

    /// The C++ test uses `EXPECT_DEATH_IF_SUPPORTED` for a report size that is
    /// too large.
    #[test]
    #[should_panic]
    fn too_large_report_size_panics() {
        let data: [u8; 0] = [];
        let _ = FidoHidMessage::create(
            HID_BROADCAST_CHANNEL,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE + 1,
            &data,
        );
    }

    /// The C++ `cmd_` of a message made by `Create()` keeps its default,
    /// `kMsg`, while its init packet carries the command that was asked for.
    #[test]
    fn created_message_cmd_is_default_msg() {
        let message = FidoHidMessage::create(
            HID_BROADCAST_CHANNEL,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE,
            &[1, 2, 3],
        )
        .expect("valid message");
        assert_eq!(FidoHidDeviceCommand::Msg, message.cmd());
        match message.get_packets_for_testing().front() {
            Some(FidoHidPacket::Init(init)) => {
                assert_eq!(FidoHidDeviceCommand::Ping, init.command());
            }
            other => panic!("expected an init packet, got {other:?}"),
        }
    }

    #[test]
    fn test_max_size() {
        let channel_id: u32 = 0x0001_0203;
        let data = vec![0u8; HID_MAX_MESSAGE_SIZE + 1];
        let oversize_message = FidoHidMessage::create(
            channel_id,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE,
            &data,
        );
        assert!(oversize_message.is_none());
    }

    #[test]
    fn test_deconstruct() {
        let channel_id: u32 = 0x0A0B_0C0D;
        let data = vec![0x7Fu8; HID_MAX_MESSAGE_SIZE];
        let filled_message = FidoHidMessage::create(
            channel_id,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE,
            &data,
        )
        .expect("valid message");
        assert_eq!(data, filled_message.get_message_payload());
    }

    #[test]
    fn test_deserialize() {
        let channel_id: u32 = 0x0A0B_0C0D;
        let data = vec![0u8; HID_MAX_MESSAGE_SIZE];
        let mut orig_message = FidoHidMessage::create(
            channel_id,
            FidoHidDeviceCommand::Ping,
            HID_MAX_PACKET_SIZE,
            &data,
        )
        .expect("valid message");
        let mut orig_list = VecDeque::new();
        let mut buf = orig_message.pop_next_packet();
        orig_list.push_back(buf.clone());
        let mut new_message = FidoHidMessage::create_from_serialized_data(&buf).expect("valid");
        while !new_message.message_complete() {
            buf = orig_message.pop_next_packet();
            orig_list.push_back(buf.clone());
            assert!(new_message.add_continuation_packet(&buf));
        }
        loop {
            let buf = new_message.pop_next_packet();
            if buf.is_empty() {
                break;
            }
            assert_eq!(Some(&buf), orig_list.front());
            orig_list.pop_front();
        }
    }
}
