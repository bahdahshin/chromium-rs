// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ntlm/ntlm_buffer_reader.{h,cc}`: bounds-checked sequential
//! reads of an NTLM message.
//!
//! Every read checks that enough bytes are left. A read that fails returns
//! false and the reader must be discarded. Payloads are found through security
//! buffers, which give an offset and a length from the start of the message.
//!
//! The AV pair functions (`ReadAvPairHeader`, `ReadTargetInfo`,
//! `ReadTargetInfoPayload`) read the AV id as a raw `u16`; see the crate
//! documentation.

use net_base_s7::ntlm_constants::{
    MessageType, NegotiateFlags, SecurityBuffer, TargetInfoAvId, AV_PAIR_HEADER_LEN,
    SECURITY_BUFFER_LEN, SIGNATURE, SIGNATURE_LEN,
};

/// Converts a 32-bit offset or length from the message to `usize`.
fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// One AV pair of a target info, as `AvPair` in C++. The AV id is kept as the
/// raw 16-bit value, so that ids the reader does not name are kept too.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RawAvPair {
    /// `avid`: the raw AV id.
    pub avid: u16,
    /// `avlen`: the length of the payload.
    pub avlen: u16,
    /// `buffer`: a copy of the payload.
    pub buffer: Vec<u8>,
    /// `timestamp`: set for `TargetInfoAvId::Timestamp` only.
    pub timestamp: u64,
    /// `flags`: set for `TargetInfoAvId::Flags` only.
    pub flags: u32,
}

/// Reads the first `N` bytes of `bytes` as an array. Missing bytes are zero.
/// Callers check the length first.
fn read_le_array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    for (dst, src) in out.iter_mut().zip(bytes) {
        *dst = *src;
    }
    out
}

/// Reads an NTLM message sequentially, with a cursor. The buffer is borrowed,
/// and a payload reader borrows a part of it.
#[derive(Debug, Clone, Copy, Default)]
pub struct NtlmBufferReader<'a> {
    buffer: &'a [u8],
    cursor: usize,
}

impl<'a> NtlmBufferReader<'a> {
    /// `NtlmBufferReader(buffer)`: the buffer is not copied.
    pub fn new(buffer: &'a [u8]) -> Self {
        Self { buffer, cursor: 0 }
    }

    /// The length of the buffer.
    pub fn get_length(&self) -> usize {
        self.buffer.len()
    }

    /// The position of the cursor.
    pub fn get_cursor(&self) -> usize {
        self.cursor
    }

    /// Whether the cursor is at or past the end of the buffer.
    pub fn is_end_of_buffer(&self) -> bool {
        self.cursor >= self.get_length()
    }

    /// Whether `len` more bytes are left between the cursor and the end.
    pub fn can_read(&self, len: usize) -> bool {
        self.can_read_from(self.get_cursor(), len)
    }

    /// Whether `len` bytes are left between `offset` and the end of the buffer.
    /// The cursor is not used or changed. A length of 0 is always readable.
    pub fn can_read_from(&self, offset: usize, len: usize) -> bool {
        if len == 0 {
            return true;
        }
        len <= self.get_length() && offset <= self.get_length() - len
    }

    /// `CanReadFrom(SecurityBuffer)`: whether the payload described by the
    /// security buffer can be read.
    pub fn can_read_from_security_buffer(&self, sec_buf: SecurityBuffer) -> bool {
        self.can_read_from(to_usize(sec_buf.offset), usize::from(sec_buf.length))
    }

