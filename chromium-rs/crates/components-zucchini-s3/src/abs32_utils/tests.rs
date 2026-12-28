// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `abs32_utils`, ported from `abs32_utils_unittest.cc`.
//!
//! The C++ `EXPECT_DEATH` checks are `catch_unwind` checks here: the call must
//! panic.

use super::*;
use components_signin_s1::image_utils::{Bitness, Reference, ReferenceReader, ReferenceWriter};
use components_zucchini_s1::address_translator::{Status, Unit as TranslatorUnit};

/// `ParseHexString()`: the bytes of a list of two-digit hex numbers.
fn parse_hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).expect("two hex digits"))
        .collect()
}

/// `TestAddressTranslator`: a translator with one unit that maps
/// `[0, image_size)` to `[rva_begin, rva_begin + image_size)`.
fn test_address_translator(image_size: usize, rva_begin: RvaT) -> AddressTranslator {
    let mut translator = AddressTranslator::new();
    let size = u32::try_from(image_size).expect("small image");
    assert_eq!(
        Status::Success,
        translator.initialize(vec![TranslatorUnit {
            offset_begin: 0,
            offset_size: size,
            rva_begin,
            rva_size: size,
        }])
    );
    translator
}

/// Translates the address `value` to an RVA. May return `INVALID_RVA`.
fn addr_value_to_rva(value: u64, addr: &mut AbsoluteAddress) -> RvaT {
    *addr.mutable_value() = value;
    addr.to_rva()
}

fn refs(pairs: &[(u32, u32)]) -> Vec<Reference> {
    pairs
        .iter()
        .map(|&(location, target)| Reference { location, target })
        .collect()
}

#[test]
fn absolute_address32() {
    let mut data32 = parse_hex("00 00 32 00  21 43 65 4A  00 00 00 00  FF FF FF FF  FF FF 31 00");
    let mut addr32 = AbsoluteAddress::new(Bitness::Bit32, 0x0032_0000);
    {
        let image32 = ConstBufferView::new(&data32);
        assert!(addr32.read(0x0, &image32));
        assert_eq!(0x0000_0000, addr32.to_rva());
        assert!(addr32.read(0x4, &image32));
        assert_eq!(0x4A33_4321, addr32.to_rva());
        assert!(addr32.read(0x8, &image32));
        assert_eq!(INVALID_RVA, addr32.to_rva()); // Underflow.
        assert!(addr32.read(0xC, &image32));
        assert_eq!(INVALID_RVA, addr32.to_rva()); // Translated RVA would be too large.
        assert!(addr32.read(0x10, &image32));
        assert_eq!(INVALID_RVA, addr32.to_rva()); // Underflow (boundary case).
        assert!(!addr32.read(0x11, &image32));
        assert!(!addr32.read(0x14, &image32));
        assert!(!addr32.read(0x0010_0000, &image32));
        assert!(!addr32.read(0x8000_0000, &image32));
        assert!(!addr32.read(0xFFFF_FFFF, &image32));
    }
    assert!(addr32.from_rva(0x1122_3344));
    {
        let mut mutable_image32 = MutableBufferView::new(&mut data32);
        assert!(addr32.write(0x2, &mut mutable_image32));
        assert!(addr32.write(0x10, &mut mutable_image32));
    }
    let expected_data32 =
        parse_hex("00 00  44 33 54 11  65 4A 00 00 00 00 FF FF FF FF  44 33 54 11");
    assert_eq!(expected_data32, data32);
    {
        let mut mutable_image32 = MutableBufferView::new(&mut data32);
        assert!(!addr32.write(0x11, &mut mutable_image32));
        assert!(!addr32.write(0xFFFF_FFFF, &mut mutable_image32));
    }
    assert_eq!(expected_data32, data32);
}

