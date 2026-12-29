// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/perfetto/trace_packet_tokenizer.{h,cc}`.
//!
//! A trace is a stream of `Trace` messages, each packet is field 1 with a
//! length prefix. The tokenizer finds the packets in chunks of any size.
//!
//! Not in this crate: `perfetto::TracePacket` and the protozero headers are
//! not in the tree. [`TracePacket`] here is a stand-in that keeps the slices
//! the C++ `AddSlice` calls give it, as copies. The C++ `absl::InlinedVector`
//! is a `Vec`. The protozero constants (the length of a message length field)
//! are written from the protobuf wire format, and were not compared with the
//! headers.

/// The tag of a packet, `MakeTagLengthDelimited(kPacketFieldNumber)`: field 1
/// (`Trace.packet`), wire type 2. The tokenizer does not check it, see `parse`.
#[cfg(test)]
const PACKET_TAG: u8 = (1 << 3) | 2;
/// `protozero::proto_utils::kMessageLengthFieldSize`.
const MESSAGE_LENGTH_FIELD_SIZE: usize = 4;
/// `kMinHeaderSize`: the tag and one byte of length.
const MIN_HEADER_SIZE: usize = 2;
/// `kMaxHeaderSize`: the tag and the longest length field.
const MAX_HEADER_SIZE: usize = 1 + MESSAGE_LENGTH_FIELD_SIZE;

/// `perfetto::TracePacket` as the tokenizer uses it: the slices of the packet,
/// in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TracePacket {
    slices: Vec<Vec<u8>>,
}

impl TracePacket {
    /// `AddSlice(const void* start, size_t size)`.
    pub fn add_slice(&mut self, data: &[u8]) {
        self.slices.push(data.to_vec());
    }

    /// `GetRawBytesForTesting()`: the slices, joined.
    pub fn raw_bytes_for_testing(&self) -> Vec<u8> {
        self.slices.concat()
    }
}

/// `TracePacketTokenizer::Packet`.
#[derive(Debug, Default)]
struct Packet {
    /// The bytes of the packet that came in earlier chunks.
    partial_data: Vec<u8>,
    /// The length of the packet, from its length field. Zero until the length
    /// field has been read.
    parsed_size: u64,
    /// The first bytes of the packet: the tag and the length field.
    header: Vec<u8>,
}

/// `TracePacketTokenizer`.
#[derive(Debug, Default)]
pub struct TracePacketTokenizer {
    /// The packet being parsed.
    next_packet: Packet,
}