    /// The `len` bytes at the cursor, or `None` if they are not all there.
    fn get_subspan_at_cursor(&self, len: usize) -> Option<&'a [u8]> {
        let end = self.cursor.checked_add(len)?;
        self.buffer.get(self.cursor..end)
    }

    /// The byte at the cursor, or `None` at the end of the buffer.
    fn get_byte_at_cursor(&self) -> Option<u8> {
        self.buffer.get(self.cursor).copied()
    }

    /// Sets the cursor. The callers have checked the bounds.
    fn set_cursor(&mut self, cursor: usize) {
        debug_assert!(cursor <= self.get_length());
        self.cursor = cursor;
    }

    /// Moves the cursor forward by `count`. The callers have checked the bounds.
    fn advance_cursor(&mut self, count: usize) {
        self.set_cursor(self.get_cursor() + count);
    }

    /// Reads `N` bytes as a little-endian integer of the size `N`, one byte at
    /// a time, as the C++ does. The cursor moves past the bytes.
    fn read_uint<const N: usize>(&mut self) -> Option<[u8; N]> {
        if !self.can_read(N) {
            return None;
        }
        let mut bytes = [0u8; N];
        for slot in bytes.iter_mut() {
            *slot = self.get_byte_at_cursor()?;
            self.advance_cursor(1);
        }
        Some(bytes)
    }

    /// `ReadUInt16`: reads a 16-bit little-endian value.
    #[must_use]
    pub fn read_uint16(&mut self, value: &mut u16) -> bool {
        match self.read_uint::<2>() {
            Some(bytes) => {
                *value = u16::from_le_bytes(bytes);
                true
            }
            None => false,
        }
    }

    /// `ReadUInt32`: reads a 32-bit little-endian value.
    #[must_use]
    pub fn read_uint32(&mut self, value: &mut u32) -> bool {
        match self.read_uint::<4>() {
            Some(bytes) => {
                *value = u32::from_le_bytes(bytes);
                true
            }
            None => false,
        }
    }

    /// `ReadUInt64`: reads a 64-bit little-endian value.
    #[must_use]
    pub fn read_uint64(&mut self, value: &mut u64) -> bool {
        match self.read_uint::<8>() {
            Some(bytes) => {
                *value = u64::from_le_bytes(bytes);
                true
            }
            None => false,
        }
    }

    /// `ReadFlags`: reads a 32-bit value as `NegotiateFlags`. The value is not
    /// checked.
    #[must_use]
    pub fn read_flags(&mut self, flags: &mut NegotiateFlags) -> bool {
        let mut raw = 0u32;
        if !self.read_uint32(&mut raw) {
            return false;
        }
        *flags = NegotiateFlags(raw);
        true
    }

    /// `ReadBytes`: fills `buffer` with the next `buffer.len()` bytes.
    #[must_use]
    pub fn read_bytes(&mut self, buffer: &mut [u8]) -> bool {
        if !self.can_read(buffer.len()) {
            return false;
        }
        if buffer.is_empty() {
            return true;
        }
        let Some(src) = self.get_subspan_at_cursor(buffer.len()) else {
            return false;
        };
        buffer.copy_from_slice(src);
        self.advance_cursor(buffer.len());
        true
    }

    /// `ReadPayloadAsBufferReader`: `reader` becomes a reader over the payload
    /// that the security buffer describes. The cursor does not move. An empty
    /// payload gives an empty reader.
    #[must_use]
    pub fn read_payload_as_buffer_reader(
        &self,
        sec_buf: &SecurityBuffer,
        reader: &mut NtlmBufferReader<'a>,
    ) -> bool {
        if !self.can_read_from_security_buffer(*sec_buf) {
            return false;
        }
        let offset = to_usize(sec_buf.offset);
        let length = usize::from(sec_buf.length);
        *reader = if length > 0 {
            let Some(end) = offset.checked_add(length) else {
                return false;
            };
            match self.buffer.get(offset..end) {
                Some(payload) => NtlmBufferReader::new(payload),
                None => return false,
            }
        } else {
            NtlmBufferReader::default()
        };
        true
    }

    /// `ReadSecurityBuffer`: reads the length (16 bits), skips the allocation
    /// field (16 bits) and reads the offset (32 bits). `sec_buf.length` is
    /// written before a later read can fail, as in the C++.
    #[must_use]
    pub fn read_security_buffer(&mut self, sec_buf: &mut SecurityBuffer) -> bool {
        self.read_uint16(&mut sec_buf.length)
            && self.skip_bytes(2)
            && self.read_uint32(&mut sec_buf.offset)
    }

    /// `ReadAvPairHeader`: reads the AV id and the AV length. The id is kept as
    /// the raw 16-bit value, since `TargetInfoAvId` has no value for the ids
    /// that it does not name, and the code that reads AV pairs skips those.
    #[must_use]
    pub fn read_av_pair_header(&mut self, avid: &mut u16, avlen: &mut u16) -> bool {
        if !self.can_read(AV_PAIR_HEADER_LEN) {
            return false;
        }
        let mut raw_avid = 0u16;
        let ok = self.read_uint16(&mut raw_avid) && self.read_uint16(avlen);
        debug_assert!(ok);
        *avid = raw_avid;
        true
    }

    /// `ReadTargetInfo(target_info_len, av_pairs)`: reads `target_info_len`
    /// bytes as a sequence of AV pairs, ending with the EOL pair. The EOL pair
    /// is not added to `av_pairs`. `av_pairs` must be empty. If the result is
    /// false, `av_pairs` must be discarded.
    #[must_use]
    pub fn read_target_info(
        &mut self,
        target_info_len: usize,
        av_pairs: &mut Vec<RawAvPair>,
    ) -> bool {
        debug_assert!(av_pairs.is_empty());
        // A completely empty target info is allowed.
        if target_info_len == 0 {
            return true;
        }
        // If there is any content, there has to be one terminating header.
        if !self.can_read(target_info_len) || target_info_len < AV_PAIR_HEADER_LEN {
            return false;
        }
        let target_info_end = self.get_cursor() + target_info_len;
        let mut saw_eol = false;
        while self.get_cursor() < target_info_end {
            let mut pair = RawAvPair::default();
            if !self.read_av_pair_header(&mut pair.avid, &mut pair.avlen) {
                break;
            }
            // The length must not read outside the buffer.
            if !self.can_read(usize::from(pair.avlen)) {
                return false;
            }
            // Copies the payload. The C++ copies it without moving the cursor
            // and then reads the fields that it needs, which moves the cursor
            // by the same length. This reads it in one step.
            let mut payload = vec![0u8; usize::from(pair.avlen)];
            if !self.read_bytes(&mut payload) {
                return false;
            }
            pair.buffer = payload;
            if pair.avid == TargetInfoAvId::Eol as u16 {
                // The terminator must have zero length.
                if pair.avlen != 0 {
                    return false;
                }
                saw_eol = true;
                break;
            }
            if pair.avid == TargetInfoAvId::Flags as u16 {
                // Flags also fill the flags field, so that the raw payload
                // need not be read again later.
                if pair.avlen != 4 {
                    return false;
                }
                pair.flags = u32::from_le_bytes(read_le_array(&pair.buffer));
            } else if pair.avid == TargetInfoAvId::Timestamp as u16 {
                if pair.avlen != 8 {
                    return false;
                }
                pair.timestamp = u64::from_le_bytes(read_le_array(&pair.buffer));
            } else if pair.avid == TargetInfoAvId::ChannelBindings as u16
                || pair.avid == TargetInfoAvId::TargetName as u16
            {
                // The server never sends these, and with EPA enabled the
                // client adds them to the authenticate message. Duplicates or a
                // single read of one of them would be a problem, so they are
                // refused.
                return false;
            }
            // Every other pair is skipped. Its payload was read above.
            av_pairs.push(pair);
        }
        // The whole target info must have been consumed, and a terminator found.
        self.get_cursor() == target_info_end && saw_eol
    }

    /// `ReadTargetInfoPayload(av_pairs)`: reads a security buffer, then parses
    /// its payload as a target info. A zero length payload gives an empty list.
    /// Any other payload must end with an EOL pair. `av_pairs` must be empty.
    #[must_use]
    pub fn read_target_info_payload(&mut self, av_pairs: &mut Vec<RawAvPair>) -> bool {
        debug_assert!(av_pairs.is_empty());
        let mut sec_buf = SecurityBuffer::default();
        if !self.read_security_buffer(&mut sec_buf) {
            return false;
        }
        let mut payload_reader = NtlmBufferReader::default();
        if !self.read_payload_as_buffer_reader(&sec_buf, &mut payload_reader) {
            return false;
        }
        if !payload_reader.read_target_info(usize::from(sec_buf.length), av_pairs) {
            return false;
        }
        // The target info must have used the entire payload.
        payload_reader.is_end_of_buffer()
    }

    /// `ReadMessageType`: reads a 32-bit message type. Returns false, and does
    /// not set `message_type`, when the value is not one of the three types.
    #[must_use]
    pub fn read_message_type(&mut self, message_type: &mut MessageType) -> bool {
        let mut raw = 0u32;
        if !self.read_uint32(&mut raw) {
            return false;
        }
        let parsed = match raw {
            0x01 => MessageType::Negotiate,
            0x02 => MessageType::Challenge,
            0x03 => MessageType::Authenticate,
            _ => return false,
        };
        *message_type = parsed;
        true
    }

    /// `SkipSecurityBuffer`: skips the 8 bytes of a security buffer without
    /// reading them.
    #[must_use]
    pub fn skip_security_buffer(&mut self) -> bool {
        self.skip_bytes(SECURITY_BUFFER_LEN)
    }

    /// `SkipSecurityBufferWithValidation`: reads a security buffer and fails
    /// if its payload would be outside the buffer.
    #[must_use]
    pub fn skip_security_buffer_with_validation(&mut self) -> bool {
        let mut sec_buf = SecurityBuffer::default();
        self.read_security_buffer(&mut sec_buf) && self.can_read_from_security_buffer(sec_buf)
    }

    /// `SkipBytes`: moves the cursor forward by `count` bytes.
    #[must_use]
    pub fn skip_bytes(&mut self, count: usize) -> bool {
        if !self.can_read(count) {
            return false;
        }
        self.advance_cursor(count);
        true
    }

    /// `MatchSignature`: matches the 8 bytes `NTLMSSP\0`. The cursor moves only
    /// when they match.
    #[must_use]
    pub fn match_signature(&mut self) -> bool {
        if !self.can_read(SIGNATURE_LEN) {
            return false;
        }
        if self.get_subspan_at_cursor(SIGNATURE_LEN) != Some(&SIGNATURE[..]) {
            return false;
        }
        self.advance_cursor(SIGNATURE_LEN);
        true
    }

    /// `MatchMessageType`: reads a message type and returns true if it is
    /// `message_type`.
    #[must_use]
    pub fn match_message_type(&mut self, message_type: MessageType) -> bool {
        let mut actual = message_type;
        self.read_message_type(&mut actual) && actual == message_type
    }

    /// `MatchMessageHeader`: matches the signature, then the message type.
    #[must_use]
    pub fn match_message_header(&mut self, message_type: MessageType) -> bool {
        self.match_signature() && self.match_message_type(message_type)
    }

    /// `MatchZeros`: matches `count` zero bytes and moves the cursor past them.
    #[must_use]
    pub fn match_zeros(&mut self, count: usize) -> bool {
        if count == 0 {
            return true;
        }
        if !self.can_read(count) {
            return false;
        }
        let Some(to_check) = self.get_subspan_at_cursor(count) else {
            return false;
        };
        if to_check.iter().any(|&byte| byte != 0) {
            return false;
        }
        self.advance_cursor(count);
        true
    }

    /// `MatchEmptySecurityBuffer`: reads a security buffer whose length is 0
    /// and whose offset is within the message.
    #[must_use]
    pub fn match_empty_security_buffer(&mut self) -> bool {
        let mut sec_buf = SecurityBuffer::default();
        self.read_security_buffer(&mut sec_buf)
            && to_usize(sec_buf.offset) <= self.get_length()
            && sec_buf.length == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_little_endian_values_and_advances() {
        let data = [0x34, 0x12, 0x78, 0x56, 0x34, 0x12, 0xff];
        let mut reader = NtlmBufferReader::new(&data);
        let mut a = 0u16;
        assert!(reader.read_uint16(&mut a));
        assert_eq!(a, 0x1234);
        assert_eq!(reader.get_cursor(), 2);
        let mut b = 0u32;
        assert!(reader.read_uint32(&mut b));
        assert_eq!(b, 0x1234_5678);
        assert_eq!(reader.get_cursor(), 6);
        let mut c = 0u32;
        assert!(!reader.read_uint32(&mut c));
        assert_eq!(reader.get_cursor(), 6);
    }

    #[test]
    fn can_read_from_with_zero_length_is_always_true() {
        let data = [1u8, 2, 3];
        let reader = NtlmBufferReader::new(&data);
        assert!(reader.can_read_from(100, 0));
        assert!(!reader.can_read_from(2, 2));
        assert!(reader.can_read_from(1, 2));
    }

    #[test]
    fn read_bytes_copies_bytes_and_moves_cursor() {
        let data = [1u8, 2, 3, 4];
        let mut reader = NtlmBufferReader::new(&data);
        let mut out = [0u8; 3];
        assert!(reader.read_bytes(&mut out));
        assert_eq!(out, [1, 2, 3]);
        assert_eq!(reader.get_cursor(), 3);
        let mut too_many = [0u8; 2];
        assert!(!reader.read_bytes(&mut too_many));
        assert_eq!(reader.get_cursor(), 3);
    }

    #[test]
    fn match_signature_needs_the_whole_signature() {
        let mut data = SIGNATURE.to_vec();
        data.extend_from_slice(&[0, 0, 0]);
        let mut reader = NtlmBufferReader::new(&data);
        assert!(reader.match_signature());
        assert_eq!(reader.get_cursor(), SIGNATURE_LEN);

        let bad = b"NTLMSSP\x01";
        let mut reader = NtlmBufferReader::new(bad);
        assert!(!reader.match_signature());
        assert_eq!(reader.get_cursor(), 0);
    }

    #[test]
    fn match_zeros_checks_every_byte() {
        let data = [0u8, 0, 0, 1];
        let mut reader = NtlmBufferReader::new(&data);
        assert!(reader.match_zeros(3));
        assert!(!reader.match_zeros(1));
    }

    #[test]
    fn payload_reader_uses_security_buffer_bounds() {
        // Length 2, allocation 2, offset 8, then the payload "ab" at offset 8.
        let mut data = vec![2u8, 0, 2, 0, 8, 0, 0, 0];
        data.extend_from_slice(b"ab");
        let mut reader = NtlmBufferReader::new(&data);
        let mut sec_buf = SecurityBuffer::default();
        assert!(reader.read_security_buffer(&mut sec_buf));
        assert_eq!(sec_buf, SecurityBuffer::new(8, 2));
        let mut payload = NtlmBufferReader::default();
        assert!(reader.read_payload_as_buffer_reader(&sec_buf, &mut payload));
        assert_eq!(payload.get_length(), 2);
        assert_eq!(reader.get_cursor(), 8);

        let outside = SecurityBuffer::new(9, 2);
        assert!(!reader.read_payload_as_buffer_reader(&outside, &mut payload));
    }

    #[test]
    fn message_type_rejects_unknown_values() {
        let data = [0x05u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&data);
        let mut message_type = MessageType::Negotiate;
        assert!(!reader.read_message_type(&mut message_type));
    }
}

