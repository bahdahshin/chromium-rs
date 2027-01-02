// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/net/probe_message.{h,cc}`.
//!
//! The packet format between client and server is in `probe_message.proto`. The
//! messages are in [`crate::probe_message_proto`].

use crate::probe_message_proto::{
    ProbePacket, ProbePacket_Header, ProbePacket_Token, ProbePacket_Type, ENCODING_STRING,
};
use chromium_proto::wire::Message;

/// `ProbeMessage::kVersion`.
const VERSION: u32 = 2;
/// `ProbeMessage::kMaxNumberProbePackets`.
const MAX_NUMBER_PROBE_PACKETS: u32 = 21;
/// `ProbeMessage::kMaxPacingIntervalMicros`: 300 seconds, for testing NAT binding.
const MAX_PACING_INTERVAL_MICROS: u32 = 300_000_000;
/// `ProbeMessage::kMaxProbePacketBytes`.
pub const MAX_PROBE_PACKET_BYTES: u32 = 1500;

/// `ProbeMessage`. It has no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProbeMessage;

impl ProbeMessage {
    /// `ProbeMessage()`.
    pub fn new() -> Self {
        Self
    }

    /// `GenerateProbeRequest()`: fills `probe_packet` with a request. The
    /// padding makes the packet `probe_size` bytes long, to mitigate an
    /// amplification attack.
    ///
    /// # Panics
    ///
    /// Panics if `number_probe_packets`, `probe_size` or
    /// `pacing_interval_micros` is above its maximum (`CHECK_LE`).
    pub fn generate_probe_request(
        &mut self,
        token: &ProbePacket_Token,
        group_id: u32,
        probe_size: u32,
        pacing_interval_micros: u32,
        number_probe_packets: u32,
        probe_packet: &mut ProbePacket,
    ) {
        assert!(number_probe_packets <= MAX_NUMBER_PROBE_PACKETS);
        assert!(probe_size <= MAX_PROBE_PACKET_BYTES);
        assert!(pacing_interval_micros <= MAX_PACING_INTERVAL_MICROS);

        self.set_packet_header(ProbePacket_Type::PROBE_REQUEST, probe_packet);
        probe_packet.token = Some(token.clone());
        probe_packet.group_id = Some(group_id);
        probe_packet.probe_size_bytes = Some(probe_size);
        probe_packet.pacing_interval_micros = Some(pacing_interval_micros);
        probe_packet.number_probe_packets = Some(number_probe_packets);

        // Add padding to mitigate amplification attack. The size is taken with the
        // empty padding field in place, as the C++ does.
        probe_packet.padding.get_or_insert_with(Vec::new);
        let packet_size = probe_packet.encode().len();
        let padding_size = i64::from(probe_size) - i64::try_from(packet_size).unwrap_or(i64::MAX);
        let zeros = usize::try_from(padding_size.max(0)).unwrap_or(0);
        let padding = probe_packet.padding.get_or_insert_with(Vec::new);
        padding.extend(std::iter::repeat_n(0u8, zeros));
        let checksum = Self::checksum(padding);
        probe_packet
            .header
            .get_or_insert_with(ProbePacket_Header::default)
            .checksum = Some(checksum);

        assert!(probe_packet.encode().len() >= probe_size as usize);
    }

    /// `MakeEncodedPacket()`: the packet, serialized and encoded.
    pub fn make_encoded_packet(&self, probe_packet: &ProbePacket) -> Vec<u8> {
        self.encode(&probe_packet.encode())
    }

    /// `SetPacketHeader()`: sets the version and the type of the header.
    pub fn set_packet_header(&self, packet_type: ProbePacket_Type, probe_packet: &mut ProbePacket) {
        let header = probe_packet
            .header
            .get_or_insert_with(ProbePacket_Header::default);
        header.version = Some(VERSION);
        header.r#type = Some(packet_type);
    }