#[test]
fn absolute_address32_overflow() {
    let mut addr32 = AbsoluteAddress::new(Bitness::Bit32, 0xC000_0000);
    assert!(addr32.from_rva(0x0000_0000));
    assert!(addr32.from_rva(0x1122_3344));
    assert!(addr32.from_rva(0x3FFF_FFFF));
    assert!(!addr32.from_rva(0x4000_0000));
    assert!(!addr32.from_rva(0x4000_0001));
    assert!(!addr32.from_rva(0x8000_0000));
    assert!(!addr32.from_rva(0xFFFF_FFFF));
    assert_eq!(0x0000_0000, addr_value_to_rva(0xC000_0000, &mut addr32));
    assert_eq!(INVALID_RVA, addr_value_to_rva(0xBFFF_FFFF, &mut addr32));
    assert_eq!(INVALID_RVA, addr_value_to_rva(0x0000_0000, &mut addr32));
    assert_eq!(0x3FFF_FFFF, addr_value_to_rva(0xFFFF_FFFF, &mut addr32));
}

#[test]
fn absolute_address64() {
    let mut data64 = parse_hex(
        "00 00 00 00 64 00 00 00  21 43 65 4A 64 00 00 00 \
         00 00 00 00 00 00 00 00  FF FF FF FF FF FF FF FF \
         00 00 00 00 64 00 00 80  FF FF FF FF 63 00 00 00",
    );
    let mut addr64 = AbsoluteAddress::new(Bitness::Bit64, 0x0000_0064_0000_0000);
    {
        let image64 = ConstBufferView::new(&data64);
        assert!(addr64.read(0x0, &image64));
        assert_eq!(0x0000_0000, addr64.to_rva());
        assert!(addr64.read(0x8, &image64));
        assert_eq!(0x4A65_4321, addr64.to_rva());
        assert!(addr64.read(0x10, &image64)); // Succeeds, in spite of value.
        assert_eq!(INVALID_RVA, addr64.to_rva()); // Underflow.
        assert!(addr64.read(0x18, &image64));
        assert_eq!(INVALID_RVA, addr64.to_rva()); // Translated RVA too large.
        assert!(addr64.read(0x20, &image64));
        assert_eq!(INVALID_RVA, addr64.to_rva()); // Translated RVA too large.
        assert!(addr64.read(0x28, &image64));
        assert_eq!(INVALID_RVA, addr64.to_rva()); // Underflow.
        assert!(!addr64.read(0x29, &image64)); // Extends outside.
        assert!(!addr64.read(0x30, &image64)); // Entirely outside (note: hex).
        assert!(!addr64.read(0x0010_0000, &image64));
        assert!(!addr64.read(0x8000_0000, &image64));
        assert!(!addr64.read(0xFFFF_FFFF, &image64));
    }
    assert!(addr64.from_rva(0x1122_3344));
    {
        let mut mutable_image64 = MutableBufferView::new(&mut data64);
        assert!(addr64.write(0x13, &mut mutable_image64));
        assert!(addr64.write(0x20, &mut mutable_image64));
    }
    let expected_data64 = parse_hex(
        "00 00 00 00 64 00 00 00  21 43 65 4A 64 00 00 00 \
         00 00 00 44 33 22 11 64  00 00 00 FF FF FF FF FF \
         44 33 22 11 64 00 00 00  FF FF FF FF 63 00 00 00",
    );
    assert_eq!(expected_data64, data64);
    {
        let mut mutable_image64 = MutableBufferView::new(&mut data64);
        assert!(!addr64.write(0x29, &mut mutable_image64));
        assert!(!addr64.write(0x30, &mut mutable_image64));
        assert!(!addr64.write(0xFFFF_FFFF, &mut mutable_image64));
    }
    assert_eq!(expected_data64, data64);
    assert!(!addr64.from_rva(0xFFFF_FFFF));
}

