// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/bit_reader_unittest.cc`.

use crate::bit_reader::BitReader;

fn set_bit(buf: &mut [u8], bit_pos: usize) {
    let byte_pos = bit_pos / 8;
    let bit = bit_pos - byte_pos * 8;
    buf[byte_pos] |= 1 << (7 - bit);
}

#[test]
fn normal_operation_test() {
    let mut value8: u8;
    let mut value64: u64;

    // 0101 0101 1001 1001 repeats 4 times
    let buffer: [u8; 8] = [0x55, 0x99, 0x55, 0x99, 0x55, 0x99, 0x55, 0x99];

    // Initialize with 6 bytes only.
    let mut reader1 = BitReader::new(&buffer[..6]);
    value8 = 0;
    assert!(reader1.read_bits(1, &mut value8));
    assert_eq!(value8, 0);
    assert!(reader1.read_bits(8, &mut value8));
    assert_eq!(value8, 0xab); // 1010 1011
    value64 = 0;
    assert!(reader1.read_bits(7, &mut value64));
    assert!(reader1.read_bits(32, &mut value64));
    assert_eq!(value64, 0x55995599u64);
    assert!(!reader1.read_bits(1, &mut value8));
    value8 = 0xff;
    assert!(reader1.read_bits(0, &mut value8));
    assert_eq!(value8, 0);

    let mut reader2 = BitReader::new(&buffer);
    assert!(reader2.read_bits(64, &mut value64));
    assert_eq!(value64, 0x5599_5599_5599_5599u64);
    assert!(!reader2.read_bits(1, &mut value8));
    assert!(reader2.read_bits(0, &mut value8));
}

#[test]
fn read_beyond_end_test() {
    let mut value8: u8 = 0;
    let buffer: [u8; 1] = [0x12];
    let mut reader1 = BitReader::new(&buffer);
    assert!(reader1.read_bits(4, &mut value8));
    assert!(!reader1.read_bits(5, &mut value8));
    assert!(!reader1.read_bits(1, &mut value8));
    assert!(reader1.read_bits(0, &mut value8));
}

#[test]
fn skip_bits_test() {
    let mut value8: u8 = 0;
    let buffer: [u8; 15] = [0x0a, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let mut reader1 = BitReader::new(&buffer);
    assert!(reader1.skip_bits(2));
    assert!(reader1.read_bits(3, &mut value8));
    assert_eq!(value8, 1);
    assert!(reader1.skip_bits(11));
    assert!(reader1.read_bits(8, &mut value8));
    assert_eq!(value8, 3);
    assert!(reader1.skip_bits(76));
    assert!(reader1.read_bits(4, &mut value8));
    assert_eq!(value8, 13);
    assert!(!reader1.skip_bits(100));
    assert!(reader1.skip_bits(0));
    assert!(!reader1.skip_bits(1));
}

#[test]
fn variable_skip_bits_test() {
    let mut buffer = [0u8; 256];

    // The test alternates between reads and skips. Each pair is the number of
    // bits to read and the number of bits to skip.
    let pattern_read_skip: [(usize, usize); 9] = [
        (5, 17),
        (4, 34),
        (0, 44),
        (3, 4), // Note: aligned read.
        (7, 7), // Note: both read and skip cross a byte boundary.
        (17, 68),
        (7, 102),
        (9, 204),
        (3, 408),
    ];

    // Set bits to one only for the first and last bit of each read.
    let mut pos = 0usize;
    for (read_bit_count, skip_bit_count) in pattern_read_skip {
        if read_bit_count > 0 {
            set_bit(&mut buffer, pos);
            set_bit(&mut buffer, pos + read_bit_count - 1);
            pos += read_bit_count;
        }
        pos += skip_bit_count;
    }

    let mut bit_reader = BitReader::new(&buffer);
    assert_eq!(bit_reader.bits_available(), buffer.len() * 8);
    for (read_bit_count, skip_bit_count) in pattern_read_skip {
        if read_bit_count > 0 {
            let mut value: u32 = 0;
            assert!(bit_reader.read_bits(read_bit_count, &mut value));
            assert_eq!(value, 1u32 | (1u32 << (read_bit_count - 1)));
        }
        assert!(bit_reader.skip_bits(skip_bit_count));
    }
}

#[test]
fn bits_read_test() {
    let mut value: u32 = 0;
    let mut flag = false;
    let buffer: [u8; 15] = [0x0a, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let mut reader1 = BitReader::new(&buffer);
    assert_eq!(reader1.bits_available(), 120);
    assert!(reader1.skip_bits(2));
    assert_eq!(reader1.bits_read(), 2);
    assert_eq!(reader1.bits_available(), 118);
    assert!(reader1.read_bits(3, &mut value));
    assert_eq!(reader1.bits_read(), 5);
    assert_eq!(reader1.bits_available(), 115);
    assert!(reader1.read_flag(&mut flag));
    assert_eq!(reader1.bits_read(), 6);
    assert_eq!(reader1.bits_available(), 114);
    assert!(reader1.skip_bits(76));
    assert_eq!(reader1.bits_read(), 82);
    assert_eq!(reader1.bits_available(), 38);
}