/// `protozero::proto_utils::ParseVarInt`: reads a varint from the start of
/// `bytes`. Returns its value and its length, or `None` if it is not complete
/// in `bytes` or does not fit in 64 bits.
fn parse_var_int(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut value: u64 = 0;
    for (index, byte) in bytes.iter().take(10).enumerate() {
        let bits = u64::from(byte & 0x7f);
        if index == 9 && bits > 1 {
            return None;
        }
        value |= bits << (7 * index as u32);
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    None
}

impl TracePacketTokenizer {
    /// `TracePacketTokenizer()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Parse(base::span<const uint8_t> data)`: tokenizes as many packets as
    /// possible, and returns them. The bytes that are not yet a whole packet are
    /// kept for the next call.
    pub fn parse(&mut self, data: &[u8]) -> Vec<TracePacket> {
        let mut packets = Vec::new();
        let mut data = data;
        while !data.is_empty() {
            // First the packet header: the one byte tag and the length field.
            if self.next_packet.parsed_size == 0 {
                let prev_header_size = self.next_packet.header.len();
                let bytes_to_copy =
                    std::cmp::min(MAX_HEADER_SIZE.saturating_sub(prev_header_size), data.len());
                if let Some(copied) = data.get(..bytes_to_copy) {
                    self.next_packet.header.extend_from_slice(copied);
                }
                if self.next_packet.header.len() < MIN_HEADER_SIZE {
                    // Not enough data yet, try again later.
                    return packets;
                }
                // The C++ DCHECK on the tag is not made here: a different tag
                // is read as a packet, as in a release build.
                let size_bytes = self.next_packet.header.get(1..).unwrap_or(&[]);
                let Some((parsed_size, size_field_size)) = parse_var_int(size_bytes) else {
                    // The size field continues in the next chunk.
                    return packets;
                };
                self.next_packet.parsed_size = parsed_size;
                // Skip the header bytes of this chunk. They are the tag and the
                // size field, less the ones that came before.
                let skip = (1 + size_field_size).saturating_sub(prev_header_size);
                data = data.get(skip..).unwrap_or(&[]);
            }

            // The packet is complete if it fits in this chunk.
            let already = self.next_packet.partial_data.len() as u64;
            let remaining_size = self.next_packet.parsed_size.saturating_sub(already);
            if remaining_size > data.len() as u64 {
                // Keep the rest, and try again later.
                self.next_packet.partial_data.extend_from_slice(data);
                return packets;
            }
            // Both `usize` conversions are safe: `remaining_size` is at most
            // `data.len()` here.
            let remaining_size = remaining_size as usize;

            // The packet can have a part from the earlier chunks, and a part
            // from this one.
            let mut packet = TracePacket::default();
            let partial = std::mem::take(&mut self.next_packet.partial_data);
            if !partial.is_empty() {
                packet.add_slice(&partial);
            }
            let remaining_data = data.get(..remaining_size).unwrap_or(&[]);
            packet.add_slice(remaining_data);
            packets.push(packet);

            // Start a new packet.
            self.next_packet = Packet::default();
            data = data.get(remaining_size..).unwrap_or(&[]);
        }
        packets
    }

    /// `has_more()`: whether some data is left in the tokenizer.
    pub fn has_more(&self) -> bool {
        !self.next_packet.header.is_empty()
            || self.next_packet.parsed_size != 0
            || !self.next_packet.partial_data.is_empty()
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const TEST_STRING: &[u8] = b"This little packet went to the market";

    /// Encodes a trace: each payload is one packet, as field 1 with a length.
    /// The C++ tests build the same bytes with the generated protos, which are
    /// not in the tree.
    fn encode_trace(payloads: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for payload in payloads {
            out.push(PACKET_TAG);
            let mut length = payload.len() as u64;
            loop {
                let byte = (length & 0x7f) as u8;
                length >>= 7;
                if length == 0 {
                    out.push(byte);
                    break;
                }
                out.push(byte | 0x80);
            }
            out.extend_from_slice(payload);
        }
        out
    }

    fn test_payload() -> Vec<u8> {
        TEST_STRING.to_vec()
    }

    #[test]
    fn basic() {
        let trace = encode_trace(&[test_payload()]);
        let mut tokenizer = TracePacketTokenizer::new();
        let packets = tokenizer.parse(&trace);
        assert_eq!(1, packets.len());
        assert_eq!(TEST_STRING, packets[0].raw_bytes_for_testing().as_slice());
        assert!(!tokenizer.has_more());
    }

    #[test]
    fn partial_parse() {
        let trace = encode_trace(&[test_payload()]);
        let half = trace.len() / 2;
        let mut tokenizer = TracePacketTokenizer::new();
        let packets = tokenizer.parse(&trace[..half]);
        assert!(packets.is_empty());
        assert!(tokenizer.has_more());
        let packets = tokenizer.parse(&trace[half..]);
        assert_eq!(1, packets.len());
        assert_eq!(TEST_STRING, packets[0].raw_bytes_for_testing().as_slice());
        assert!(!tokenizer.has_more());
    }

    #[test]
    fn multiple_packets() {
        const PACKET_COUNT: usize = 32;
        let payloads: Vec<Vec<u8>> = (0..PACKET_COUNT)
            .map(|i| {
                let mut payload = vec![0x08, i as u8];
                payload.extend_from_slice(TEST_STRING);
                payload
            })
            .collect();
        let trace = encode_trace(&payloads);
        let mut tokenizer = TracePacketTokenizer::new();
        let packets = tokenizer.parse(&trace);
        assert_eq!(PACKET_COUNT, packets.len());
        for (packet, payload) in packets.iter().zip(&payloads) {
            assert_eq!(
                payload.as_slice(),
                packet.raw_bytes_for_testing().as_slice()
            );
        }
        assert!(!tokenizer.has_more());
    }

    #[test]
    fn fragmentation() {
        const PACKET_COUNT: usize = 17;
        let payloads: Vec<Vec<u8>> = (0..PACKET_COUNT)
            .map(|i| {
                let mut payload = vec![0x08, (i + 1) as u8];
                payload.extend_from_slice(TEST_STRING);
                payload
            })
            .collect();
        let trace = encode_trace(&payloads);
        for chunk_size in 1..trace.len() {
            let mut tokenizer = TracePacketTokenizer::new();
            let mut packet_count = 0;
            for chunk in trace.chunks(chunk_size) {
                let packets = tokenizer.parse(chunk);
                packet_count += packets.len();
                for packet in &packets {
                    let raw = packet.raw_bytes_for_testing();
                    assert!(payloads.contains(&raw), "chunk size {chunk_size}");
                }
            }
            assert_eq!(PACKET_COUNT, packet_count, "chunk size {chunk_size}");
            assert!(!tokenizer.has_more(), "chunk size {chunk_size}");
        }
    }

    #[test]
    fn varint_rules() {
        assert_eq!(Some((0, 1)), parse_var_int(&[0x00]));
        assert_eq!(Some((300, 2)), parse_var_int(&[0xac, 0x02]));
        assert_eq!(None, parse_var_int(&[0x80]));
        assert_eq!(None, parse_var_int(&[]));
        // Ten bytes that set bits above 64 do not fit.
        assert_eq!(None, parse_var_int(&[0xff; 10]));
    }
}