#[test]
fn absolute_address64_overflow() {
    {
        // Counterpart to AbsoluteAddress32Overflow test.
        let mut addr64 = AbsoluteAddress::new(Bitness::Bit64, 0xFFFF_FFFF_C000_0000);
        assert!(addr64.from_rva(0x0000_0000));
        assert!(addr64.from_rva(0x1122_3344));
        assert!(addr64.from_rva(0x3FFF_FFFF));
        assert!(!addr64.from_rva(0x4000_0000));
        assert!(!addr64.from_rva(0x4000_0001));
        assert!(!addr64.from_rva(0x8000_0000));
        assert!(!addr64.from_rva(0xFFFF_FFFF));
        assert_eq!(
            0x0000_0000,
            addr_value_to_rva(0xFFFF_FFFF_C000_0000, &mut addr64)
        );
        assert_eq!(
            INVALID_RVA,
            addr_value_to_rva(0xFFFF_FFFF_BFFF_FFFF, &mut addr64)
        );
        assert_eq!(
            INVALID_RVA,
            addr_value_to_rva(0x0000_0000_0000_0000, &mut addr64)
        );
        assert_eq!(
            INVALID_RVA,
            addr_value_to_rva(0xFFFF_FFFF_0000_0000, &mut addr64)
        );
        assert_eq!(
            0x3FFF_FFFF,
            addr_value_to_rva(0xFFFF_FFFF_FFFF_FFFF, &mut addr64)
        );
    }
    {
        // Pseudo-counterpart to AbsoluteAddress32Overflow test: Some now pass.
        let mut addr64 = AbsoluteAddress::new(Bitness::Bit64, 0xC000_0000);
        assert!(addr64.from_rva(0x0000_0000));
        assert!(addr64.from_rva(0x1122_3344));
        assert!(addr64.from_rva(0x3FFF_FFFF));
        assert!(addr64.from_rva(0x4000_0000));
        assert!(addr64.from_rva(0x4000_0001));
        assert!(!addr64.from_rva(0x8000_0000));
        assert!(!addr64.from_rva(0xFFFF_FFFF));
        // ToRva() still fail though.
        assert_eq!(0x0000_0000, addr_value_to_rva(0xC000_0000, &mut addr64));
        assert_eq!(INVALID_RVA, addr_value_to_rva(0xBFFF_FFFF, &mut addr64));
        assert_eq!(INVALID_RVA, addr_value_to_rva(0x0000_0000, &mut addr64));
        assert_eq!(0x3FFF_FFFF, addr_value_to_rva(0xFFFF_FFFF, &mut addr64));
    }
    {
        let mut addr64 = AbsoluteAddress::new(Bitness::Bit64, 0xC000_0000_0000_0000);
        assert!(addr64.from_rva(0x0000_0000));
        assert!(addr64.from_rva(0x1122_3344));
        assert!(addr64.from_rva(0x3FFF_FFFF));
        assert!(addr64.from_rva(0x4000_0000));
        assert!(addr64.from_rva(0x4000_0001));
        assert!(!addr64.from_rva(0x8000_0000));
        assert!(!addr64.from_rva(0xFFFF_FFFF));
        assert_eq!(
            0x0000_0000,
            addr_value_to_rva(0xC000_0000_0000_0000, &mut addr64)
        );
        assert_eq!(
            INVALID_RVA,
            addr_value_to_rva(0xBFFF_FFFF_FFFF_FFFF, &mut addr64)
        );
        assert_eq!(
            INVALID_RVA,
            addr_value_to_rva(0x0000_0000_0000_0000, &mut addr64)
        );
        assert_eq!(
            0x3FFF_FFFF,
            addr_value_to_rva(0xC000_0000_3FFF_FFFF, &mut addr64)
        );
        assert_eq!(
            INVALID_RVA,
            addr_value_to_rva(0xFFFF_FFFF_FFFF_FFFF, &mut addr64)
        );
    }
}

