// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! MPEG-2 transport stream packet parsing.
//!
//! Ported from `media/formats/mp2t/ts_packet.{h,cc}`.

use crate::bit_reader::BitReader;

/// Size of one transport stream packet in bytes.
pub const PACKET_SIZE: usize = 188;

const SYNC_BYTE: u8 = 0x47;

/// Adaptation field length that a packet with no payload must carry.
const STUFFING_ONLY_ADAPTATION_LENGTH: usize = 183;

/// Largest adaptation field length allowed when a payload follows it.
const MAX_ADAPTATION_LENGTH_WITH_PAYLOAD: usize = 182;

/// One parsed transport stream packet. The payload borrows from the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsPacket<'a> {
    payload: &'a [u8],
    payload_unit_start_indicator: bool,
    pid: u16,
    continuity_counter: u8,
    discontinuity_indicator: bool,
    random_access_indicator: bool,
}

impl<'a> TsPacket<'a> {
    /// Returns the number of bytes to discard to reach a sync position.
    ///
    /// A position is accepted when the sync byte (0x47) appears there and at
    /// each following packet boundary that is inside `buf`. If no position
    /// qualifies, `buf.len()` is returned.
    pub fn sync(buf: &[u8]) -> usize {
        (0..buf.len())
            .find(|&k| is_sync_position(buf, k))
            .unwrap_or(buf.len())
    }

    /// Parses the packet at the start of `buf`.
    ///
    /// Returns `None` if `buf` is shorter than one packet, does not start with
    /// the sync byte, or has an invalid header or adaptation field.
    pub fn parse(buf: &'a [u8]) -> Option<Self> {
        let packet = buf.get(..PACKET_SIZE)?;
        if packet.first() != Some(&SYNC_BYTE) {
            return None;
        }
        parse_header(packet)
    }

    /// Returns the payload_unit_start_indicator bit.
    pub fn payload_unit_start_indicator(&self) -> bool {
        self.payload_unit_start_indicator
    }

    /// Returns the 13-bit packet identifier.
    pub fn pid(&self) -> u16 {
        self.pid
    }

    /// Returns the 4-bit continuity counter.
    pub fn continuity_counter(&self) -> u8 {
        self.continuity_counter
    }

    /// Returns the discontinuity_indicator from the adaptation field, or false
    /// when there is no adaptation field.
    pub fn discontinuity_indicator(&self) -> bool {
        self.discontinuity_indicator
    }

    /// Returns the random_access_indicator from the adaptation field, or false
    /// when there is no adaptation field.
    pub fn random_access_indicator(&self) -> bool {
        self.random_access_indicator
    }

    /// Returns the bytes after the header and adaptation field.
    pub fn payload(&self) -> &'a [u8] {
        self.payload
    }
}

/// Returns true if `k` starts a run of sync bytes at packet boundaries.
fn is_sync_position(buf: &[u8], k: usize) -> bool {
    for i in 0usize..4 {
        let Some(idx) = i
            .checked_mul(PACKET_SIZE)
            .and_then(|offset| k.checked_add(offset))
        else {
            break;
        };
        match buf.get(idx) {
            None => break,
            Some(&byte) if byte != SYNC_BYTE => return false,
            Some(_) => {}
        }
    }
    true
}

/// Parses the 4-byte header and any adaptation field of a full packet.
fn parse_header(packet: &[u8]) -> Option<TsPacket<'_>> {
    let mut reader = BitReader::new(packet);
    // The syncword is checked by the caller. The transport error indicator
    // and transport priority are read but not stored.
    reader.read_bits(8)?;
    reader.read_bits(1)?;
    let payload_unit_start_indicator = reader.read_bits(1)? != 0;
    reader.read_bits(1)?;
    let pid = reader.read_bits(13)? as u16;
    reader.read_bits(2)?;
    let adaptation_field_control = reader.read_bits(2)? as u8;
    let continuity_counter = reader.read_bits(4)? as u8;

    let mut out = TsPacket {
        payload: packet.get(4..)?,
        payload_unit_start_indicator,
        pid,
        continuity_counter,
        discontinuity_indicator: false,
        random_access_indicator: false,
    };

    // Bit 1 of adaptation_field_control means an adaptation field is present.
    if (adaptation_field_control & 0x2) == 0 {
        return Some(out);
    }

    let adaptation_field_length = reader.read_bits(8)? as usize;
    out.payload = out.payload.get(1..)?;

    // Bit 0 of adaptation_field_control means a payload follows.
    let has_payload = (adaptation_field_control & 0x1) == 1;
    if !has_payload && adaptation_field_length != STUFFING_ONLY_ADAPTATION_LENGTH {
        return None;
    }
    // Some streams use 183 here, which the spec does not allow. That case is
    // not accepted, matching the C++.
    if has_payload && adaptation_field_length > MAX_ADAPTATION_LENGTH_WITH_PAYLOAD {
        return None;
    }

    // A length of 0 inserts a single stuffing byte, with no flags.
    if adaptation_field_length == 0 {
        return Some(out);
    }

    let (discontinuity_indicator, random_access_indicator) =
        parse_adaptation_field(&mut reader, adaptation_field_length)?;
    out.discontinuity_indicator = discontinuity_indicator;
    out.random_access_indicator = random_access_indicator;
    out.payload = out.payload.get(adaptation_field_length..)?;
    Some(out)
}

