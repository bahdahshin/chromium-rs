// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `rel32_utils`, ported from `rel32_utils_unittest.cc`.
//!
//! The C++ writer tests keep one writer and read the bytes between its calls.
//! A Rust writer holds the mutable view of the bytes, so each call here makes a
//! writer, calls `put_next()` and drops it before the bytes are read. A writer
//! keeps only caches, so this gives the same results.

use super::*;
use crate::arm_utils::{
    AddrTraitsA24, AddrTraitsImmd14, AddrTraitsImmd19, AddrTraitsImmd26, AddrTraitsT11,
    AddrTraitsT20, AddrTraitsT24, AddrTraitsT8,
};
use components_signin_s1::image_utils::ReferenceReader;
use components_zucchini_s1::address_translator::{Status, Unit};

/// `TestAddressTranslator`: a translator with one unit that maps
/// `[0, image_size)` to `[rva_begin, rva_begin + image_size)`.
fn test_address_translator(image_size: OffsetT, rva_begin: RvaT) -> AddressTranslator {
    let mut translator = AddressTranslator::new();
    assert_eq!(
        Status::Success,
        translator.initialize(vec![Unit {
            offset_begin: 0,
            offset_size: image_size,
            rva_begin,
            rva_size: image_size,
        }])
    );
    translator
}

/// Checks that `reader` emits and only emits `expected_refs`, in order.
fn check_reader(expected_refs: &[(OffsetT, OffsetT)], reader: &mut dyn ReferenceReader) {
    for &(location, target) in expected_refs {
        let reference = reader.get_next();
        assert_eq!(Some(Reference { location, target }), reference);
    }
    assert_eq!(None, reader.get_next()); // Nothing should be left.
}

/// Copies displacements from `bytes1` to `bytes2` and checks the results
/// against `bytes_exp_1_to_2`. Then repeats for `bytes2` and `bytes1`, with
/// `bytes_exp_2_to_1`. Empty expected bytes mean failure is expected. The copy
/// is made by `arm_copy_disp::<A>`.
fn check_copy<A: ArmAddrTraits>(
    bytes_exp_1_to_2: &[u8],
    bytes_exp_2_to_1: &[u8],
    bytes1: &[u8],
    bytes2: &[u8],
) {
    let run_test = |bytes_exp: &[u8], bytes_in: &[u8], bytes_out: &[u8]| {
        let mut out = bytes_out.to_vec();
        let buffer_in = ConstBufferView::new(bytes_in);
        let mut buffer_out = MutableBufferView::new(&mut out);
        if bytes_exp.is_empty() {
            assert!(!arm_copy_disp::<A>(buffer_in, 0, &mut buffer_out, 0));
        } else {
            assert!(arm_copy_disp::<A>(buffer_in, 0, &mut buffer_out, 0));
            assert_eq!(bytes_exp, out.as_slice());
        }
    };
    run_test(bytes_exp_1_to_2, bytes1, bytes2);
    run_test(bytes_exp_2_to_1, bytes2, bytes1);
}

/// Writes `reference` by an x86 writer that is dropped at once.
fn put_x86(bytes: &mut [u8], translator: &AddressTranslator, reference: Reference) {
    let mut writer = Rel32WriterX86::new(MutableBufferView::new(bytes), translator);
    writer.put_next(reference);
}

/// Writes `reference` by an ARM writer of type `A` that is dropped at once.
fn put_arm<A: ArmAddrTraits>(
    bytes: &mut [u8],
    translator: &AddressTranslator,
    reference: Reference,
) {
    let mut writer = Rel32WriterArm::<A>::new(translator, MutableBufferView::new(bytes));
    writer.put_next(reference);
}

/// Reads the `u32` at `pos` of `bytes`, in native byte order.
fn read_u32(bytes: &[u8], pos: usize) -> u32 {
    ConstBufferView::new(bytes).read::<u32>(pos)
}