#[test]
fn win32_read32() {
    let image_base: u32 = 0xA000_0000;
    let rva_begin: u32 = 0x00C0_0000;
    // (data, locations, lo, hi, expected refs)
    type TestCase = (Vec<u8>, Vec<u32>, u32, u32, Vec<(u32, u32)>);
    let test_cases: Vec<TestCase> = vec![
        // Targets at beginning and end.
        (
            parse_hex("FF FF FF FF 0F 00 C0 A0 00 00 C0 A0 FF FF FF FF"),
            vec![0x4, 0x8],
            0x0,
            0x10,
            vec![(0x4, 0xF), (0x8, 0x0)],
        ),
        // Targets at beginning and end are out of bound: Rejected.
        (
            parse_hex("FF FF FF FF 10 00 C0 A0 FF FF BF A0 FF FF FF FF"),
            vec![0x4, 0x8],
            0x0,
            0x10,
            vec![],
        ),
        // Same with more extreme target values: Rejected.
        (
            parse_hex("FF FF FF FF FF FF FF FF 00 00 00 00 FF FF FF FF"),
            vec![0x4, 0x8],
            0x0,
            0x10,
            vec![],
        ),
        // Locations at beginning and end, plus invalid locations.
        (
            parse_hex("08 00 C0 A0 FF FF FF FF FF FF FF FF 04 00 C0 A0"),
            vec![0x0, 0xC, 0x10, 0x1000, 0x8000_0000, 0xFFFF_FFFF],
            0x0,
            0x10,
            vec![(0x0, 0x8), (0xC, 0x4)],
        ),
        // Odd size, location, target.
        (
            parse_hex(
                "FF FF FF 09 00 C0 A0 FF FF FF FF FF FF FF FF FF \
                 FF FF FF",
            ),
            vec![0x3],
            0x0,
            0x13,
            vec![(0x3, 0x9)],
        ),
        // No location given.
        (
            parse_hex("FF FF FF FF 0C 00 C0 A0 00 00 C0 A0 FF FF FF FF"),
            vec![],
            0x0,
            0x10,
            vec![],
        ),
        // Simple alternation.
        (
            parse_hex(
                "04 00 C0 A0 FF FF FF FF 0C 00 C0 A0 FF FF FF FF \
                 14 00 C0 A0 FF FF FF FF 1C 00 C0 A0 FF FF FF FF",
            ),
            vec![0x0, 0x8, 0x10, 0x18],
            0x0,
            0x20,
            vec![(0x0, 0x4), (0x8, 0xC), (0x10, 0x14), (0x18, 0x1C)],
        ),
        // Same, with locations limited by |lo| and |hi|. By assumption these must
        // not cut accross Reference body.
        (
            parse_hex(
                "04 00 C0 A0 FF FF FF FF 0C 00 C0 A0 FF FF FF FF \
                 14 00 C0 A0 FF FF FF FF 1C 00 C0 A0 FF FF FF FF",
            ),
            vec![0x0, 0x8, 0x10, 0x18],
            0x04,
            0x17,
            vec![(0x8, 0xC), (0x10, 0x14)],
        ),
        // Same, with very limiting |lo| and |hi|.
        (
            parse_hex(
                "04 00 C0 A0 FF FF FF FF 0C 00 C0 A0 FF FF FF FF \
                 14 00 C0 A0 FF FF FF FF 1C 00 C0 A0 FF FF FF FF",
            ),
            vec![0x0, 0x8, 0x10, 0x18],
            0x0C,
            0x10,
            vec![],
        ),
        // Same, |lo| == |hi|.
        (
            parse_hex(
                "04 00 C0 A0 FF FF FF FF 0C 00 C0 A0 FF FF FF FF \
                 14 00 C0 A0 FF FF FF FF 1C 00 C0 A0 FF FF FF FF",
            ),
            vec![0x0, 0x8, 0x10, 0x18],
            0x14,
            0x14,
            vec![],
        ),
        // Same, |lo| and |hi| at end.
        (
            parse_hex(
                "04 00 C0 A0 FF FF FF FF 0C 00 C0 A0 FF FF FF FF \
                 14 00 C0 A0 FF FF FF FF 1C 00 C0 A0 FF FF FF FF",
            ),
            vec![0x0, 0x8, 0x10, 0x18],
            0x20,
            0x20,
            vec![],
        ),
        // Mix. Note that targets can overlap.
        (
            parse_hex(
                "FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF \
                 06 00 C0 A0 2C 00 C0 A0 FF FF C0 A0 2B 00 C0 A0 \
                 FF 06 00 C0 A0 00 00 C0 A0 FF FF FF FF FF FF FF",
            ),
            vec![0x10, 0x14, 0x18, 0x1C, 0x21, 0x25, 0xAAAA],
            0x07,
            0x25,
            vec![(0x10, 0x6), (0x14, 0x2C), (0x1C, 0x2B), (0x21, 0x6)],
        ),
    ];
    for (data32, locations, lo, hi, expected_refs) in test_cases {
        let abs32_locations: VecDeque<OffsetT> = locations.into_iter().collect();
        let image32 = ConstBufferView::new(&data32);
        let extractor = Abs32RvaExtractorWin32::new(
            image32,
            AbsoluteAddress::new(Bitness::Bit32, u64::from(image_base)),
            &abs32_locations,
            lo,
            hi,
        );
        let translator = test_address_translator(data32.len(), rva_begin);
        let mut reader = Abs32ReaderWin32::new(extractor, &translator);
        // Loop over |expected_ref| to check element-by-element.
        for expected_ref in refs(&expected_refs) {
            assert_eq!(Some(expected_ref), reader.get_next());
        }
        // Check that nothing is left.
        assert_eq!(None, reader.get_next());
    }
}

