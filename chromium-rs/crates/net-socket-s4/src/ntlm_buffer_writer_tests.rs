// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `ntlm_buffer_writer.rs`, the port of
//! `net/ntlm/ntlm_buffer_writer_unittest.cc`.
//!
//! The C++ tests also compare the data pointer of an empty buffer with null.
//! A Rust slice has no null value, so those comparisons are left out. The
//! lengths and contents are checked as in the C++.

use net_base_s7::ntlm_constants::{
    AvPair, MessageType, SecurityBuffer, TargetInfoAvId, AV_PAIR_HEADER_LEN, SECURITY_BUFFER_LEN,
    SIGNATURE_LEN,
};

use crate::ntlm_buffer_writer::NtlmBufferWriter;

fn byte_at(writer: &NtlmBufferWriter, index: usize) -> u8 {
    assert!(index < writer.get_length());
    writer.get_buffer()[index]
}

#[test]
fn initialization() {
    let writer = NtlmBufferWriter::new(1);
    assert_eq!(1, writer.get_length());
    assert_eq!(1, writer.get_buffer().len());
    assert_eq!(0, writer.get_cursor());
    assert!(!writer.is_end_of_buffer());
    assert!(writer.can_write(1));
    assert!(!writer.can_write(2));
}

#[test]
fn empty_write() {
    let mut writer = NtlmBufferWriter::new(0);
    assert_eq!(0, writer.get_length());
    assert_eq!(0, writer.get_buffer().len());
    assert_eq!(0, writer.get_cursor());

    // An empty (zero-byte) write into a zero-byte writer should succeed as a
    // no-op.
    let b: Vec<u8> = Vec::new();
    assert!(writer.can_write(0));
    assert!(writer.write_bytes(&b));
    assert_eq!(0, writer.get_length());
    assert_eq!(0, writer.get_buffer().len());
    assert_eq!(0, writer.get_cursor());

    // An empty (zero-byte) write into a non-zero-byte writer should succeed as
    // a no-op.
    let mut writer2 = NtlmBufferWriter::new(1);
    assert_eq!(1, writer2.get_length());
    assert_eq!(1, writer2.get_buffer().len());
    assert_eq!(0, writer2.get_cursor());
    assert!(writer2.can_write(0));
    assert!(writer2.write_bytes(&b));
    assert_eq!(1, writer2.get_length());
    assert_eq!(1, writer2.get_buffer().len());
    assert_eq!(0, writer2.get_cursor());
}