#[test]
fn rel32_reader_x86() {
    const TEST_IMAGE_SIZE: OffsetT = 0x0010_0000;
    const RVA_BEGIN: RvaT = 0x0003_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    // For simplicity, test data is not real X86 machine code. We are only
    // including rel32 targets, without the full instructions.
    let bytes: [u8; 32] = [
        0xFF, 0xFF, 0xFF, 0xFF, // 00030000: (Filler)
        0xFF, 0xFF, 0xFF, 0xFF, // 0003000C: (Filler)
        0x04, 0x00, 0x00, 0x00, // 00030008: 00030010
        0xFF, 0xFF, 0xFF, 0xFF, // 0003000C: (Filler)
        0x00, 0x00, 0x00, 0x00, // 00030010: 00030014
        0xFF, 0xFF, 0xFF, 0xFF, // 00030014: (Filler)
        0xF4, 0xFF, 0xFF, 0xFF, // 00030018: 00030010
        0xE4, 0xFF, 0xFF, 0xFF, // 0003001C: 00030004
    ];
    let buffer = ConstBufferView::new(&bytes);
    // Specify rel32 locations directly, instead of parsing.
    let rel32_locations: VecDeque<OffsetT> = [0x0008, 0x0010, 0x0018, 0x001C].into_iter().collect();

    // Generate everything.
    let mut reader1 = Rel32ReaderX86::new(buffer, 0x0000, 0x0020, &rel32_locations, &translator);
    check_reader(
        &[
            (0x0008, 0x0010),
            (0x0010, 0x0014),
            (0x0018, 0x0010),
            (0x001C, 0x0004),
        ],
        &mut reader1,
    );

    // Exclude last.
    let mut reader2 = Rel32ReaderX86::new(buffer, 0x0000, 0x001C, &rel32_locations, &translator);
    check_reader(
        &[(0x0008, 0x0010), (0x0010, 0x0014), (0x0018, 0x0010)],
        &mut reader2,
    );

    // Only find one.
    let mut reader3 = Rel32ReaderX86::new(buffer, 0x000C, 0x0018, &rel32_locations, &translator);
    check_reader(&[(0x0010, 0x0014)], &mut reader3);
}

#[test]
fn rel32_writer_x86() {
    const TEST_IMAGE_SIZE: OffsetT = 0x0010_0000;
    const RVA_BEGIN: RvaT = 0x0003_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    let mut bytes = vec![0xFFu8; 32];
    put_x86(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0008,
            target: 0x0010,
        },
    );
    assert_eq!(0x0000_0004, read_u32(&bytes, 0x08)); // 00030008: 00030010
    put_x86(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0010,
            target: 0x0014,
        },
    );
    assert_eq!(0x0000_0000, read_u32(&bytes, 0x10)); // 00030010: 00030014
    put_x86(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0018,
            target: 0x0010,
        },
    );
    assert_eq!(0xFFFF_FFF4, read_u32(&bytes, 0x18)); // 00030018: 00030010
    put_x86(
        &mut bytes,
        &translator,
        Reference {
            location: 0x001C,
            target: 0x0004,
        },
    );
    assert_eq!(0xFFFF_FFE4, read_u32(&bytes, 0x1C)); // 0003001C: 00030004

    let expected: Vec<u8> = vec![
        0xFF, 0xFF, 0xFF, 0xFF, // 00030000: (Filler)
        0xFF, 0xFF, 0xFF, 0xFF, // 00030004: (Filler)
        0x04, 0x00, 0x00, 0x00, // 00030008: 00030010
        0xFF, 0xFF, 0xFF, 0xFF, // 0003000C: (Filler)
        0x00, 0x00, 0x00, 0x00, // 00030010: 00030014
        0xFF, 0xFF, 0xFF, 0xFF, // 00030014: (Filler)
        0xF4, 0xFF, 0xFF, 0xFF, // 00030018: 00030010
        0xE4, 0xFF, 0xFF, 0xFF, // 0003001C: 00030004
    ];
    assert_eq!(expected, bytes);
}