#[test]
fn win32_read64() {
    let image_base: u64 = 0x3141_5926_A000_0000;
    let rva_begin: u32 = 0x00C0_0000;
    // For simplicity, just test mixed case.
    let data64 = parse_hex(
        "FF FF FF FF FF FF FF FF 00 00 C0 A0 26 59 41 31 \
         06 00 C0 A0 26 59 41 31 02 00 C0 A0 26 59 41 31 \
         FF FF FF BF 26 59 41 31 FF FF FF FF FF FF FF FF \
         02 00 C0 A0 26 59 41 31 07 00 C0 A0 26 59 41 31",
    );
    let abs32_locations: VecDeque<OffsetT> = [0x8, 0x10, 0x18, 0x20, 0x28, 0x30, 0x38, 0x40]
        .into_iter()
        .collect();
    let lo: OffsetT = 0x10;
    let hi: OffsetT = 0x38;
    let expected_refs = refs(&[(0x10, 0x06), (0x18, 0x02), (0x30, 0x02)]);
    let image64 = ConstBufferView::new(&data64);
    let extractor = Abs32RvaExtractorWin32::new(
        image64,
        AbsoluteAddress::new(Bitness::Bit64, image_base),
        &abs32_locations,
        lo,
        hi,
    );
    let translator = test_address_translator(data64.len(), rva_begin);
    let mut reader = Abs32ReaderWin32::new(extractor, &translator);
    let mut found = Vec::new();
    while let Some(reference) = reader.get_next() {
        found.push(reference);
    }
    assert_eq!(expected_refs, found);
}

#[test]
fn win32_read_fail() {
    let image_base: u64 = 0xA000_0000; // Shared for 32-bit and 64-bit.
    let data = vec![0xFFu8; 32];
    let try_make = |bitness: Bitness, locations: &[OffsetT], lo: OffsetT, hi: OffsetT| {
        let abs32_locations: VecDeque<OffsetT> = locations.iter().copied().collect();
        let image = ConstBufferView::new(&data);
        let mut extractor = Abs32RvaExtractorWin32::new(
            image,
            AbsoluteAddress::new(bitness, image_base),
            &abs32_locations,
            lo,
            hi,
        );
        extractor.get_next(); // Dummy call so |extractor| gets used.
    };
    let panics = |bitness: Bitness, locations: &[OffsetT], lo: OffsetT, hi: OffsetT| {
        std::panic::catch_unwind(|| try_make(bitness, locations, lo, hi)).is_err()
    };

    // 32-bit tests.
    try_make(Bitness::Bit32, &[8, 24], 0, 32);
    assert!(panics(Bitness::Bit32, &[4, 24], 32, 0)); // |lo| > |hi|.
    try_make(Bitness::Bit32, &[8, 24], 0, 12);
    try_make(Bitness::Bit32, &[8, 24], 0, 28);
    try_make(Bitness::Bit32, &[8, 24], 8, 32);
    try_make(Bitness::Bit32, &[8, 24], 24, 32);
    assert!(panics(Bitness::Bit32, &[8, 24], 0, 11)); // |hi| straddles.
    assert!(panics(Bitness::Bit32, &[8, 24], 26, 32)); // |lo| straddles.
    try_make(Bitness::Bit32, &[8, 24], 12, 24);

    // 64-bit tests.
    try_make(Bitness::Bit64, &[6, 22], 0, 32);
    assert!(panics(Bitness::Bit64, &[], 32, 31)); // |lo| > |hi|.
    try_make(Bitness::Bit64, &[6, 22], 0, 14);
    try_make(Bitness::Bit64, &[6, 22], 0, 30);
    try_make(Bitness::Bit64, &[6, 22], 6, 32);
    try_make(Bitness::Bit64, &[6, 22], 22, 32);
    assert!(panics(Bitness::Bit64, &[6, 22], 0, 29)); // |hi| straddles.
    assert!(panics(Bitness::Bit64, &[6, 22], 7, 32)); // |lo| straddles.
    try_make(Bitness::Bit64, &[6, 22], 14, 20);
    try_make(Bitness::Bit64, &[16], 16, 24);
    assert!(panics(Bitness::Bit64, &[16], 18, 18)); // |lo|, |hi| straddle.
}

