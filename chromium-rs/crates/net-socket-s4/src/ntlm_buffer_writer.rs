// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ntlm/ntlm_buffer_writer.h` and `net/ntlm/ntlm_buffer_writer.cc`.
//!
//! A writer fills a fixed-size buffer with little-endian NTLM fields, and
//! moves its cursor forward. Each write returns false, and changes nothing,
//! when the bytes do not fit.
//!
//! The string writers take the bytes that the C++ takes. UTF-8 that is not
//! valid is replaced with U+FFFD when it is converted to UTF-16, as
//! `base::UTF8ToUTF16` does. The same holds for an unpaired surrogate when
//! UTF-16 is converted to UTF-8.

use net_base_s7::ntlm_constants::{
    AvPair, MessageType, NegotiateFlags, SecurityBuffer, TargetInfoAvId, AV_PAIR_HEADER_LEN,
    SIGNATURE,
};

/// Writes NTLM messages into a buffer of a fixed length.
#[derive(Debug, Default)]
pub struct NtlmBufferWriter {
    buffer: Vec<u8>,
    cursor: usize,
}

impl NtlmBufferWriter {
    /// Creates a writer for a buffer of `buffer_len` zero bytes.
    pub fn new(buffer_len: usize) -> Self {
        Self {
            buffer: vec![0; buffer_len],
            cursor: 0,
        }
    }

    /// The length of the buffer.
    pub fn get_length(&self) -> usize {
        self.buffer.len()
    }

    /// The position of the cursor.
    pub fn get_cursor(&self) -> usize {
        self.cursor
    }

    /// Whether the cursor is at the end of the buffer.
    pub fn is_end_of_buffer(&self) -> bool {
        self.cursor >= self.get_length()
    }

    /// The buffer, with everything that has been written and what is left.
    pub fn get_buffer(&self) -> &[u8] {
        &self.buffer
    }

    /// Takes the buffer. The writer is consumed, where the C++ leaves an empty
    /// buffer behind.
    pub fn pass(self) -> Vec<u8> {
        self.buffer
    }

    /// Whether there are `len` more bytes between the current cursor position
    /// and the end of the buffer.
    pub fn can_write(&self, len: usize) -> bool {
        if len == 0 {
            return true;
        }
        if self.buffer.is_empty() {
            return false;
        }
        debug_assert!(self.get_cursor() <= self.get_length());
        len <= self.get_length() && self.get_cursor() <= self.get_length() - len
    }

    /// Writes `value` as 16 bits, little endian. Returns false if fewer than 2
    /// bytes are left.
    #[must_use]
    pub fn write_uint16(&mut self, value: u16) -> bool {
        self.write_le_bytes(&value.to_le_bytes())
    }

    /// Writes `value` as 32 bits, little endian. Returns false if fewer than 4
    /// bytes are left.
    #[must_use]
    pub fn write_uint32(&mut self, value: u32) -> bool {
        self.write_le_bytes(&value.to_le_bytes())
    }

    /// Writes `value` as 64 bits, little endian. Returns false if fewer than 8
    /// bytes are left.
    #[must_use]
    pub fn write_uint64(&mut self, value: u64) -> bool {
        self.write_le_bytes(&value.to_le_bytes())
    }

    /// Writes `flags` as a 32 bit unsigned value, little endian.
    #[must_use]
    pub fn write_flags(&mut self, flags: NegotiateFlags) -> bool {
        self.write_uint32(flags.0)
    }