#[cfg(test)]
mod target_info_tests {
    use net_base_s7::ntlm_constants::TargetInfoAvFlags;

    use super::*;

    #[test]
    fn read_target_info_eol_only() {
        let buf = [0u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info(buf.len(), &mut av_pairs));
        assert!(reader.is_end_of_buffer());
        assert!(av_pairs.is_empty());
    }

    #[test]
    fn read_target_info_empty() {
        let mut reader = NtlmBufferReader::default();
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info(0, &mut av_pairs));
        assert!(reader.is_end_of_buffer());
        assert!(av_pairs.is_empty());
    }

    #[test]
    fn read_target_info_timestamp_and_eol_only() {
        let buf: [u8; 16] = [
            0x07, 0, 0x08, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0, 0, 0, 0,
        ];
        let expected_timestamp = 0x8877_6655_4433_2211u64;
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info(buf.len(), &mut av_pairs));
        assert!(reader.is_end_of_buffer());
        assert_eq!(av_pairs.len(), 1);
        assert_eq!(av_pairs[0].avid, TargetInfoAvId::Timestamp as u16);
        assert_eq!(av_pairs[0].avlen, 8);
        assert_eq!(av_pairs[0].buffer.len(), 8);
        assert_eq!(av_pairs[0].timestamp, expected_timestamp);
    }

    #[test]
    fn read_target_info_flags_and_eol_only() {
        let buf: [u8; 12] = [0x06, 0, 0x04, 0, 0x02, 0, 0, 0, 0, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info(buf.len(), &mut av_pairs));
        assert!(reader.is_end_of_buffer());
        assert_eq!(av_pairs.len(), 1);
        assert_eq!(av_pairs[0].avid, TargetInfoAvId::Flags as u16);
        assert_eq!(usize::from(av_pairs[0].avlen), std::mem::size_of::<u32>());
        assert_eq!(av_pairs[0].flags, TargetInfoAvFlags::MIC_PRESENT.0);
    }

    #[test]
    fn read_target_info_too_small() {
        let buf = [0u8; 3];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info(buf.len(), &mut av_pairs));
    }

    #[test]
    fn read_target_info_invalid_timestamp_size() {
        let buf: [u8; 15] = [
            0x07, 0, 0x07, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0, 0, 0, 0,
        ];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info(buf.len(), &mut av_pairs));
    }

    #[test]
    fn read_target_info_invalid_timestamp_past_eob() {
        let buf: [u8; 11] = [0x07, 0, 0x08, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info(buf.len(), &mut av_pairs));
    }

    #[test]
    fn read_target_info_other_field() {
        let buf: [u8; 16] = [
            0x02, 0, 0x08, 0, b'A', 0, b'B', 0, b'C', 0, b'D', 0, 0, 0, 0, 0,
        ];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info(buf.len(), &mut av_pairs));
        assert!(reader.is_end_of_buffer());
        assert_eq!(av_pairs.len(), 1);
        assert_eq!(av_pairs[0].avid, TargetInfoAvId::DomainName as u16);
        assert_eq!(av_pairs[0].avlen, 8);
        assert_eq!(av_pairs[0].buffer, buf[4..12].to_vec());
    }

    #[test]
    fn read_target_info_no_terminator() {
        let buf: [u8; 12] = [0x02, 0, 0x08, 0, b'A', 0, b'B', 0, b'C', 0, b'D', 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info(buf.len(), &mut av_pairs));
    }

    #[test]
    fn read_target_info_terminator_at_location_other_than_end() {
        let buf: [u8; 28] = [
            0x06, 0, 0x04, 0, 0x02, 0, 0, 0, 0, 0, 0, 0, 0x02, 0, 0x08, 0, b'A', 0, b'B', 0, b'C',
            0, b'D', 0, 0, 0, 0, 0,
        ];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info(buf.len(), &mut av_pairs));
    }

    #[test]
    fn read_target_info_terminator_non_zero_length() {
        let buf: [u8; 12] = [0x06, 0, 0x04, 0, 0x02, 0, 0, 0, 0, 0, 0x01, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info(buf.len(), &mut av_pairs));
    }

    #[test]
    fn read_target_info_terminator_non_zero_length2() {
        let buf: [u8; 17] = [
            0x06, 0, 0x04, 0, 0x02, 0, 0, 0, 0, 0, 0x01, 0, 0xff, 0, 0, 0, 0,
        ];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info(buf.len(), &mut av_pairs));
    }

    #[test]
    fn read_target_info_payload_empty_payload() {
        let buf: [u8; 8] = [0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info_payload(&mut av_pairs));
        assert!(reader.is_end_of_buffer());
        assert!(av_pairs.is_empty());
    }

    #[test]
    fn read_target_info_payload_eol_only_payload() {
        let buf: [u8; 12] = [0x04, 0x00, 0x04, 0x00, 0x08, 0x00, 0, 0, 0, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info_payload(&mut av_pairs));
        assert!(!reader.is_end_of_buffer());
        assert_eq!(reader.get_cursor(), SECURITY_BUFFER_LEN);
        assert!(av_pairs.is_empty());
    }

    #[test]
    fn read_target_info_payload_too_short_payload() {
        let buf: [u8; 11] = [0x03, 0x00, 0x03, 0x00, 0x08, 0x00, 0, 0, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(!reader.read_target_info_payload(&mut av_pairs));
    }

    #[test]
    fn read_target_info_payload_flags_payload() {
        let buf: [u8; 20] = [
            0x0c, 0x00, 0x0c, 0x00, 0x08, 0x00, 0x00, 0x00, 0x06, 0, 0x04, 0, 0x02, 0, 0, 0, 0, 0,
            0, 0,
        ];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info_payload(&mut av_pairs));
        assert!(!reader.is_end_of_buffer());
        assert_eq!(reader.get_cursor(), SECURITY_BUFFER_LEN);
        assert_eq!(av_pairs.len(), 1);
        assert_eq!(av_pairs[0].flags, TargetInfoAvFlags::MIC_PRESENT.0);
    }

    #[test]
    fn read_target_info_payload_flags_payload_with_padding_between() {
        let buf: [u8; 24] = [
            0x0c, 0x00, 0x0c, 0x00, 0x0c, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x06, 0, 0x04,
            0, 0x02, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut av_pairs = Vec::new();
        assert!(reader.read_target_info_payload(&mut av_pairs));
        assert!(!reader.is_end_of_buffer());
        assert_eq!(reader.get_cursor(), SECURITY_BUFFER_LEN);
        assert_eq!(av_pairs.len(), 1);
        assert_eq!(av_pairs[0].flags, TargetInfoAvFlags::MIC_PRESENT.0);
    }
}