#[test]
fn win32_write32() {
    let image_base: u32 = 0xA000_0000;
    let rva_begin: u32 = 0x00C0_0000;
    let mut data32 = vec![0xFFu8; 0x30];
    let translator = test_address_translator(data32.len(), rva_begin);
    {
        let image32 = MutableBufferView::new(&mut data32);
        let mut writer = Abs32WriterWin32::new(
            image32,
            AbsoluteAddress::new(Bitness::Bit32, u64::from(image_base)),
            &translator,
        );
        // Successful writes.
        writer.put_next(Reference {
            location: 0x02,
            target: 0x10,
        });
        writer.put_next(Reference {
            location: 0x0B,
            target: 0x21,
        });
        writer.put_next(Reference {
            location: 0x16,
            target: 0x10,
        });
        writer.put_next(Reference {
            location: 0x2C,
            target: 0x00,
        });
        // Invalid data: For simplicity, Abs32WriterWin32 simply ignores bad
        // writes. Invalid location.
        writer.put_next(Reference {
            location: 0x2D,
            target: 0x20,
        });
        writer.put_next(Reference {
            location: 0x8000_0000,
            target: 0x20,
        });
        writer.put_next(Reference {
            location: 0xFFFF_FFFF,
            target: 0x20,
        });
        // Invalid target.
        writer.put_next(Reference {
            location: 0x1C,
            target: 0x0000_1111,
        });
        writer.put_next(Reference {
            location: 0x10,
            target: 0xFFFF_FF00,
        });
    }
    let expected_data32 = parse_hex(
        "FF FF 10 00 C0 A0 FF FF FF FF FF 21 00 C0 A0 FF \
         FF FF FF FF FF FF 10 00 C0 A0 FF FF FF FF FF FF \
         FF FF FF FF FF FF FF FF FF FF FF FF 00 00 C0 A0",
    );
    assert_eq!(expected_data32, data32);
}

#[test]
fn win32_write64() {
    let image_base: u64 = 0x3141_5926_A000_0000;
    let rva_begin: u32 = 0x00C0_0000;
    let mut data64 = vec![0xFFu8; 0x30];
    let translator = test_address_translator(data64.len(), rva_begin);
    {
        let image64 = MutableBufferView::new(&mut data64);
        let mut writer = Abs32WriterWin32::new(
            image64,
            AbsoluteAddress::new(Bitness::Bit64, image_base),
            &translator,
        );
        // Successful writes.
        writer.put_next(Reference {
            location: 0x02,
            target: 0x10,
        });
        writer.put_next(Reference {
            location: 0x0B,
            target: 0x21,
        });
        writer.put_next(Reference {
            location: 0x16,
            target: 0x10,
        });
        writer.put_next(Reference {
            location: 0x28,
            target: 0x00,
        });
        // Invalid data: For simplicity, Abs32WriterWin32 simply ignores bad
        // writes. Invalid location.
        writer.put_next(Reference {
            location: 0x29,
            target: 0x20,
        });
        writer.put_next(Reference {
            location: 0x8000_0000,
            target: 0x20,
        });
        writer.put_next(Reference {
            location: 0xFFFF_FFFF,
            target: 0x20,
        });
        // Invalid target.
        writer.put_next(Reference {
            location: 0x1C,
            target: 0x0000_1111,
        });
        writer.put_next(Reference {
            location: 0x10,
            target: 0xFFFF_FF00,
        });
    }
    let expected_data64 = parse_hex(
        "FF FF 10 00 C0 A0 26 59 41 31 FF 21 00 C0 A0 26 \
         59 41 31 FF FF FF 10 00 C0 A0 26 59 41 31 FF FF \
         FF FF FF FF FF FF FF FF 00 00 C0 A0 26 59 41 31",
    );
    assert_eq!(expected_data64, data64);
}