#[test]
fn rel32_reader_arm_aarch32() {
    const TEST_IMAGE_SIZE: OffsetT = 0x0010_0000;
    const RVA_BEGIN: RvaT = 0x0003_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    // A24.
    let bytes: [u8; 32] = [
        0xFF, 0xFF, 0xFF, 0xFF, // 00030000: (Filler)
        0xFF, 0xFF, 0xFF, 0xFF, // 00030004: (Filler)
        0x00, 0x00, 0x00, 0xEA, // 00030008: B   00030010 ; A24
        0xFF, 0xFF, 0xFF, 0xFF, // 0003000C: (Filler)
        0xFF, 0xFF, 0xFF, 0xEB, // 00030010: BL  00030014 ; A24
        0xFF, 0xFF, 0xFF, 0xFF, // 00030014: (Filler)
        0xFC, 0xFF, 0xFF, 0xEB, // 00030018: BL  00030010 ; A24
        0xF8, 0xFF, 0xFF, 0xEA, // 0003001C: B   00030004 ; A24
    ];
    let region = ConstBufferView::new(&bytes);
    // Specify rel32 locations directly, instead of parsing.
    let rel32_locations_a24: VecDeque<OffsetT> =
        [0x0008, 0x0010, 0x0018, 0x001C].into_iter().collect();

    // Generate everything.
    let mut reader1 = Rel32ReaderArm::<AddrTraitsA24>::new(
        &translator,
        region,
        &rel32_locations_a24,
        0x0000,
        0x0020,
    );
    check_reader(
        &[
            (0x0008, 0x0010),
            (0x0010, 0x0014),
            (0x0018, 0x0010),
            (0x001C, 0x0004),
        ],
        &mut reader1,
    );

    // Exclude last.
    let mut reader2 = Rel32ReaderArm::<AddrTraitsA24>::new(
        &translator,
        region,
        &rel32_locations_a24,
        0x0000,
        0x001C,
    );
    check_reader(
        &[(0x0008, 0x0010), (0x0010, 0x0014), (0x0018, 0x0010)],
        &mut reader2,
    );

    // Only find one.
    let mut reader3 = Rel32ReaderArm::<AddrTraitsA24>::new(
        &translator,
        region,
        &rel32_locations_a24,
        0x000C,
        0x0018,
    );
    check_reader(&[(0x0010, 0x0014)], &mut reader3);
}

#[test]
fn rel32_writer_arm_aarch32_easy() {
    const TEST_IMAGE_SIZE: OffsetT = 0x0010_0000;
    const RVA_BEGIN: RvaT = 0x0003_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    let mut bytes: Vec<u8> = vec![
        0xFF, 0xFF, // 00030000: (Filler)
        0x01, 0xDE, // 00030002: B   00030008 ; T8
        0xFF, 0xFF, 0xFF, 0xFF, // 00030004: (Filler)
        0x01, 0xE0, // 00030008: B   0003000E ; T11
        0xFF, 0xFF, // 0003000A: (Filler)
        0x80, 0xF3, 0x00, 0x80, // 0003000C: B   00030010 ; T20
    ];
    put_arm::<AddrTraitsT8>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0002,
            target: 0x0004,
        },
    );
    assert_eq!(0xFF, bytes[0x02]); // 00030002: B   00030004 ; T8
    assert_eq!(0xDE, bytes[0x03]);
    put_arm::<AddrTraitsT8>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0002,
            target: 0x000A,
        },
    );
    assert_eq!(0x02, bytes[0x02]); // 00030002: B   0003000A ; T8
    assert_eq!(0xDE, bytes[0x03]);

    put_arm::<AddrTraitsT11>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0008,
            target: 0x0008,
        },
    );
    assert_eq!(0xFE, bytes[0x08]); // 00030008: B   00030008 ; T11
    assert_eq!(0xE7, bytes[0x09]);
    put_arm::<AddrTraitsT11>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0008,
            target: 0x0010,
        },
    );
    assert_eq!(0x02, bytes[0x08]); // 00030008: B   00030010 ; T11
    assert_eq!(0xE0, bytes[0x09]);

    put_arm::<AddrTraitsT20>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x000C,
            target: 0x000A,
        },
    );
    assert_eq!(0xBF, bytes[0x0C]); // 0003000C: B   0003000A ; T20
    assert_eq!(0xF7, bytes[0x0D]);
    assert_eq!(0xFD, bytes[0x0E]);
    assert_eq!(0xAF, bytes[0x0F]);
    put_arm::<AddrTraitsT20>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x000C,
            target: 0x0010,
        },
    );
    assert_eq!(0x80, bytes[0x0C]); // 0003000C: B   00030010 ; T20
    assert_eq!(0xF3, bytes[0x0D]);
    assert_eq!(0x00, bytes[0x0E]);
    assert_eq!(0x80, bytes[0x0F]);
}

