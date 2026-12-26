// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/stun_tcp_packet_processor.h` and
//! `remoting/protocol/stun_tcp_packet_processor.cc`.

use std::rc::Rc;

use net_base_s4::io_buffer::IOBufferWithSize;

use crate::stream_packet_processor::StreamPacketProcessor;

/// `kStunHeaderSize`.
const STUN_HEADER_SIZE: usize = 20;
/// `kTurnChannelDataHeaderSize`.
const TURN_CHANNEL_DATA_HEADER_SIZE: usize = 4;
/// `sizeof(PacketLength)`, the size of the message type field.
const PACKET_HEADER_SIZE: usize = 2;
/// `kPacketLengthOffset`.
const PACKET_LENGTH_OFFSET: usize = 2;

/// `GetExpectedStunPacketSize`. Returns the packet size and the number of
/// padding bytes, or `None` when `data` is too short to hold the header.
///
/// The C++ function has a `DCHECK` that the header is present. Here a short
/// input gives `None`.
fn get_expected_stun_packet_size(data: &[u8]) -> Option<(usize, usize)> {
    let msg_type = u16::from_be_bytes([*data.first()?, *data.get(1)?]);
    // Both stun and turn had length at offset 2.
    let length_bytes: [u8; 2] = data
        .get(PACKET_LENGTH_OFFSET..PACKET_LENGTH_OFFSET + 2)?
        .try_into()
        .ok()?;
    let mut packet_size = usize::from(u16::from_be_bytes(length_bytes));
    let mut pad_bytes = 0;
    // Add header length to packet length.
    if msg_type & 0xC000 == 0 {
        packet_size += STUN_HEADER_SIZE;
    } else {
        packet_size += TURN_CHANNEL_DATA_HEADER_SIZE;
        // Calculate any padding if present.
        if packet_size % 4 != 0 {
            pad_bytes = 4 - packet_size % 4;
        }
    }
    Some((packet_size, pad_bytes))
}

/// `StunTcpPacketProcessor`: a stream packet processor for data that is already
/// packed in a STUN/TURN TCP packet. It adds no header, but pads the data to the
/// 4-byte alignment that RFC 5766 section 11.5 requires.
#[derive(Clone, Copy, Debug, Default)]
pub struct StunTcpPacketProcessor;

static STUN_TCP_PACKET_PROCESSOR: StunTcpPacketProcessor = StunTcpPacketProcessor;

impl StunTcpPacketProcessor {
    /// `GetInstance()`: the shared processor.
    pub fn get_instance() -> &'static StunTcpPacketProcessor {
        &STUN_TCP_PACKET_PROCESSOR
    }
}

impl StreamPacketProcessor for StunTcpPacketProcessor {
    /// Packs a complete STUN/TURN packet. The C++ code calls `NOTREACHED()` when the
    /// data is too short for a header, or when its length does not match the length
    /// in the header. This port returns `None` for both.
    fn pack(&self, data: &[u8]) -> Option<Rc<IOBufferWithSize>> {
        // Each packet is expected to have a header (STUN/TURN ChannelData), where the
        // header contains the message type and the length of the message.
        if data.len() < PACKET_HEADER_SIZE + PACKET_LENGTH_OFFSET {
            return None;
        }
        let (expected_len, pad_bytes) = get_expected_stun_packet_size(data)?;
        // Accepts only complete STUN/TURN packets.
        if data.len() != expected_len {
            return None;
        }
        // Add any pad bytes to the total size. The padding is zero.
        let size = data.len() + pad_bytes;
        let mut buffer = IOBufferWithSize::new(size);
        if let Some(out) = buffer.span_mut().get_mut(..data.len()) {
            out.copy_from_slice(data);
        }
        Some(Rc::new(buffer))
    }

    fn unpack(&self, data: &[u8], bytes_consumed: &mut usize) -> Option<Rc<IOBufferWithSize>> {
        *bytes_consumed = 0;
        if data.len() < PACKET_HEADER_SIZE + PACKET_LENGTH_OFFSET {
            return None;
        }
        let (packet_size, pad_bytes) = get_expected_stun_packet_size(data)?;
        if data.len() < packet_size + pad_bytes {
            return None;
        }
        // We have a complete packet.
        *bytes_consumed = packet_size + pad_bytes;
        let mut buffer = IOBufferWithSize::new(packet_size);
        let first = data.get(..packet_size)?;
        buffer.span_mut().copy_from_slice(first);
        Some(Rc::new(buffer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s4::io_buffer::IOBuffer;

    #[test]
    fn unpack_stun_packet_without_padding() {
        // A STUN message (type 0x0001) with a 4-byte body: the header is 20 bytes.
        let mut data = vec![0u8; 24];
        data[0] = 0x00;
        data[1] = 0x01;
        data[2] = 0x00;
        data[3] = 0x04;
        let mut consumed = 0;
        let packet = StunTcpPacketProcessor::get_instance()
            .unpack(&data, &mut consumed)
            .expect("complete packet");
        assert_eq!(consumed, 24);
        assert_eq!(packet.span().len(), 24);
    }

    #[test]
    fn unpack_channel_data_consumes_padding() {
        // A ChannelData message (type 0x4000) with a 5-byte body: 4 + 5 = 9 bytes,
        // padded to 12.
        let mut data = vec![0u8; 16];
        data[0] = 0x40;
        data[1] = 0x00;
        data[2] = 0x00;
        data[3] = 0x05;
        let mut consumed = 0;
        let packet = StunTcpPacketProcessor::get_instance()
            .unpack(&data, &mut consumed)
            .expect("complete packet");
        assert_eq!(consumed, 12);
        assert_eq!(packet.span().len(), 9);
    }

    #[test]
    fn unpack_incomplete_packet_consumes_nothing() {
        let data = [0x00, 0x01, 0x00, 0x04, 0, 0, 0];
        let mut consumed = 99;
        assert!(StunTcpPacketProcessor::get_instance()
            .unpack(&data, &mut consumed)
            .is_none());
        assert_eq!(consumed, 0);
    }

    #[test]
    fn unpack_short_header_returns_none() {
        let mut consumed = 5;
        assert!(StunTcpPacketProcessor::get_instance()
            .unpack(&[0x00, 0x01], &mut consumed)
            .is_none());
        assert_eq!(consumed, 0);
    }

    #[test]
    fn pack_pads_channel_data_to_four_bytes() {
        // Header declares 5 bytes of body: 4 + 5 = 9, padded to 12 with zeros.
        let data = [0x40, 0x00, 0x00, 0x05, 1, 2, 3, 4, 5];
        let packet = StunTcpPacketProcessor::get_instance()
            .pack(&data)
            .expect("packed");
        assert_eq!(packet.span().len(), 12);
        assert_eq!(&packet.span()[..9], &data);
        assert_eq!(&packet.span()[9..], &[0, 0, 0]);
    }

    #[test]
    fn pack_rejects_wrong_length() {
        // Header declares a 5-byte body, but only 4 extra bytes are present.
        let data = [0x40, 0x00, 0x00, 0x05, 1, 2, 3, 4];
        assert!(StunTcpPacketProcessor::get_instance().pack(&data).is_none());
    }

    #[test]
    fn pack_rejects_short_input() {
        assert!(StunTcpPacketProcessor::get_instance()
            .pack(&[1, 2, 3])
            .is_none());
    }
}