#[test]
fn write16() {
    let expected: [u8; 2] = [0x22, 0x11];
    let value: u16 = 0x1122;
    let mut writer = NtlmBufferWriter::new(std::mem::size_of::<u16>());
    assert!(writer.write_uint16(value));
    assert!(writer.is_end_of_buffer());
    assert_eq!(expected.len(), writer.get_length());
    assert!(!writer.write_uint16(value));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write16_past_eob() {
    let mut writer = NtlmBufferWriter::new(std::mem::size_of::<u16>() - 1);
    assert!(!writer.write_uint16(0));
    assert_eq!(0, writer.get_cursor());
}

#[test]
fn write32() {
    let expected: [u8; 4] = [0x44, 0x33, 0x22, 0x11];
    let value: u32 = 0x1122_3344;
    let mut writer = NtlmBufferWriter::new(std::mem::size_of::<u32>());
    assert!(writer.write_uint32(value));
    assert!(writer.is_end_of_buffer());
    assert!(!writer.write_uint32(value));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write32_past_eob() {
    let mut writer = NtlmBufferWriter::new(std::mem::size_of::<u32>() - 1);
    assert!(!writer.write_uint32(0));
    assert_eq!(0, writer.get_cursor());
}

#[test]
fn write64() {
    let expected: [u8; 8] = [0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11];
    let value: u64 = 0x1122_3344_5566_7788;
    let mut writer = NtlmBufferWriter::new(std::mem::size_of::<u64>());
    assert!(writer.write_uint64(value));
    assert!(writer.is_end_of_buffer());
    assert!(!writer.write_uint64(value));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write64_past_eob() {
    let mut writer = NtlmBufferWriter::new(std::mem::size_of::<u64>() - 1);
    assert!(!writer.write_uint64(0));
    assert_eq!(0, writer.get_cursor());
}

#[test]
fn write_bytes() {
    let expected: [u8; 8] = [0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11];
    let mut writer = NtlmBufferWriter::new(expected.len());
    assert!(writer.write_bytes(&expected));
    assert_eq!(expected.as_slice(), writer.get_buffer());
    assert!(writer.is_end_of_buffer());
    assert!(!writer.write_bytes(&expected[..1]));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write_bytes_past_eob() {
    let buffer = [0u8; 8];
    let mut writer = NtlmBufferWriter::new(buffer.len() - 1);
    assert!(!writer.write_bytes(&buffer));
}

#[test]
fn write_security_buffer() {
    let expected: [u8; 8] = [0x22, 0x11, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55];
    let length: u16 = 0x1122;
    let offset: u32 = 0x5566_7788;
    let mut writer = NtlmBufferWriter::new(SECURITY_BUFFER_LEN);
    assert!(writer.write_security_buffer(SecurityBuffer::new(offset, length)));
    assert!(writer.is_end_of_buffer());
    assert!(!writer.write_security_buffer(SecurityBuffer::new(offset, length)));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write_security_buffer_past_eob() {
    let sec_buf = SecurityBuffer::default();
    let mut writer = NtlmBufferWriter::new(SECURITY_BUFFER_LEN - 1);
    assert!(!writer.write_security_buffer(sec_buf));
}

#[test]
fn write_narrow_string() {
    let expected: [u8; 8] = *b"12345678";
    let value = b"12345678";
    let mut writer = NtlmBufferWriter::new(value.len());
    assert!(writer.write_utf8_string(value));
    assert!(writer.is_end_of_buffer());
    assert!(!writer.write_utf8_string(value));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write_ascii_string_past_eob() {
    let str = b"12345678";
    let mut writer = NtlmBufferWriter::new(str.len() - 1);
    assert!(!writer.write_utf8_string(str));
}

#[test]
fn write_utf16_string() {
    let expected: [u8; 16] = [
        b'1', 0, b'2', 0, b'3', 0, b'4', 0, b'5', 0, b'6', 0, b'7', 0, b'8', 0,
    ];
    let value: Vec<u16> = "12345678".encode_utf16().collect();
    let mut writer = NtlmBufferWriter::new(value.len() * 2);
    assert!(writer.write_utf16_string(&value));
    assert!(writer.is_end_of_buffer());
    assert!(!writer.write_utf16_string(&value));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write_utf16_string_past_eob() {
    let str: Vec<u16> = "12345678".encode_utf16().collect();
    let mut writer = NtlmBufferWriter::new(str.len() * 2 - 1);
    assert!(!writer.write_utf16_string(&str));
}

#[test]
fn write_utf8_as_utf16_string() {
    let expected: [u8; 16] = [
        b'1', 0, b'2', 0, b'3', 0, b'4', 0, b'5', 0, b'6', 0, b'7', 0, b'8', 0,
    ];
    let input = b"12345678";
    let mut writer = NtlmBufferWriter::new(input.len() * 2);
    assert!(writer.write_utf8_as_utf16_string(input));
    assert!(writer.is_end_of_buffer());
    assert!(!writer.write_utf8_as_utf16_string(input));
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write_signature() {
    let expected: [u8; 8] = [b'N', b'T', b'L', b'M', b'S', b'S', b'P', 0];
    let mut writer = NtlmBufferWriter::new(SIGNATURE_LEN);
    assert!(writer.write_signature());
    assert!(writer.is_end_of_buffer());
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write_signature_past_eob() {
    let mut writer = NtlmBufferWriter::new(1);
    assert!(!writer.write_signature());
}

#[test]
fn write_message_type() {
    let mut writer = NtlmBufferWriter::new(4);
    assert!(writer.write_message_type(MessageType::Negotiate));
    assert!(writer.is_end_of_buffer());
    assert_eq!(MessageType::Negotiate as u32 as u8, byte_at(&writer, 0));
    assert_eq!(0, byte_at(&writer, 1));
    assert_eq!(0, byte_at(&writer, 2));
    assert_eq!(0, byte_at(&writer, 3));
}

#[test]
fn write_message_type_past_eob() {
    let mut writer = NtlmBufferWriter::new(std::mem::size_of::<u32>() - 1);
    assert!(!writer.write_message_type(MessageType::Negotiate));
}

#[test]
fn write_av_pair_header() {
    let expected: [u8; 4] = [0x06, 0x00, 0x11, 0x22];
    let mut writer = NtlmBufferWriter::new(expected.len());
    assert!(writer.write_av_pair_header(TargetInfoAvId::Flags, 0x2211));
    assert!(writer.is_end_of_buffer());
    assert_eq!(expected.as_slice(), writer.get_buffer());
}

#[test]
fn write_av_pair_header_past_eob() {
    let mut writer = NtlmBufferWriter::new(AV_PAIR_HEADER_LEN - 1);
    assert!(!writer.write_av_pair_header(TargetInfoAvId::Flags, 0x2211));
    assert_eq!(0, writer.get_cursor());
}

#[test]
fn write_av_pair_flags_and_terminator() {
    // The flags pair writes its flags as the payload, with a length of four.
    let mut flags_pair = AvPair::new(TargetInfoAvId::Flags, 4);
    flags_pair.flags.0 = 0x0000_0002;
    let mut writer = NtlmBufferWriter::new(8 + 4);
    assert!(writer.write_av_pair(&flags_pair));
    assert!(writer.write_av_pair_terminator());
    assert!(writer.is_end_of_buffer());
    assert_eq!(
        [0x06, 0x00, 0x04, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        // The 12-byte buffer: the flags pair is 8 bytes, the terminator 4.
        writer.get_buffer()[..12]
    );
}

#[test]
fn write_av_pair_flags_with_wrong_length_fails() {
    let pair = AvPair::new(TargetInfoAvId::Flags, 8);
    let mut writer = NtlmBufferWriter::new(64);
    assert!(!writer.write_av_pair(&pair));
}

#[test]
fn write_utf16_as_utf8_replaces_unpaired_surrogates() {
    // An unpaired surrogate is written as U+FFFD, three bytes in UTF-8.
    let input = [u16::from(b'a'), 0xD800, u16::from(b'b')];
    let mut writer = NtlmBufferWriter::new(5);
    assert!(writer.write_utf16_as_utf8_string(&input));
    assert_eq!(b"a\xEF\xBF\xBDb".as_slice(), writer.get_buffer());
}

#[test]
fn write_utf8_as_utf16_replaces_invalid_bytes() {
    // A byte that is not UTF-8 becomes U+FFFD, and the bytes are not lost.
    let input = [b'a', 0xFF, b'b'];
    let mut writer = NtlmBufferWriter::new(6);
    assert!(writer.write_utf8_as_utf16_string(&input));
    assert_eq!(
        [b'a', 0, 0xFD, 0xFF, b'b', 0].as_slice(),
        writer.get_buffer()
    );
}

#[test]
fn write_message_header_writes_signature_then_type() {
    let mut writer = NtlmBufferWriter::new(SIGNATURE_LEN + 4);
    assert!(writer.write_message_header(MessageType::Challenge));
    assert!(writer.is_end_of_buffer());
    assert_eq!(b"NTLMSSP\0".as_slice(), &writer.get_buffer()[..8]);
    assert_eq!(2, byte_at(&writer, 8));
}

#[test]
fn write_zeros_clears_bytes() {
    let mut writer = NtlmBufferWriter::new(4);
    assert!(writer.write_zeros(3));
    assert_eq!([0, 0, 0, 0].as_slice(), writer.get_buffer());
    assert!(!writer.write_zeros(2));
}