#[test]
fn rel32_writer_arm_aarch32_hard() {
    const TEST_IMAGE_SIZE: OffsetT = 0x1000_0000;
    const RVA_BEGIN: RvaT = 0x0C03_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    let mut bytes: Vec<u8> = vec![
        0xFF, 0xFF, // 0C030000: (Filler)
        0x00, 0xF0, 0x00, 0xB8, // 0C030002: B   0C030006 ; T24
        0xFF, 0xFF, 0xFF, 0xFF, // 0C030006: (Filler)
        0x00, 0xF0, 0x7A, 0xE8, // 0C03000A: BLX 0C030100 ; T24
        0xFF, 0xFF, // 0C03000E: (Filler)
        0x00, 0xF0, 0x7A, 0xE8, // 0C030010: BLX 0C030108 ; T24
    ];
    put_arm::<AddrTraitsT24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0002,
            target: 0x0000,
        },
    );
    assert_eq!(0xFF, bytes[0x02]); // 0C030002: B   0C030000 ; T24
    assert_eq!(0xF7, bytes[0x03]);
    assert_eq!(0xFD, bytes[0x04]);
    assert_eq!(0xBF, bytes[0x05]);
    put_arm::<AddrTraitsT24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0002,
            target: 0x0008,
        },
    );
    assert_eq!(0x00, bytes[0x02]); // 0C030002: B   0C030008 ; T24
    assert_eq!(0xF0, bytes[0x03]);
    assert_eq!(0x01, bytes[0x04]);
    assert_eq!(0xB8, bytes[0x05]);

    // BLX complication, with location that's not 4-byte aligned.
    put_arm::<AddrTraitsT24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x000A,
            target: 0x0010,
        },
    );
    assert_eq!(0x00, bytes[0x0A]); // 0C03000A: BLX 0C030010 ; T24
    assert_eq!(0xF0, bytes[0x0B]);
    assert_eq!(0x02, bytes[0x0C]);
    assert_eq!(0xE8, bytes[0x0D]);
    put_arm::<AddrTraitsT24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x000A,
            target: 0x0100,
        },
    );
    assert_eq!(0x00, bytes[0x0A]); // 0C03000A: BLX 0C030100 ; T24
    assert_eq!(0xF0, bytes[0x0B]);
    assert_eq!(0x7A, bytes[0x0C]);
    assert_eq!(0xE8, bytes[0x0D]);
    put_arm::<AddrTraitsT24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x000A,
            target: 0x0000,
        },
    );
    assert_eq!(0xFF, bytes[0x0A]); // 0C03000A: BLX 0C030000 ; T24
    assert_eq!(0xF7, bytes[0x0B]);
    assert_eq!(0xFA, bytes[0x0C]);
    assert_eq!(0xEF, bytes[0x0D]);

    // BLX complication, with location that's 4-byte aligned.
    put_arm::<AddrTraitsT24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0010,
            target: 0x0010,
        },
    );
    assert_eq!(0xFF, bytes[0x10]); // 0C030010: BLX 0C030010 ; T24
    assert_eq!(0xF7, bytes[0x11]);
    assert_eq!(0xFE, bytes[0x12]);
    assert_eq!(0xEF, bytes[0x13]);
    put_arm::<AddrTraitsT24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0010,
            target: 0x0108,
        },
    );
    assert_eq!(0x00, bytes[0x10]); // 0C030010: BLX 0C030108 ; T24
    assert_eq!(0xF0, bytes[0x11]);
    assert_eq!(0x7A, bytes[0x12]);
    assert_eq!(0xE8, bytes[0x13]);
}