    /// Writes the bytes of `bytes`. Returns false if they do not fit.
    #[must_use]
    pub fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return true;
        }
        if !self.can_write(bytes.len()) {
            return false;
        }
        let Some(dest) = self.span_at_cursor_mut(bytes.len()) else {
            return false;
        };
        dest.copy_from_slice(bytes);
        self.advance_cursor(bytes.len());
        true
    }

    /// Writes `count` zero bytes. Returns false if they do not fit.
    #[must_use]
    pub fn write_zeros(&mut self, count: usize) -> bool {
        if count == 0 {
            return true;
        }
        if !self.can_write(count) {
            return false;
        }
        let Some(dest) = self.span_at_cursor_mut(count) else {
            return false;
        };
        dest.fill(0);
        self.advance_cursor(count);
        true
    }

    /// Writes a security buffer: the length twice (the allocation is always the
    /// length), then the offset. See [MS-NLMP] Section 2.2.2.1.
    #[must_use]
    pub fn write_security_buffer(&mut self, sec_buf: SecurityBuffer) -> bool {
        self.write_uint16(sec_buf.length)
            && self.write_uint16(sec_buf.length)
            && self.write_uint32(sec_buf.offset)
    }

    /// Writes an AvPair header: the identifier of the following payload, then
    /// its length. See [MS-NLMP] Section 2.2.2.1.
    #[must_use]
    pub fn write_av_pair_header(&mut self, avid: TargetInfoAvId, avlen: u16) -> bool {
        if !self.can_write(AV_PAIR_HEADER_LEN) {
            return false;
        }
        let result = self.write_uint16(avid as u16) && self.write_uint16(avlen);
        debug_assert!(result);
        result
    }

    /// Writes an AvPair header for `pair`.
    #[must_use]
    pub fn write_av_pair_header_for(&mut self, pair: &AvPair) -> bool {
        self.write_av_pair_header(pair.avid, pair.avlen)
    }

    /// Writes the special AvPair header with both fields zero. It marks the end
    /// of the AvPair list.
    #[must_use]
    pub fn write_av_pair_terminator(&mut self) -> bool {
        self.write_av_pair_header(TargetInfoAvId::Eol, 0)
    }

    /// Writes an AvPair header and its payload. For the `Flags` identifier the
    /// payload is the flags of `pair`, and `buffer` is not used. Otherwise the
    /// payload is `buffer`.
    #[must_use]
    pub fn write_av_pair(&mut self, pair: &AvPair) -> bool {
        if !self.write_av_pair_header_for(pair) {
            return false;
        }
        if pair.avid == TargetInfoAvId::Flags {
            if pair.avlen != 4 {
                return false;
            }
            return self.write_uint32(pair.flags.0);
        }
        self.write_bytes(&pair.buffer)
    }

    /// Writes the bytes of a string of 8 bit characters. Only the hostname goes
    /// through here when Unicode was not negotiated. The encoding is not
    /// relevant.
    #[must_use]
    pub fn write_utf8_string(&mut self, str: &[u8]) -> bool {
        self.write_bytes(str)
    }

    /// Converts UTF-16 to UTF-8 and writes the 8 bit characters. Unpaired
    /// surrogates become U+FFFD.
    #[must_use]
    pub fn write_utf16_as_utf8_string(&mut self, str: &[u16]) -> bool {
        let utf8 = String::from_utf16_lossy(str);
        self.write_utf8_string(utf8.as_bytes())
    }

    /// Converts UTF-8 to UTF-16 and writes it in little-endian byte order.
    /// Invalid UTF-8 becomes U+FFFD.
    #[must_use]
    pub fn write_utf8_as_utf16_string(&mut self, str: &[u8]) -> bool {
        let unicode: Vec<u16> = String::from_utf8_lossy(str).encode_utf16().collect();
        self.write_utf16_string(&unicode)
    }

    /// Writes UTF-16 code units in little-endian byte order.
    #[must_use]
    pub fn write_utf16_string(&mut self, str: &[u16]) -> bool {
        if str.len() > usize::MAX / 2 {
            return false;
        }
        let num_bytes = str.len() * 2;
        if num_bytes == 0 {
            return true;
        }
        if !self.can_write(num_bytes) {
            return false;
        }
        let Some(dest) = self.span_at_cursor_mut(num_bytes) else {
            return false;
        };
        for (chunk, unit) in dest.chunks_exact_mut(2).zip(str) {
            chunk.copy_from_slice(&unit.to_le_bytes());
        }
        self.advance_cursor(num_bytes);
        true
    }

    /// Writes the 8 byte NTLM signature "NTLMSSP\0".
    #[must_use]
    pub fn write_signature(&mut self) -> bool {
        self.write_bytes(SIGNATURE)
    }

    /// Writes `message_type` as a 32 bit value.
    #[must_use]
    pub fn write_message_type(&mut self, message_type: MessageType) -> bool {
        self.write_uint32(message_type as u32)
    }

    /// Writes the signature, then the message type.
    #[must_use]
    pub fn write_message_header(&mut self, message_type: MessageType) -> bool {
        self.write_signature() && self.write_message_type(message_type)
    }

    /// Writes `value` in little-endian order. The write fails, and moves nothing,
    /// if the bytes do not fit in the buffer.
    fn write_le_bytes(&mut self, value: &[u8]) -> bool {
        let len = value.len();
        let Some(dest) = self.span_at_cursor_mut(len) else {
            return false;
        };
        dest.copy_from_slice(value);
        self.advance_cursor(len);
        true
    }

    /// Sets the cursor position. The callers check the bounds first, with
    /// [`NtlmBufferWriter::get_length`] or [`NtlmBufferWriter::can_write`].
    fn set_cursor(&mut self, cursor: usize) {
        debug_assert!(!self.buffer.is_empty() && cursor <= self.get_length());
        self.cursor = cursor;
    }

    /// Advances the cursor by `count`.
    fn advance_cursor(&mut self, count: usize) {
        self.set_cursor(self.get_cursor() + count);
    }

    /// The `length` bytes from the cursor, or `None` if they are not in the
    /// buffer. `write_*` calls check the bounds before this, so `None` is not
    /// expected.
    fn span_at_cursor_mut(&mut self, length: usize) -> Option<&mut [u8]> {
        let start = self.cursor;
        self.buffer.get_mut(start..start.checked_add(length)?)
    }
}

#[cfg(test)]
#[path = "ntlm_buffer_writer_tests.rs"]
mod tests;
