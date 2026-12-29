// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/reloc_win32_unittest.cc`.

use super::*;
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{Reference, ReferenceReader, ReferenceWriter};
use components_zucchini_s1::address_translator::{AddressTranslator, Unit};

/// `ParseHexString`: hexadecimal byte pairs separated by spaces.
fn parse_hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).expect("hex byte"))
        .collect()
}

/// `RelocUtilsWin32Test`: the image and the blocks that `find_reloc_blocks`
/// found in it.
struct Fixture {
    image_raw: Vec<u8>,
    reloc_region: BufferRegion,
    reloc_block_offsets: Vec<OffsetT>,
}

impl Fixture {
    fn new() -> Self {
        Fixture {
            image_raw: Vec::new(),
            reloc_region: BufferRegion::default(),
            reloc_block_offsets: Vec::new(),
        }
    }

    /// Resets all tester data, calls `find_reloc_blocks()`, and returns its
    /// result.
    fn initialize(&mut self, image_raw: &[u8], reloc_region: BufferRegion) -> bool {
        self.image_raw = image_raw.to_vec();
        self.reloc_region = reloc_region;
        RelocRvaReaderWin32::find_reloc_blocks(
            ConstBufferView::new(&self.image_raw),
            reloc_region,
            &mut self.reloc_block_offsets,
        )
    }

    /// Uses `RelocRvaReaderWin32` to get all relocs, returned as units.
    fn emit_all(&self, lo: OffsetT, hi: OffsetT) -> Vec<RelocUnitWin32> {
        let mut reader = RelocRvaReaderWin32::new(
            ConstBufferView::new(&self.image_raw),
            self.reloc_region,
            &self.reloc_block_offsets,
            lo,
            hi,
        );
        let mut units = Vec::new();
        while let Some(unit) = reader.get_next() {
            units.push(unit);
        }
        units
    }
}