// Test BLX encoding A2, which is an ARM instruction that switches to THUMB2,
// and therefore should have 2-byte alignment.
#[test]
fn aarch32_switch_to_thumb2() {
    const TEST_IMAGE_SIZE: OffsetT = 0x1000_0000;
    const RVA_BEGIN: RvaT = 0x0803_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    let mut bytes: Vec<u8> = vec![
        0xFF, 0xFF, 0x00, 0x00, // 08030000: (Filler)
        0x00, 0x00, 0x00, 0xFA, // 08030004: BLX 0803000C ; A24
    ];
    // To location that's 4-byte aligned.
    put_arm::<AddrTraitsA24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0004,
            target: 0x0100,
        },
    );
    assert_eq!(0x3D, bytes[0x04]); // 08030004: BLX 08030100 ; A24
    assert_eq!(0x00, bytes[0x05]);
    assert_eq!(0x00, bytes[0x06]);
    assert_eq!(0xFA, bytes[0x07]);
    // To location that's 2-byte aligned but not 4-byte aligned.
    put_arm::<AddrTraitsA24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0004,
            target: 0x0052,
        },
    );
    assert_eq!(0x11, bytes[0x04]); // 08030004: BLX 08030052 ; A24
    assert_eq!(0x00, bytes[0x05]);
    assert_eq!(0x00, bytes[0x06]);
    assert_eq!(0xFB, bytes[0x07]);
    // Clean slate code.
    put_arm::<AddrTraitsA24>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0004,
            target: 0x000C,
        },
    );
    assert_eq!(0x00, bytes[0x04]); // 08030004: BLX 0803000C ; A24
    assert_eq!(0x00, bytes[0x05]);
    assert_eq!(0x00, bytes[0x06]);
    assert_eq!(0xFA, bytes[0x07]);
}

#[test]
fn arm_copy_disp_aarch32() {
    let expect_fail: Vec<u8> = Vec::new();
    // Successful A24.
    check_copy::<AddrTraitsA24>(
        &[0x12, 0x34, 0x56, 0xEB], // 00000100: BL     0158D150
        &[0xA0, 0xC0, 0x0E, 0x2A], // 00000100: BCS    003B0388
        &[0x12, 0x34, 0x56, 0x2A], // 00000100: BCS    0158D150
        &[0xA0, 0xC0, 0x0E, 0xEB], // 00000100: BL     003B0388
    );
    // Successful T8.
    check_copy::<AddrTraitsT8>(
        &[0x12, 0xD5], // 00000100: BPL    00000128
        &[0xAB, 0xD8], // 00000100: BHI    0000005A
        &[0x12, 0xD8], // 00000100: BHI    00000128
        &[0xAB, 0xD5], // 00000100: BPL    0000005A
    );
    // Successful T11.
    check_copy::<AddrTraitsT11>(
        &[0xF5, 0xE0], // 00000100: B      000002EE
        &[0x12, 0xE7], // 00000100: B      FFFFFF28
        &[0xF5, 0xE0], // 00000100: B      000002EE
        &[0x12, 0xE7], // 00000100: B      FFFFFF28
    );
    // Failure if wrong copier is used.
    check_copy::<AddrTraitsT8>(&expect_fail, &expect_fail, &[0xF5, 0xE0], &[0x12, 0xE7]);
    // Successful T20.
    check_copy::<AddrTraitsT20>(
        &[0x41, 0xF2, 0xA5, 0x88], // 00000100: BLS.W   0008124E
        &[0x04, 0xF3, 0x3C, 0xA2], // 00000100: BGT.W   0004457C
        &[0x01, 0xF3, 0xA5, 0x88], // 00000100: BGT.W   0008124E
        &[0x44, 0xF2, 0x3C, 0xA2], // 00000100: BLS.W   0004457C
    );
    check_copy::<AddrTraitsT20>(
        &[0x7F, 0xF6, 0xFF, 0xAF], // 00000100: BLS.W   00000102
        &[0x00, 0xF3, 0x00, 0x80], // 00000100: BGT.W   00000104
        &[0x3F, 0xF7, 0xFF, 0xAF], // 00000100: BGT.W   00000102
        &[0x40, 0xF2, 0x00, 0x80], // 00000100: BLS.W   00000104
    );
    // Failure if wrong copier is used.
    check_copy::<AddrTraitsA24>(
        &expect_fail,
        &expect_fail,
        &[0x41, 0xF2, 0xA5, 0x88],
        &[0x84, 0xF3, 0x3C, 0xA2],
    );
    // T24: Mix B encoding T4 and BL encoding T1.
    check_copy::<AddrTraitsT24>(
        &[0xFF, 0xF7, 0xFF, 0xFF], // 00000100: BL      00000102
        &[0x00, 0xF0, 0x00, 0x90], // 00000100: B.W     00C00104
        &[0xFF, 0xF7, 0xFF, 0xBF], // 00000100: B.W     00000102
        &[0x00, 0xF0, 0x00, 0xD0], // 00000100: BL      00C00104
    );
    // Mix B encoding T4 and BLX encoding T2. Note that the forward direction
    // fails because B's target is invalid for BLX! It's possible to do "best
    // effort" copying to reduce diff -- but right now we're not doing this.
    check_copy::<AddrTraitsT24>(
        &expect_fail,
        &[0x00, 0xF0, 0x00, 0x90], // 00000100: B.W 00C00104
        &[0xFF, 0xF7, 0xFF, 0xBF], // 00000100: B.W     00000102
        &[0x00, 0xF0, 0x00, 0xC0], // 00000100: BLX     00C00104
    );
    // Success if B's target is valid for BLX.
    check_copy::<AddrTraitsT24>(
        &[0xFF, 0xF7, 0xFE, 0xEF], // 00000100: BLX     00000100
        &[0x00, 0xF0, 0x00, 0x90], // 00000100: B.W     00C00104
        &[0xFF, 0xF7, 0xFE, 0xBF], // 00000100: B.W     00000100
        &[0x00, 0xF0, 0x00, 0xC0], // 00000100: BLX     00C00104
    );
}