/// Parses the adaptation field flags and optional fields.
///
/// Returns the discontinuity_indicator and random_access_indicator bits.
fn parse_adaptation_field(
    reader: &mut BitReader<'_>,
    adaptation_field_length: usize,
) -> Option<(bool, bool)> {
    // Bytes left in the packet after the adaptation_field_length byte.
    let start_marker = reader.bits_available() / 8;

    let discontinuity_indicator = reader.read_bits(1)? != 0;
    let random_access_indicator = reader.read_bits(1)? != 0;
    reader.read_bits(1)?; // elementary_stream_priority_indicator
    let pcr_flag = reader.read_bits(1)? != 0;
    let opcr_flag = reader.read_bits(1)? != 0;
    let splicing_point_flag = reader.read_bits(1)? != 0;
    let transport_private_data_flag = reader.read_bits(1)? != 0;
    let adaptation_field_extension_flag = reader.read_bits(1)? != 0;

    if pcr_flag {
        // program_clock_reference_base (33), reserved (6) and extension (9).
        reader.read_bits(33)?;
        reader.read_bits(6)?;
        reader.read_bits(9)?;
    }
    if opcr_flag {
        // original_program_clock_reference, laid out as the PCR above.
        reader.read_bits(33)?;
        reader.read_bits(6)?;
        reader.read_bits(9)?;
    }
    if splicing_point_flag {
        reader.read_bits(8)?; // splice_countdown
    }
    if transport_private_data_flag {
        let length = reader.read_bits(8)? as usize;
        reader.skip_bits(8 * length)?;
    }
    if adaptation_field_extension_flag {
        let length = reader.read_bits(8)? as usize;
        reader.skip_bits(8 * length)?;
    }

    // The rest of the field is stuffing. Its values are not checked, because
    // many streams do not use 0xff as the C++ notes.
    let bytes_used = start_marker.saturating_sub(reader.bits_available() / 8);
    if adaptation_field_length < bytes_used {
        return None;
    }
    reader.skip_bits(8 * (adaptation_field_length - bytes_used))?;

    Some((discontinuity_indicator, random_access_indicator))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a packet with the given header bytes 1..4 and body after them.
    fn make_packet(header: [u8; 3], body: &[u8]) -> Vec<u8> {
        let mut packet = vec![SYNC_BYTE];
        packet.extend_from_slice(&header);
        packet.extend_from_slice(body);
        packet.resize(PACKET_SIZE, 0xff);
        packet
    }

    #[test]
    fn parses_payload_only_packet() {
        // PUSI set, PID 0x100, adaptation_field_control = 01, CC = 5.
        let packet = make_packet([0x41, 0x00, 0x15], &[]);
        let parsed = TsPacket::parse(&packet).expect("valid packet");
        assert!(parsed.payload_unit_start_indicator());
        assert_eq!(parsed.pid(), 0x100);
        assert_eq!(parsed.continuity_counter(), 5);
        assert!(!parsed.discontinuity_indicator());
        assert!(!parsed.random_access_indicator());
        assert_eq!(parsed.payload().len(), 184);
    }

    #[test]
    fn parses_adaptation_field_with_stuffing() {
        // adaptation_field_control = 11, length 2, random_access flag, one
        // stuffing byte.
        let packet = make_packet([0x01, 0x00, 0x35], &[0x02, 0x40, 0xff]);
        let parsed = TsPacket::parse(&packet).expect("valid packet");
        assert!(!parsed.payload_unit_start_indicator());
        assert!(parsed.random_access_indicator());
        assert!(!parsed.discontinuity_indicator());
        assert_eq!(parsed.payload().len(), 188 - 4 - 1 - 2);
    }

    #[test]
    fn rejects_bad_adaptation_length_without_payload() {
        // adaptation_field_control = 10 requires length 183.
        let packet = make_packet([0x00, 0x00, 0x20], &[0x05]);
        assert!(TsPacket::parse(&packet).is_none());
    }

    #[test]
    fn rejects_missing_sync_byte_and_short_buffers() {
        let mut packet = make_packet([0x41, 0x00, 0x15], &[]);
        packet[0] = 0x46;
        assert!(TsPacket::parse(&packet).is_none());
        assert!(TsPacket::parse(&packet[..187]).is_none());
    }

    #[test]
    fn sync_skips_to_a_run_of_sync_bytes() {
        // Sync bytes at offset 3 and at each following packet boundary.
        let mut buf = vec![0u8; 3 + 4 * PACKET_SIZE];
        for i in 0..4 {
            buf[3 + i * PACKET_SIZE] = SYNC_BYTE;
        }
        assert_eq!(TsPacket::sync(&buf), 3);
        assert_eq!(TsPacket::sync(&[]), 0);
        assert_eq!(TsPacket::sync(&[0, 0, 0]), 3);
    }
}