fn unit(r#type: u8, location: OffsetT, target_rva: RvaT) -> RelocUnitWin32 {
    RelocUnitWin32::new(r#type, location, target_rva)
}

fn region(offset: usize, size: usize) -> BufferRegion {
    BufferRegion { offset, size }
}

#[test]
fn rva_reader_empty() {
    let mut f = Fixture::new();
    {
        let image_raw = parse_hex("");
        assert!(f.initialize(&image_raw, region(0, 0)));
        assert!(f.reloc_block_offsets.is_empty()); // Nothing.
        assert!(f.emit_all(0, 0).is_empty());
    }
    {
        let image_raw = parse_hex("AA BB CC DD EE FF");
        assert!(f.initialize(&image_raw, region(2, 0)));
        assert!(f.reloc_block_offsets.is_empty()); // Nothing.
        assert!(f.emit_all(2, 2).is_empty());
    }
    {
        let image_raw = parse_hex("00 C0 00 00 08 00 00 00");
        let size = image_raw.len();
        assert!(f.initialize(&image_raw, region(0, size)));
        assert_eq!(vec![0u32], f.reloc_block_offsets); // Empty block.
        assert!(f.emit_all(0, 8).is_empty());
    }
}

#[test]
fn rva_reader_bad() {
    let test_cases = [
        "00 C0 00 00 07 00 00",                   // Header too small.
        "00 C0 00 00 08 00 00",                   // Header too small, lies about size.
        "00 C0 00 00 0A 00 00 00 66 31",          // Odd number of units.
        "00 C0 00 00 0C 00 00 00 66 31 88 31 FF", // Trailing data.
    ];
    for test_case in test_cases {
        let mut f = Fixture::new();
        let image_raw = parse_hex(test_case);
        let size = image_raw.len();
        assert!(!f.initialize(&image_raw, region(0, size)));
    }
}

#[test]
fn rva_reader_single() {
    // Block 0: All type 0x3: {0xC166, 0xC288, 0xC342, (padding) 0xCFFF}.
    let image_raw = parse_hex(
        "FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF \
         00 C0 00 00 10 00 00 00 66 31 88 32 42 33 FF 0F \
         FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF",
    );
    let block0: OffsetT = 16;
    let exp0 = vec![
        unit(3, block0 + 8, 0xC166),
        unit(3, block0 + 10, 0xC288),
        unit(3, block0 + 12, 0xC342),
        unit(0, block0 + 14, 0xCFFF),
    ];
    let mut f = Fixture::new();
    assert!(f.initialize(&image_raw, region(16, 16)));
    assert_eq!(exp0, f.emit_all(block0, block0 + 16));
    assert!(f.emit_all(block0, block0).is_empty());
    assert!(f.emit_all(block0, block0 + 8).is_empty());
    assert!(f.emit_all(block0, block0 + 9).is_empty());
    assert_eq!(exp0[0..1], f.emit_all(block0, block0 + 10)[..]);
    assert_eq!(exp0[0..1], f.emit_all(block0 + 8, block0 + 10)[..]);
    assert!(f.emit_all(block0 + 9, block0 + 10).is_empty());
    assert_eq!(exp0[0..3], f.emit_all(block0, block0 + 15)[..]);
    assert_eq!(exp0[2..3], f.emit_all(block0 + 11, block0 + 15)[..]);
}

#[test]
fn rva_reader_multi() {
    // The sample image encodes 3 reloc blocks:
    // Block 0: All type 0x3: {0xC166, 0xC288, 0xC344, (padding) 0xCFFF}.
    // Block 1: All type 0x3: {0x12166, 0x12288}.
    // Block 2: All type 0xA: {0x24000, 0x24010, 0x24020, 0x24028, 0x24A3C,
    //                         0x24170}.
    let image_raw = parse_hex(
        "FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF \
         00 C0 00 00 10 00 00 00 66 31 88 32 42 33 FF 0F \
         00 20 01 00 0C 00 00 00 66 31 88 32 \
         00 40 02 00 14 00 00 00 00 A0 10 A0 20 A0 28 A0 3C A0 70 A1 \
         FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF",
    );
    let image_size = OffsetT::try_from(image_raw.len()).expect("small image");
    let block0: OffsetT = 16;
    let block1: OffsetT = block0 + 16;
    let block2: OffsetT = block1 + 12;
    let block_end: OffsetT = block2 + 20;
    let exp0 = vec![
        unit(3, block0 + 8, 0xC166),
        unit(3, block0 + 10, 0xC288),
        unit(3, block0 + 12, 0xC342),
        unit(0, block0 + 14, 0xCFFF),
    ];
    let exp1 = vec![unit(3, block0 + 24, 0x12166), unit(3, block0 + 26, 0x12288)];
    let exp2 = vec![
        unit(10, block0 + 36, 0x24000),
        unit(10, block0 + 38, 0x24010),
        unit(10, block0 + 40, 0x24020),
        unit(10, block0 + 42, 0x24028),
        unit(10, block0 + 44, 0x2403C),
        unit(10, block0 + 46, 0x24170),
    ];
    let all: Vec<RelocUnitWin32> = exp0.iter().chain(&exp1).chain(&exp2).copied().collect();
    let cat = |a: &[RelocUnitWin32], b: &[RelocUnitWin32]| -> Vec<RelocUnitWin32> {
        a.iter().chain(b).copied().collect()
    };

    let mut f = Fixture::new();
    assert!(f.initialize(
        &image_raw,
        region(block0 as usize, (block_end - block0) as usize)
    ));
    assert_eq!(vec![block0, block1, block2], f.reloc_block_offsets);

    // Everything.
    assert_eq!(all, f.emit_all(block0, block_end));
    assert_eq!(all, f.emit_all(0, image_size));

    // Entire blocks.
    assert_eq!(exp0, f.emit_all(block0, block1));
    assert_eq!(exp1, f.emit_all(block1, block2));
    assert_eq!(exp2, f.emit_all(block2, block_end));
    assert!(f.emit_all(0, block0).is_empty());
    assert!(f.emit_all(block_end, image_size).is_empty());

    // Within blocks, clipped at boundaries.
    assert_eq!(exp0, f.emit_all(block0 + 5, block1));
    assert_eq!(exp0, f.emit_all(block0 + 8, block1));
    assert_eq!(exp0[1..4], f.emit_all(block0 + 9, block1)[..]);
    assert_eq!(exp0[0..3], f.emit_all(block0, block0 + 15)[..]);
    assert_eq!(exp0[0..3], f.emit_all(block0, block0 + 14)[..]);
    assert_eq!(exp0[0..1], f.emit_all(block0 + 8, block0 + 10)[..]);
    assert_eq!(exp1[1..2], f.emit_all(block1 + 10, block1 + 12)[..]);
    assert_eq!(exp2[2..4], f.emit_all(block2 + 12, block2 + 16)[..]);
    assert!(f.emit_all(block0, block0).is_empty());
    assert!(f.emit_all(block0, block0 + 8).is_empty());
    assert!(f.emit_all(block2 + 10, block2 + 11).is_empty());
    assert!(f.emit_all(block2 + 11, block2 + 12).is_empty());

    // Across blocks.
    assert_eq!(all, f.emit_all(block0 - 5, block_end));
    assert_eq!(all, f.emit_all(block0 + 6, block_end));
    assert_eq!(
        cat(&cat(&exp0, &exp1), &exp2[0..5]),
        f.emit_all(block0 + 6, block2 + 18)
    );
    assert_eq!(
        cat(&exp0[2..4], &exp1[0..1]),
        f.emit_all(block0 + 12, block1 + 10)
    );
    assert_eq!(
        cat(&exp0[2..4], &exp1[0..1]),
        f.emit_all(block0 + 11, block1 + 10)
    );
    assert_eq!(
        cat(&exp0[2..4], &exp1[0..1]),
        f.emit_all(block0 + 12, block1 + 11)
    );
    assert_eq!(exp1[1..2], f.emit_all(block1 + 10, block2 + 5)[..]);
    assert_eq!(
        cat(&exp1[1..2], &exp2),
        f.emit_all(block1 + 10, block_end + 5)
    );
    assert!(f.emit_all(block0 + 15, block1 + 9).is_empty());
}

#[test]
fn read_write() {
    // Set up mock image: Size = 0x3000, .reloc at 0x600. RVA is 0x40000 + offset.
    let base_rva: RvaT = 0x40000;
    let mut image_data = vec![0xFFu8; 0x3000];
    // 4 x86 relocs (xx 3x), 3 x64 relocs (xx Ax), 1 padding (xx 0X).
    let reloc_data = parse_hex(
        "00 10 04 00 10 00 00 00 C0 32 18 A3 F8 A7 FF 0F \
         00 20 04 00 10 00 00 00 80 A0 65 31 F8 37 BC 3A",
    );
    let reloc_region = region(0x600, reloc_data.len());
    image_data[reloc_region.lo()..reloc_region.hi()].copy_from_slice(&reloc_data);
    let image_size = OffsetT::try_from(image_data.len()).expect("small image");
    let mut translator = AddressTranslator::new();
    let status = translator.initialize(vec![Unit {
        offset_begin: 0,
        offset_size: image_size,
        rva_begin: base_rva,
        rva_size: image_size,
    }]);
    assert_eq!(
        status,
        components_zucchini_s1::address_translator::Status::Success
    );

    // Precompute `reloc_block_offsets`.
    let mut reloc_block_offsets = Vec::new();
    assert!(RelocRvaReaderWin32::find_reloc_blocks(
        ConstBufferView::new(&image_data),
        reloc_region,
        &mut reloc_block_offsets,
    ));
    assert_eq!(vec![0x600u32, 0x610], reloc_block_offsets);

    // Focus on x86.
    let reloc_type_x86: u16 = 3;
    let va_width_x86: OffsetT = 4;

    // Read all references, from a reader over the whole image.
    let mut refs = Vec::new();
    {
        let reloc_rva_reader = RelocRvaReaderWin32::new(
            ConstBufferView::new(&image_data),
            reloc_region,
            &reloc_block_offsets,
            0,
            image_size,
        );
        let offset_bound = image_size - va_width_x86 + 1;
        let mut reader =
            RelocReaderWin32::new(reloc_rva_reader, reloc_type_x86, offset_bound, &translator);
        while let Some(reference) = reader.get_next() {
            refs.push(reference);
        }
    }
    let exp_refs = vec![
        Reference {
            location: 0x608,
            target: 0x12C0,
        },
        Reference {
            location: 0x61A,
            target: 0x2165,
        },
        Reference {
            location: 0x61C,
            target: 0x27F8,
        },
        Reference {
            location: 0x61E,
            target: 0x2ABC,
        },
    ];
    assert_eq!(exp_refs, refs);

    // Write reference, extract bytes and check.
    {
        let mut writer = RelocWriterWin32::new(
            reloc_type_x86,
            MutableBufferView::new(&mut image_data),
            reloc_region,
            &reloc_block_offsets,
            &translator,
        );
        writer.put_next(Reference {
            location: 0x608,
            target: 0x1F83,
        });
    }
    let exp_reloc_data1 = parse_hex(
        "00 10 04 00 10 00 00 00 83 3F 18 A3 F8 A7 FF 0F \
         00 20 04 00 10 00 00 00 80 A0 65 31 F8 37 BC 3A",
    );
    assert_eq!(
        exp_reloc_data1,
        image_data[reloc_region.lo()..reloc_region.hi()].to_vec()
    );
    {
        let mut writer = RelocWriterWin32::new(
            reloc_type_x86,
            MutableBufferView::new(&mut image_data),
            reloc_region,
            &reloc_block_offsets,
            &translator,
        );
        writer.put_next(Reference {
            location: 0x61C,
            target: 0x2950,
        });
    }
    let exp_reloc_data2 = parse_hex(
        "00 10 04 00 10 00 00 00 83 3F 18 A3 F8 A7 FF 0F \
         00 20 04 00 10 00 00 00 80 A0 65 31 50 39 BC 3A",
    );
    assert_eq!(
        exp_reloc_data2,
        image_data[reloc_region.lo()..reloc_region.hi()].to_vec()
    );
}