#[test]
fn rel32_reader_arm_aarch64() {
    const TEST_IMAGE_SIZE: OffsetT = 0x0010_0000;
    const RVA_BEGIN: RvaT = 0x0003_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    let bytes: [u8; 32] = [
        0xFF, 0xFF, 0xFF, 0xFF, // 00030000: (Filler)
        0xFF, 0xFF, 0xFF, 0xFF, // 00030004: (Filler)
        0x02, 0x00, 0x00, 0x14, // 00030008: B    00030010 ; Immd26
        0xFF, 0xFF, 0xFF, 0xFF, // 0003000C: (Filler)
        0x25, 0x00, 0x00, 0x35, // 00030010: CBNZ R5,00030014 ; Immd19
        0xFF, 0xFF, 0xFF, 0xFF, // 00030014: (Filler)
        0xCA, 0xFF, 0xFF, 0x54, // 00030018: BGE  00030010 ; Immd19
        0x4C, 0xFF, 0x8F, 0x36, // 0003001C: TBZ  X12,#17,00030004 ; Immd14
    ];
    let region = ConstBufferView::new(&bytes);

    // Generate Immd26. We specify rel32 locations directly.
    let rel32_locations_immd26: VecDeque<OffsetT> = [0x0008].into_iter().collect();
    let mut reader1 = Rel32ReaderArm::<AddrTraitsImmd26>::new(
        &translator,
        region,
        &rel32_locations_immd26,
        0x0000,
        0x0020,
    );
    check_reader(&[(0x0008, 0x0010)], &mut reader1);

    // Generate Immd19.
    let rel32_locations_immd19: VecDeque<OffsetT> = [0x0010, 0x0018].into_iter().collect();
    let mut reader2 = Rel32ReaderArm::<AddrTraitsImmd19>::new(
        &translator,
        region,
        &rel32_locations_immd19,
        0x0000,
        0x0020,
    );
    check_reader(&[(0x0010, 0x0014), (0x0018, 0x0010)], &mut reader2);

    // Generate Immd14.
    let rel32_locations_immd14: VecDeque<OffsetT> = [0x001C].into_iter().collect();
    let mut reader3 = Rel32ReaderArm::<AddrTraitsImmd14>::new(
        &translator,
        region,
        &rel32_locations_immd14,
        0x0000,
        0x0020,
    );
    check_reader(&[(0x001C, 0x0004)], &mut reader3);
}

