// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/hid/fido_hid_packet.h` and `.cc`: the packets of the CTAP HID
//! transport. A message is split into an initialization packet, which carries
//! the command and the total payload length, and continuation packets.
//!
//! The C++ class `FidoHidPacket` is abstract. Here it is the enum
//! [`FidoHidPacket`], with one variant for each concrete packet type.

use device_fido_s1::fido_constants::{
    get_fido_hid_device_command_list, FidoHidDeviceCommand, HID_CONTINUATION_PACKET_HEADER_SIZE,
    HID_INIT_PACKET_HEADER_SIZE, HID_MAX_PACKET_SIZE,
};

/// `FidoHidPacket`: an initialization or a continuation packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FidoHidPacket {
    Init(FidoHidInitPacket),
    Continuation(FidoHidContinuationPacket),
}

impl FidoHidPacket {
    /// `FidoHidPacket::GetSerializedData()`: the bytes that go on the wire.
    pub fn get_serialized_data(&self) -> Vec<u8> {
        match self {
            Self::Init(packet) => packet.get_serialized_data(),
            Self::Continuation(packet) => packet.get_serialized_data(),
        }
    }

    /// `FidoHidPacket::GetPacketPayload()`: the payload that this packet carries.
    pub fn get_packet_payload(&self) -> &[u8] {
        match self {
            Self::Init(packet) => &packet.data,
            Self::Continuation(packet) => &packet.data,
        }
    }

    /// `FidoHidPacket::channel_id()`.
    pub fn channel_id(&self) -> u32 {
        match self {
            Self::Init(packet) => packet.channel_id,
            Self::Continuation(packet) => packet.channel_id,
        }
    }
}

/// `FidoHidInitPacket`: the first packet of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FidoHidInitPacket {
    channel_id: u32,
    data: Vec<u8>,
    command: FidoHidDeviceCommand,
    payload_length: u16,
}

impl FidoHidInitPacket {
    /// `FidoHidInitPacket::CreateFromSerializedData()`. Returns `None` if the
    /// data is too short for the header, or if the command is unknown. Sets
    /// `remaining_size` to the number of payload bytes that the following
    /// continuation packets must carry.
    pub fn create_from_serialized_data(
        serialized: &[u8],
        remaining_size: &mut usize,
    ) -> Option<Self> {
        if serialized.len() <= HID_INIT_PACKET_HEADER_SIZE {
            return None;
        }
        let header = serialized.first_chunk::<HID_INIT_PACKET_HEADER_SIZE>()?;
        let [c0, c1, c2, c3, command_byte, length_high, length_low] = *header;
        let channel_id = u32::from_be_bytes([c0, c1, c2, c3]);
        let command_value = command_byte & 0x7f;
        let command = get_fido_hid_device_command_list()
            .into_iter()
            .find(|command| *command as u8 == command_value)?;
        let payload_size = u16::from_be_bytes([length_high, length_low]);
        let payload = serialized.get(HID_INIT_PACKET_HEADER_SIZE..)?;
        // The payload may be shorter than its declared length, so only the
        // bytes that are there are copied.
        let data_size = usize::from(payload_size).min(payload.len());
        *remaining_size = usize::from(payload_size) - data_size;
        let data = payload.get(..data_size)?.to_vec();
        Some(Self::new(channel_id, command, data, payload_size))
    }

    /// `FidoHidInitPacket::FidoHidInitPacket()`.
    pub fn new(
        channel_id: u32,
        command: FidoHidDeviceCommand,
        data: Vec<u8>,
        payload_length: u16,
    ) -> Self {
        Self {
            channel_id,
            data,
            command,
            payload_length,
        }
    }

    /// `FidoHidInitPacket::GetSerializedData()`.
    pub fn get_serialized_data(&self) -> Vec<u8> {
        let mut serialized = Vec::with_capacity(HID_MAX_PACKET_SIZE);
        serialized.extend_from_slice(&self.channel_id.to_be_bytes());
        serialized.push((self.command as u8) | 0x80);
        serialized.extend_from_slice(&self.payload_length.to_be_bytes());
        serialized.extend_from_slice(&self.data);
        serialized
    }

    /// `FidoHidInitPacket::command()`.
    pub fn command(&self) -> FidoHidDeviceCommand {
        self.command
    }

    /// `FidoHidInitPacket::payload_length()`.
    pub fn payload_length(&self) -> u16 {
        self.payload_length
    }

    /// `FidoHidPacket::GetPacketPayload()` for an initialization packet.
    pub fn get_packet_payload(&self) -> &[u8] {
        &self.data
    }

    /// `FidoHidPacket::channel_id()` for an initialization packet.
    pub fn channel_id(&self) -> u32 {
        self.channel_id
    }
}

/// `FidoHidContinuationPacket`: a packet after the first one of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FidoHidContinuationPacket {
    channel_id: u32,
    data: Vec<u8>,
    sequence: u8,
}

impl FidoHidContinuationPacket {
    /// `FidoHidContinuationPacket::CreateFromSerializedData()`. Returns `None`
    /// if the data is too short for the header. Takes at most `*remaining_size`
    /// payload bytes, and subtracts the number it took from `*remaining_size`.
    pub fn create_from_serialized_data(
        serialized: &[u8],
        remaining_size: &mut usize,
    ) -> Option<Self> {
        if serialized.len() <= HID_CONTINUATION_PACKET_HEADER_SIZE {
            return None;
        }
        let header = serialized.first_chunk::<HID_CONTINUATION_PACKET_HEADER_SIZE>()?;
        let [c0, c1, c2, c3, sequence] = *header;
        let channel_id = u32::from_be_bytes([c0, c1, c2, c3]);
        let payload = serialized.get(HID_CONTINUATION_PACKET_HEADER_SIZE..)?;
        let data_size = (*remaining_size).min(payload.len());
        *remaining_size -= data_size;
        let data = payload.get(..data_size)?.to_vec();
        Some(Self::new(channel_id, sequence, data))
    }

    /// `FidoHidContinuationPacket::FidoHidContinuationPacket()`.
    pub fn new(channel_id: u32, sequence: u8, data: Vec<u8>) -> Self {
        Self {
            channel_id,
            data,
            sequence,
        }
    }

    /// `FidoHidContinuationPacket::GetSerializedData()`.
    pub fn get_serialized_data(&self) -> Vec<u8> {
        let mut serialized = Vec::with_capacity(HID_MAX_PACKET_SIZE);
        serialized.extend_from_slice(&self.channel_id.to_be_bytes());
        serialized.push(self.sequence);
        serialized.extend_from_slice(&self.data);
        serialized
    }

    /// `FidoHidContinuationPacket::sequence()`.
    pub fn sequence(&self) -> u8 {
        self.sequence
    }

    /// `FidoHidPacket::GetPacketPayload()` for a continuation packet.
    pub fn get_packet_payload(&self) -> &[u8] {
        &self.data
    }

    /// `FidoHidPacket::channel_id()` for a continuation packet.
    pub fn channel_id(&self) -> u32 {
        self.channel_id
    }
}