#[cfg(test)]
mod reader_tests {
    use net_base_s7::ntlm_constants::SECURITY_BUFFER_LEN;

    use super::*;

    #[test]
    fn initialization() {
        let buf = [0u8; 1];
        let reader = NtlmBufferReader::new(&buf);
        assert_eq!(buf.len(), reader.get_length());
        assert_eq!(0, reader.get_cursor());
        assert!(!reader.is_end_of_buffer());
        assert!(reader.can_read(1));
        assert!(!reader.can_read(2));
        assert!(reader.can_read_from(0, 1));
        assert!(reader.can_read_from_security_buffer(SecurityBuffer::new(0, 1)));
        assert!(!reader.can_read_from(1, 1));
        assert!(!reader.can_read_from_security_buffer(SecurityBuffer::new(1, 1)));
        assert!(!reader.can_read_from(0, 2));
        assert!(!reader.can_read_from_security_buffer(SecurityBuffer::new(0, 2)));
        // With length 0 the offset can be out of bounds.
        assert!(reader.can_read_from(99, 0));
        assert!(reader.can_read_from_security_buffer(SecurityBuffer::new(99, 0)));
    }

    #[test]
    fn empty_buffer() {
        let b: Vec<u8> = Vec::new();
        let reader = NtlmBufferReader::new(&b);
        assert_eq!(0, reader.get_cursor());
        assert_eq!(0, reader.get_length());
        assert!(reader.can_read(0));
        assert!(!reader.can_read(1));
        assert!(reader.is_end_of_buffer());
        // A read of zero bytes into an empty destination succeeds as a no-op.
        let mut dest: Vec<u8> = Vec::new();
        let mut reader = NtlmBufferReader::new(&b);
        assert!(reader.read_bytes(&mut dest));

        // A read from a non-empty source into an empty destination succeeds.
        let b2 = vec![0x01u8];
        let mut reader2 = NtlmBufferReader::new(&b2);
        assert_eq!(0, reader2.get_cursor());
        assert_eq!(1, reader2.get_length());
        assert!(reader2.can_read(0));
        assert!(reader2.read_bytes(&mut dest));
        assert_eq!(0, reader2.get_cursor());
        assert_eq!(1, reader2.get_length());
    }