#[test]
fn remove_untranslatable_abs32_test() {
    let bitness = Bitness::Bit32;
    let image_base: u64 = 0x2BCD_0000;
    // Valid RVAs: [0x00001A00, 0x00001A28) and [0x00003A00, 0x00004000).
    // Valid AVAs: [0x2BCD1A00, 0x2BCD1A28) and [0x2BCD3A00, 0x2BCD4000).
    // Notice that the second section has has dangling RVA.
    let mut translator = AddressTranslator::new();
    assert_eq!(
        Status::Success,
        translator.initialize(vec![
            TranslatorUnit {
                offset_begin: 0x04,
                offset_size: 0x28,
                rva_begin: 0x1A00,
                rva_size: 0x28,
            },
            TranslatorUnit {
                offset_begin: 0x30,
                offset_size: 0x30,
                rva_begin: 0x3A00,
                rva_size: 0x600,
            },
        ])
    );
    let data = parse_hex(
        "FF FF FF FF  0B 3A CD 2B  00 00 00  04 3A CD 2B  00 \
         FC 3F CD 2B  14 1A CD 2B  44 00 00 00  CC 00 00 00 \
         00 00 55 00  00 00  1E 1A CD 2B  00 99  FF FF FF FF \
         10 3A CD 2B  22 00 00 00  00 00 00 11  00 00 00 00 \
         66 00 00 00  28 1A CD 2B  00 00 CD 2B  27 1A CD 2B \
         FF 39 CD 2B  00 00 00 00  18 1A CD 2B  00 00 00 00 \
         FF FF FF FF  FF FF FF FF",
    );
    let abs1: OffsetT = 0x04; // a:2BCD3A0B = r:3A0B = o:3B
    let abs2: OffsetT = 0x0B; // a:2BCD3A04 = r:3A04 = o:34
    let abs3: OffsetT = 0x10; // a:2BCD3FFF = r:3FFF (dangling)
    let abs4: OffsetT = 0x14; // a:2BCD1A14 = r:1A14 = o:18
    let abs5: OffsetT = 0x26; // a:2BCD1A1E = r:1A1E = o:22
    let abs6: OffsetT = 0x30; // a:2BCD3A10 = r:3A10 = 0x40
    let abs7: OffsetT = 0x44; // a:2BCD1A28 = r:1A28 (bad: sentinel)
    let abs8: OffsetT = 0x48; // a:2BCD0000 = r:0000 (bad: not covered)
    let abs9: OffsetT = 0x4C; // a:2BCD1A27 = r:1A27 = 0x2B
    let abs_a: OffsetT = 0x50; // a:2BCD39FF (bad: not covered)
    let abs_b: OffsetT = 0x54; // a:00000000 (bad: underflow)
    let abs_c: OffsetT = 0x58; // a:2BCD1A18 = r:1A18 = 0x1C
    let mut locations: VecDeque<OffsetT> = [
        abs1, abs2, abs3, abs4, abs5, abs6, abs7, abs8, abs9, abs_a, abs_b, abs_c,
    ]
    .into_iter()
    .collect();
    let exp_locations: VecDeque<OffsetT> = [abs1, abs2, abs3, abs4, abs5, abs6, abs9, abs_c]
        .into_iter()
        .collect();
    let exp_num_removed = locations.len() - exp_locations.len();
    let num_removed = {
        let image = ConstBufferView::new(&data);
        remove_untranslatable_abs32(
            image,
            AbsoluteAddress::new(bitness, image_base),
            &translator,
            &mut locations,
        )
    };
    assert_eq!(exp_num_removed, num_removed);
    assert_eq!(exp_locations, locations);
}