#[test]
fn rel32_writer_arm_aarch64() {
    const TEST_IMAGE_SIZE: OffsetT = 0x0010_0000;
    const RVA_BEGIN: RvaT = 0x0003_0000;
    let translator = test_address_translator(TEST_IMAGE_SIZE, RVA_BEGIN);

    let mut bytes: Vec<u8> = vec![
        0xFF, 0xFF, 0xFF, 0xFF, // 00030000: (Filler)
        0xFF, 0xFF, 0xFF, 0xFF, // 00030004: (Filler)
        0x02, 0x00, 0x00, 0x14, // 00030008: B    00030010 ; Immd26
        0xFF, 0xFF, 0xFF, 0xFF, // 0003000C: (Filler)
        0x25, 0x00, 0x00, 0x35, // 00030010: CBNZ R5,00030014 ; Immd19
        0xFF, 0xFF, 0xFF, 0xFF, // 00030014: (Filler)
        0xCA, 0xFF, 0xFF, 0x54, // 00030018: BGE  00030010 ; Immd19
        0x4C, 0xFF, 0x8F, 0x36, // 0003001C: TBZ  X12,#17,00030004 ; Immd14
    ];
    put_arm::<AddrTraitsImmd26>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0008,
            target: 0x0000,
        },
    );
    assert_eq!(0xFE, bytes[0x08]); // 00030008: B    00030000 ; Immd26
    assert_eq!(0xFF, bytes[0x09]);
    assert_eq!(0xFF, bytes[0x0A]);
    assert_eq!(0x17, bytes[0x0B]);

    put_arm::<AddrTraitsImmd19>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0010,
            target: 0x0000,
        },
    );
    assert_eq!(0x85, bytes[0x10]); // 00030010: CBNZ R5,00030000 ; Immd19
    assert_eq!(0xFF, bytes[0x11]);
    assert_eq!(0xFF, bytes[0x12]);
    assert_eq!(0x35, bytes[0x13]);
    put_arm::<AddrTraitsImmd19>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x0018,
            target: 0x001C,
        },
    );
    assert_eq!(0x2A, bytes[0x18]); // 00030018: BGE  0003001C ; Immd19
    assert_eq!(0x00, bytes[0x19]);
    assert_eq!(0x00, bytes[0x1A]);
    assert_eq!(0x54, bytes[0x1B]);

    put_arm::<AddrTraitsImmd14>(
        &mut bytes,
        &translator,
        Reference {
            location: 0x001C,
            target: 0x0010,
        },
    );
    assert_eq!(0xAC, bytes[0x1C]); // 0003001C: TBZ  X12,#17,00030010 ; Immd14
    assert_eq!(0xFF, bytes[0x1D]);
    assert_eq!(0x8F, bytes[0x1E]);
    assert_eq!(0x36, bytes[0x1F]);
}

#[test]
fn arm_copy_disp_aarch64() {
    let expect_fail: Vec<u8> = Vec::new();
    // Successful Imm26.
    check_copy::<AddrTraitsImmd26>(
        &[0x12, 0x34, 0x56, 0x94], // 00000100: BL     0158D148
        &[0xA1, 0xC0, 0x0E, 0x17], // 00000100: B      FC3B0384
        &[0x12, 0x34, 0x56, 0x14], // 00000100: B      0158D148
        &[0xA1, 0xC0, 0x0E, 0x97], // 00000100: BL     FC3B0384
    );
    // Successful Imm19.
    check_copy::<AddrTraitsImmd19>(
        &[0x24, 0x12, 0x34, 0x54], // 00000100: BMI    00068344
        &[0xD7, 0xA5, 0xFC, 0xB4], // 00000100: CBZ    X23,FFFF95B8
        &[0x37, 0x12, 0x34, 0xB4], // 00000100: CBZ    X23,00068344
        &[0xC4, 0xA5, 0xFC, 0x54], // 00000100: BMI    FFFF95B8
    );
    // Successful Imm14.
    check_copy::<AddrTraitsImmd14>(
        &[0x00, 0x00, 0x00, 0x36], // 00000100: TBZ    X0,#0,00000100
        &[0xFF, 0xFF, 0xFF, 0xB7], // 00000100: TBNZ   ZR,#63,000000FC
        &[0x1F, 0x00, 0xF8, 0xB7], // 00000100: TBNZ   ZR,#63,00000100
        &[0xE0, 0xFF, 0x07, 0x36], // 00000100: TBZ    X0,#0,000000FC
    );
    // Failure if wrong copier is used.
    check_copy::<AddrTraitsImmd26>(
        &expect_fail,
        &expect_fail,
        &[0x1F, 0x00, 0xF8, 0xB7],
        &[0xE0, 0xFF, 0x07, 0x36],
    );
}