    #[test]
    fn null_buffer() {
        let mut reader = NtlmBufferReader::default();
        assert_eq!(0, reader.get_cursor());
        assert_eq!(0, reader.get_length());
        assert!(reader.can_read(0));
        assert!(!reader.can_read(1));
        assert!(reader.is_end_of_buffer());
        let mut dest: Vec<u8> = Vec::new();
        assert!(reader.read_bytes(&mut dest));
    }

    #[test]
    fn read16() {
        let buf = [0x22u8, 0x11];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut actual = 0u16;
        assert!(reader.read_uint16(&mut actual));
        assert_eq!(0x1122, actual);
        assert!(reader.is_end_of_buffer());
        assert!(!reader.read_uint16(&mut actual));
    }

    #[test]
    fn read32() {
        let buf = [0x44u8, 0x33, 0x22, 0x11];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut actual = 0u32;
        assert!(reader.read_uint32(&mut actual));
        assert_eq!(0x1122_3344, actual);
        assert!(reader.is_end_of_buffer());
        assert!(!reader.read_uint32(&mut actual));
    }

    #[test]
    fn read64() {
        let buf = [0x88u8, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut actual = 0u64;
        assert!(reader.read_uint64(&mut actual));
        assert_eq!(0x1122_3344_5566_7788, actual);
        assert!(reader.is_end_of_buffer());
        assert!(!reader.read_uint64(&mut actual));
    }

    #[test]
    fn read_bytes() {
        let expected = [0x88u8, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11];
        let mut actual = [0u8; 8];
        let mut reader = NtlmBufferReader::new(&expected);
        assert!(reader.read_bytes(&mut actual));
        assert_eq!(actual, expected);
        assert!(reader.is_end_of_buffer());
        assert!(!reader.read_bytes(&mut actual[..1]));
    }

    #[test]
    fn read_security_buffer() {
        let buf = [0x22u8, 0x11, 0xFF, 0xEE, 0x88, 0x77, 0x66, 0x55];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut sec_buf = SecurityBuffer::default();
        assert!(reader.read_security_buffer(&mut sec_buf));
        assert_eq!(0x1122, sec_buf.length);
        assert_eq!(0x5566_7788, sec_buf.offset);
        assert!(reader.is_end_of_buffer());
        assert!(!reader.read_security_buffer(&mut sec_buf));
    }

    #[test]
    fn read_security_buffer_past_eob() {
        let buf = [0u8; 7];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut sec_buf = SecurityBuffer::default();
        assert!(!reader.read_security_buffer(&mut sec_buf));
    }

    #[test]
    fn read_payload_as_buffer_reader() {
        let buf = [0xffu8, 0xff, 0x11, 0x22, 0x33, 0x44, 0xff, 0xff];
        let expected = 0x4433_2211u32;
        let reader = NtlmBufferReader::new(&buf);
        assert_eq!(0, reader.get_cursor());
        // Offset 2 and length 4.
        let sec_buf = SecurityBuffer::new(2, 4);
        let mut sub_reader = NtlmBufferReader::default();
        assert_eq!(0, sub_reader.get_length());
        assert_eq!(0, sub_reader.get_cursor());
        assert!(reader.read_payload_as_buffer_reader(&sec_buf, &mut sub_reader));
        // The cursor of the reader does not move.
        assert_eq!(0, reader.get_cursor());
        assert_eq!(usize::from(sec_buf.length), sub_reader.get_length());
        assert_eq!(0, sub_reader.get_cursor());
        let mut actual = 0u32;
        assert!(sub_reader.read_uint32(&mut actual));
        assert_eq!(expected, actual);
        assert!(sub_reader.is_end_of_buffer());
    }

    #[test]
    fn read_payload_bad_offset() {
        let buf = [0u8; 4];
        let reader = NtlmBufferReader::new(&buf);
        let mut sub_reader = NtlmBufferReader::default();
        assert!(!reader.read_payload_as_buffer_reader(&SecurityBuffer::new(4, 1), &mut sub_reader));
    }

    #[test]
    fn read_payload_bad_offset_zero_length() {
        let buf = [0u8; 4];
        let reader = NtlmBufferReader::new(&buf);
        let mut sub_reader = NtlmBufferReader::default();
        assert!(reader.read_payload_as_buffer_reader(&SecurityBuffer::new(500, 0), &mut sub_reader));
        assert!(sub_reader.is_end_of_buffer());
    }

    #[test]
    fn read_payload_bad_length() {
        let buf = [0u8; 4];
        let reader = NtlmBufferReader::new(&buf);
        let mut sub_reader = NtlmBufferReader::default();
        assert!(!reader.read_payload_as_buffer_reader(&SecurityBuffer::new(3, 2), &mut sub_reader));
    }

    #[test]
    fn skip_security_buffer() {
        let buf = [0u8; SECURITY_BUFFER_LEN];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.skip_security_buffer());
        assert!(reader.is_end_of_buffer());
        assert!(!reader.skip_security_buffer());
    }