    /// `ParseInput()`: decodes `input`, an encoded packet, into `packet`. Returns
    /// true if the packet has the right version, a correct checksum of its
    /// padding, and a reply type. The packet is replaced only if it parses.
    pub fn parse_input(&self, input: &[u8], packet: &mut ProbePacket) -> bool {
        // Encode is used for decoding here.
        let input_decoded = self.encode(input);
        let Ok(parsed) = ProbePacket::decode(&input_decoded) else {
            return false;
        };
        *packet = parsed;

        let header = packet.header();
        if header.version() != VERSION {
            return false;
        }

        // The checksum is computed on the padding only.
        if packet.has_padding() {
            let computed_checksum = Self::checksum(packet.padding());
            if computed_checksum != header.checksum() {
                return false;
            }
        }

        let packet_type = header.r#type();
        packet_type == ProbePacket_Type::HELLO_REPLY || packet_type == ProbePacket_Type::PROBE_REPLY
    }

    /// `Checksum()`: the sum of the bytes, which wraps around.
    fn checksum(data: &[u8]) -> u32 {
        data.iter()
            .fold(0u32, |sum, byte| sum.wrapping_add(u32::from(*byte)))
    }

    /// `Encode()`: XORs each byte with the key, which repeats. Decoding is the same
    /// operation.
    fn encode(&self, input: &[u8]) -> Vec<u8> {
        input
            .iter()
            .zip(ENCODING_STRING.iter().cycle())
            .map(|(byte, key)| byte ^ key)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_probe_request() {
        let mut pm = ProbeMessage::new();
        let token = ProbePacket_Token {
            timestamp_micros: Some(1_000_000),
            hash: Some(b"1x1x".to_vec()),
            ..Default::default()
        };
        let group_id = 1;
        let probe_size = 500;
        let pacing_interval_micros = 1_000_000;
        let number_probe_packets = 21;
        let mut probe_packet = ProbePacket::default();
        pm.generate_probe_request(
            &token,
            group_id,
            probe_size,
            pacing_interval_micros,
            number_probe_packets,
            &mut probe_packet,
        );
        let header = probe_packet.header();
        assert_eq!(header.r#type(), ProbePacket_Type::PROBE_REQUEST);
        assert_eq!(header.version(), VERSION);
        assert_eq!(probe_packet.group_id(), group_id);
        assert_eq!(probe_packet.probe_size_bytes(), probe_size);
        assert_eq!(
            probe_packet.pacing_interval_micros(),
            pacing_interval_micros
        );
        assert_eq!(probe_packet.number_probe_packets(), number_probe_packets);
        assert!(probe_packet.encode().len() >= probe_size as usize);
    }

    #[test]
    fn test_set_packet_header() {
        let pm = ProbeMessage::new();
        let mut probe_packet = ProbePacket::default();
        pm.set_packet_header(ProbePacket_Type::HELLO_REQUEST, &mut probe_packet);
        assert_eq!(
            probe_packet.header().r#type(),
            ProbePacket_Type::HELLO_REQUEST
        );
        assert_eq!(probe_packet.header().version(), VERSION);
        pm.set_packet_header(ProbePacket_Type::PROBE_REPLY, &mut probe_packet);
        assert_eq!(
            probe_packet.header().r#type(),
            ProbePacket_Type::PROBE_REPLY
        );
    }

    #[test]
    fn test_make_encode_packet_and_parse_input() {
        let pm = ProbeMessage::new();
        let version = 2;
        let packet_type = ProbePacket_Type::HELLO_REPLY;
        let number_probe_packets = 2;
        let group_id = 5;
        let in_packet = ProbePacket {
            header: Some(ProbePacket_Header {
                version: Some(version),
                r#type: Some(packet_type),
                ..Default::default()
            }),
            number_probe_packets: Some(number_probe_packets),
            group_id: Some(group_id),
            ..Default::default()
        };
        // Encode it to bytes.
        let output = pm.make_encoded_packet(&in_packet);
        // Parse to ProbePacket.
        let mut out_packet = ProbePacket::default();
        assert!(pm.parse_input(&output, &mut out_packet));
        assert_eq!(out_packet.header().r#type(), packet_type);
        assert_eq!(out_packet.header().version(), version);
        assert_eq!(out_packet.number_probe_packets(), number_probe_packets);
        assert_eq!(out_packet.group_id(), group_id);
    }

    #[test]
    fn test_checksum() {
        let str = b"ABC";
        let expected_sum: u32 = str.iter().map(|byte| u32::from(*byte)).sum();
        assert_eq!(ProbeMessage::checksum(str), expected_sum);
        assert_eq!(expected_sum, 198);
    }

    #[test]
    fn test_encode() {
        let pm = ProbeMessage::new();
        let original = b"ABC";
        let output = pm.encode(original);
        let expected: Vec<u8> = original
            .iter()
            .zip(ENCODING_STRING.iter())
            .map(|(byte, key)| byte ^ key)
            .collect();
        assert_eq!(output, expected);
        // Do it again to decode.
        let twice_encoded = pm.encode(&output);
        assert_eq!(twice_encoded, original);
    }

    #[test]
    fn parse_rejects_wrong_version() {
        let pm = ProbeMessage::new();
        let packet = ProbePacket {
            header: Some(ProbePacket_Header {
                version: Some(VERSION + 1),
                r#type: Some(ProbePacket_Type::HELLO_REPLY),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut out = ProbePacket::default();
        assert!(!pm.parse_input(&pm.make_encoded_packet(&packet), &mut out));
    }

    #[test]
    fn parse_accepts_only_replies() {
        let pm = ProbeMessage::new();
        for (packet_type, expected) in [
            (ProbePacket_Type::UNKNOWN, false),
            (ProbePacket_Type::HELLO_REQUEST, false),
            (ProbePacket_Type::HELLO_REPLY, true),
            (ProbePacket_Type::PROBE_REQUEST, false),
            (ProbePacket_Type::PROBE_REPLY, true),
        ] {
            let mut packet = ProbePacket::default();
            pm.set_packet_header(packet_type, &mut packet);
            let mut out = ProbePacket::default();
            assert_eq!(
                pm.parse_input(&pm.make_encoded_packet(&packet), &mut out),
                expected
            );
        }
    }

    #[test]
    fn parse_checks_the_padding_checksum() {
        let pm = ProbeMessage::new();
        let mut request = ProbePacket::default();
        pm.set_packet_header(ProbePacket_Type::HELLO_REPLY, &mut request);
        request.padding = Some(vec![1, 2, 3]);
        let mut good = request.clone();
        good.header
            .get_or_insert_with(ProbePacket_Header::default)
            .checksum = Some(6);
        let mut out = ProbePacket::default();
        assert!(pm.parse_input(&pm.make_encoded_packet(&good), &mut out));

        let mut bad = request;
        bad.header
            .get_or_insert_with(ProbePacket_Header::default)
            .checksum = Some(7);
        assert!(!pm.parse_input(&pm.make_encoded_packet(&bad), &mut out));
    }

    #[test]
    fn generated_request_has_zero_padding_and_checksum() {
        let mut pm = ProbeMessage::new();
        let token = ProbePacket_Token {
            timestamp_micros: Some(1),
            hash: Some(vec![0; 16]),
            ..Default::default()
        };
        let mut packet = ProbePacket::default();
        pm.generate_probe_request(&token, 1, 200, 10, 3, &mut packet);
        assert!(packet.padding().iter().all(|byte| *byte == 0));
        assert_eq!(packet.header().checksum(), 0);
        // The padding's length prefix takes bytes too, so the packet is at least
        // the probe size, as the C++ test checks with EXPECT_GE.
        assert!(packet.encode().len() >= 200);
    }

    #[test]
    #[should_panic]
    fn generate_probe_request_checks_the_probe_size() {
        let mut pm = ProbeMessage::new();
        let token = ProbePacket_Token::default();
        let mut packet = ProbePacket::default();
        pm.generate_probe_request(&token, 1, MAX_PROBE_PACKET_BYTES + 1, 10, 3, &mut packet);
    }
}