#[test]
fn remove_overlapping_abs32_locations_test() {
    // Checks the removal for a sorted list, with the expected result.
    fn run_test(width: u32, expected_locations: &[OffsetT], locations: &[OffsetT]) {
        assert!(locations.windows(2).all(|w| w[0] <= w[1]));
        let mut locations: VecDeque<OffsetT> = locations.iter().copied().collect();
        let expected: VecDeque<OffsetT> = expected_locations.iter().copied().collect();
        let expected_removals = locations.len() - expected.len();
        let removals = remove_overlapping_abs32_locations(width, &mut locations);
        assert_eq!(expected_removals, removals);
        assert_eq!(expected, locations);
    }

    // 32-bit tests.
    let width = width_of(Bitness::Bit32);
    run_test(width, &[], &[]);
    run_test(width, &[4], &[4]);
    run_test(width, &[4, 10], &[4, 10]);
    run_test(width, &[4, 8], &[4, 8]);
    run_test(width, &[4], &[4, 7]);
    run_test(width, &[4], &[4, 4]);
    run_test(width, &[4, 8], &[4, 7, 8]);
    run_test(width, &[4, 10], &[4, 7, 10]);
    run_test(width, &[4, 9], &[4, 9, 10]);
    run_test(width, &[3], &[3, 5, 6]);
    run_test(width, &[3, 7], &[3, 4, 5, 6, 7, 8, 9, 10]);
    run_test(width, &[3, 7, 11], &[3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    run_test(width, &[4, 8, 12], &[4, 6, 8, 10, 12]);
    run_test(width, &[4, 8, 12, 16], &[4, 8, 12, 16]);
    run_test(width, &[4, 8, 12], &[4, 8, 9, 12]);
    run_test(width, &[4], &[4, 4, 4, 4, 4, 4]);
    run_test(width, &[3], &[3, 4, 4, 4, 5, 5]);
    run_test(width, &[3, 7], &[3, 4, 4, 4, 7, 7, 8]);
    run_test(width, &[10, 20, 30, 40], &[10, 20, 22, 22, 30, 40]);
    run_test(width, &[1_000_000, 1_000_004], &[1_000_000, 1_000_004]);
    run_test(width, &[1_000_000], &[1_000_000, 1_000_002]);

    // 64-bit tests.
    let width = width_of(Bitness::Bit64);
    run_test(width, &[], &[]);
    run_test(width, &[4], &[4]);
    run_test(width, &[4, 20], &[4, 20]);
    run_test(width, &[4, 12], &[4, 12]);
    run_test(width, &[4], &[4, 11]);
    run_test(width, &[4], &[4, 5]);
    run_test(width, &[4], &[4, 4]);
    run_test(width, &[4, 12, 20], &[4, 12, 20]);
    run_test(width, &[1, 9, 17], &[1, 9, 17]);
    run_test(width, &[1, 17], &[1, 8, 17]);
    run_test(width, &[1, 10], &[1, 10, 17]);
    run_test(width, &[3, 11], &[3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    run_test(width, &[4, 12], &[4, 6, 8, 10, 12]);
    run_test(width, &[4, 12], &[4, 12, 16]);
    run_test(width, &[4, 12, 20, 28], &[4, 12, 20, 28]);
    run_test(width, &[4], &[4, 4, 4, 4, 5, 5]);
    run_test(width, &[3, 11], &[3, 4, 4, 4, 11, 11, 12]);
    run_test(width, &[10, 20, 30, 40], &[10, 20, 22, 22, 30, 40]);
    run_test(width, &[1_000_000, 1_000_008], &[1_000_000, 1_000_008]);
    run_test(width, &[1_000_000], &[1_000_000, 1_000_004]);
}