    #[test]
    fn skip_security_buffer_past_eob() {
        // The buffer is one byte shorter than a security buffer.
        let buf = [0u8; SECURITY_BUFFER_LEN - 1];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.skip_security_buffer());
    }

    #[test]
    fn skip_security_buffer_with_validation_empty() {
        let buf = [0u8, 0, 0, 0, 0, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.skip_security_buffer_with_validation());
        assert!(reader.is_end_of_buffer());
        assert!(!reader.skip_security_buffer_with_validation());
    }

    #[test]
    fn skip_security_buffer_with_validation_valid() {
        // A valid security buffer that points to the 1 payload byte.
        let buf = [0x01u8, 0, 0x01, 0, SECURITY_BUFFER_LEN as u8, 0, 0, 0, 0xFF];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.skip_security_buffer_with_validation());
        assert_eq!(SECURITY_BUFFER_LEN, reader.get_cursor());
        assert!(!reader.skip_security_buffer_with_validation());
    }

    #[test]
    fn skip_security_buffer_with_validation_payload_length_past_eob() {
        // The length points past the end of the buffer.
        let buf = [0x02u8, 0, 0x02, 0, SECURITY_BUFFER_LEN as u8, 0, 0, 0, 0xFF];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.skip_security_buffer_with_validation());
    }

    #[test]
    fn skip_security_buffer_with_validation_payload_offset_past_eob() {
        // The offset points past the end of the buffer.
        let buf = [
            0x02u8,
            0,
            0x02,
            0,
            SECURITY_BUFFER_LEN as u8 + 1,
            0,
            0,
            0,
            0xFF,
        ];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.skip_security_buffer_with_validation());
    }

    #[test]
    fn skip_security_buffer_with_validation_zero_length_payload_offset_past_eob() {
        // The offset points past the end of the buffer, but the length is 0.
        let buf = [0u8, 0, 0, 0, SECURITY_BUFFER_LEN as u8 + 1, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.skip_security_buffer_with_validation());
        assert_eq!(SECURITY_BUFFER_LEN, reader.get_cursor());
    }

    #[test]
    fn skip_bytes() {
        let buf = [0u8; 8];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.skip_bytes(buf.len()));
        assert!(reader.is_end_of_buffer());
        assert!(!reader.skip_bytes(buf.len()));
    }

    #[test]
    fn skip_bytes_past_eob() {
        let buf = [0u8; 8];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.skip_bytes(buf.len() + 1));
    }

    #[test]
    fn match_signature_too_short() {
        let buf = [0u8; 7];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.can_read(7));
        assert!(!reader.match_signature());
    }

    #[test]
    fn match_signature_no_match() {
        // The last byte should be a 0.
        let buf = *b"NTLMSSP\xff";
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.can_read(8));
        assert!(!reader.match_signature());
    }

    #[test]
    fn match_signature_ok() {
        let buf = *b"NTLMSSP\0";
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.match_signature());
        assert!(reader.is_end_of_buffer());
    }

    #[test]
    fn read_invalid_message_type() {
        // Only 0x01, 0x02 and 0x03 are valid message types.
        let buf = [0x04u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut message_type = MessageType::Negotiate;
        assert!(!reader.read_message_type(&mut message_type));
    }

    #[test]
    fn read_message_type_negotiate() {
        let buf = [MessageType::Negotiate as u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut message_type = MessageType::Challenge;
        assert!(reader.read_message_type(&mut message_type));
        assert_eq!(MessageType::Negotiate, message_type);
        assert!(reader.is_end_of_buffer());
    }

    #[test]
    fn read_message_type_challenge() {
        let buf = [MessageType::Challenge as u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut message_type = MessageType::Negotiate;
        assert!(reader.read_message_type(&mut message_type));
        assert_eq!(MessageType::Challenge, message_type);
        assert!(reader.is_end_of_buffer());
    }

    #[test]
    fn read_message_type_authenticate() {
        let buf = [MessageType::Authenticate as u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut message_type = MessageType::Negotiate;
        assert!(reader.read_message_type(&mut message_type));
        assert_eq!(MessageType::Authenticate, message_type);
        assert!(reader.is_end_of_buffer());
    }

    #[test]
    fn match_message_type_authenticate() {
        let buf = [MessageType::Authenticate as u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.match_message_type(MessageType::Authenticate));
        assert!(reader.is_end_of_buffer());
    }

    #[test]
    fn match_message_type_invalid() {
        // Only 0x01, 0x02 and 0x03 are valid message types.
        let buf = [0x04u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.match_message_type(MessageType::Authenticate));
    }

    #[test]
    fn match_message_type_mismatch() {
        let buf = [MessageType::Challenge as u8, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.match_message_type(MessageType::Authenticate));
    }

    #[test]
    fn match_authenticate_header() {
        let mut buf = [0u8; 12];
        buf[..8].copy_from_slice(b"NTLMSSP\0");
        buf[8] = MessageType::Authenticate as u8;
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.match_message_header(MessageType::Authenticate));
        assert!(reader.is_end_of_buffer());
    }

    #[test]
    fn match_authenticate_header_mismatch() {
        let mut buf = [0u8; 12];
        buf[..8].copy_from_slice(b"NTLMSSP\0");
        buf[8] = MessageType::Challenge as u8;
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.match_message_type(MessageType::Authenticate));
    }

    #[test]
    fn match_zeros() {
        let buf = [0u8; 6];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.match_zeros(buf.len()));
        assert!(reader.is_end_of_buffer());
        assert!(!reader.match_zeros(1));
    }

    #[test]
    fn match_zeros_fail() {
        let buf = [0u8, 0, 0, 0, 0, 0xFF];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.match_zeros(buf.len()));
    }

    #[test]
    fn match_empty_security_buffer() {
        let buf = [0u8; SECURITY_BUFFER_LEN];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.match_empty_security_buffer());
        assert!(reader.is_end_of_buffer());
        assert!(!reader.match_empty_security_buffer());
    }

    #[test]
    fn match_empty_security_buffer_length_zero_offset_end() {
        let buf = [0u8, 0, 0, 0, 0x08, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(reader.match_empty_security_buffer());
        assert!(reader.is_end_of_buffer());
    }

    #[test]
    fn match_empty_security_buffer_length_zero_past_eob() {
        let buf = [0u8, 0, 0, 0, 0x09, 0, 0, 0];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.match_empty_security_buffer());
    }

    #[test]
    fn match_empty_security_buffer_length_non_zero_length() {
        let buf = [0x01u8, 0, 0, 0, 0x08, 0, 0, 0, 0xff];
        let mut reader = NtlmBufferReader::new(&buf);
        assert!(!reader.match_empty_security_buffer());
    }

    #[test]
    fn read_av_pair_header() {
        let buf = [0x06u8, 0x00, 0x11, 0x22];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut actual_avid = 0u16;
        let mut actual_avlen = 0u16;
        assert!(reader.read_av_pair_header(&mut actual_avid, &mut actual_avlen));
        assert_eq!(TargetInfoAvId::Flags as u16, actual_avid);
        assert_eq!(0x2211, actual_avlen);
        assert!(reader.is_end_of_buffer());
        assert!(!reader.read_av_pair_header(&mut actual_avid, &mut actual_avlen));
    }

    #[test]
    fn read_av_pair_header_past_eob() {
        let buf = [0x06u8, 0x00, 0x11];
        let mut reader = NtlmBufferReader::new(&buf);
        let mut avid = 0u16;
        let mut avlen = 0u16;
        assert!(!reader.read_av_pair_header(&mut avid, &mut avlen));
    }
}
