// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/reloc_elf_unittest.cc`.

use super::*;
use components_optimization_guide_s11::type_elf::{R_386_RELATIVE, R_X86_64_RELATIVE};
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{Bitness, Reference};
use components_zucchini_s1::address_translator::{AddressTranslator, Status, Unit};

/// `ParseHexString`: hexadecimal byte pairs separated by spaces.
fn parse_hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).expect("hex byte"))
        .collect()
}

/// One reloc section of a fake image: its start, its bytes and its entry size.
struct RelocSpec {
    start: OffsetT,
    data: Vec<u8>,
    entry_size: OffsetT,
}

/// `FakeImageWithReloc`: an image with reloc sections, an address translator
/// and the reader and writer of the reloc sections.
struct FakeImageWithReloc {
    image_data: Vec<u8>,
    reloc_regions: Vec<BufferRegion>,
    section_dimensions: Vec<SectionDimensionsElf>,
    translator: AddressTranslator,
    bitness: Bitness,
    rel_type: u32,
}

impl FakeImageWithReloc {
    fn new(
        image_size: usize,
        base_rva: RvaT,
        reloc_specs: &[RelocSpec],
        bitness: Bitness,
        rel_type: u32,
    ) -> Self {
        let mut translator = AddressTranslator::new();
        let status = translator.initialize(vec![Unit {
            offset_begin: 0,
            offset_size: image_size as OffsetT,
            rva_begin: base_rva,
            rva_size: image_size as RvaT,
        }]);
        assert_eq!(status, Status::Success);
        let mut image_data = vec![0xFF; image_size];
        let mut reloc_regions = Vec::new();
        let mut section_dimensions = Vec::new();
        for spec in reloc_specs {
            let region = BufferRegion {
                offset: spec.start as usize,
                size: spec.data.len(),
            };
            image_data[region.lo()..region.hi()].copy_from_slice(&spec.data);
            section_dimensions.push(SectionDimensionsElf::new(
                region.offset,
                region.size,
                spec.entry_size,
            ));
            reloc_regions.push(region);
        }
        FakeImageWithReloc {
            image_data,
            reloc_regions,
            section_dimensions,
            translator,
            bitness,
            rel_type,
        }
    }

    fn extract_reloc_references(&self) -> Vec<Reference> {
        self.extract_reloc_references_in_range(0, self.image_data.len() as OffsetT)
    }

    fn extract_reloc_references_in_range(&self, lo: OffsetT, hi: OffsetT) -> Vec<Reference> {
        let image = ConstBufferView::new(&self.image_data);
        let mut reader = RelocReaderElf::new(
            image,
            self.bitness,
            &self.section_dimensions,
            self.rel_type,
            lo,
            hi,
            &self.translator,
        );
        let mut refs = Vec::new();
        while let Some(reference) = reader.get_next() {
            refs.push(reference);
        }
        refs
    }

    fn write_reference(&mut self, reference: Reference) {
        let view = MutableBufferView::new(&mut self.image_data);
        let mut writer = RelocWriterElf::new(view, self.bitness, &self.translator);
        writer.put_next(reference);
    }

    fn raw_reloc_data(&self, reloc_index: usize) -> Vec<u8> {
        let region = self.reloc_regions[reloc_index];
        self.image_data[region.lo()..region.hi()].to_vec()
    }
}

#[test]
fn sorts_before() {
    let entry_size = 4;
    let small_at_10 = SectionDimensionsElf::new(10, 4, entry_size);
    let small_at_10_other_entsize = SectionDimensionsElf::new(10, 4, 8);
    let large_at_10 = SectionDimensionsElf::new(10, 8, entry_size);
    let small_at_20 = SectionDimensionsElf::new(20, 4, entry_size);
    let large_at_20 = SectionDimensionsElf::new(20, 8, entry_size);

    assert!(SectionDimensionsElf::sorts_before(
        &small_at_10,
        &small_at_20
    ));
    assert!(!SectionDimensionsElf::sorts_before(
        &small_at_20,
        &small_at_10
    ));
    // Increasing offset takes precedence over decreasing size.
    assert!(SectionDimensionsElf::sorts_before(
        &small_at_10,
        &large_at_20
    ));
    assert!(!SectionDimensionsElf::sorts_before(
        &large_at_20,
        &small_at_10
    ));
    // On equal offsets, the larger section comes first.
    assert!(SectionDimensionsElf::sorts_before(
        &large_at_10,
        &small_at_10
    ));
    assert!(!SectionDimensionsElf::sorts_before(
        &small_at_10,
        &large_at_10
    ));
    assert!(!SectionDimensionsElf::sorts_before(
        &small_at_10,
        &small_at_10
    ));
    // `entry_size` does not affect ordering.
    assert_ne!(small_at_10, small_at_10_other_entsize);
    assert!(!SectionDimensionsElf::sorts_before(
        &small_at_10,
        &small_at_10_other_entsize
    ));
    assert!(!SectionDimensionsElf::sorts_before(
        &small_at_10_other_entsize,
        &small_at_10
    ));
}

#[test]
fn section_dimensions_from_shdr() {
    let shdr32 = Elf32Shdr {
        sh_name: 0,
        sh_type: 0,
        sh_flags: 0,
        sh_addr: 0,
        sh_offset: 0x600,
        sh_size: 0x40,
        sh_link: 0,
        sh_info: 0,
        sh_addralign: 0,
        sh_entsize: 8,
    };
    assert_eq!(
        SectionDimensionsElf::from_elf32_shdr(&shdr32),
        Some(SectionDimensionsElf::new(0x600, 0x40, 8))
    );
    let shdr64 = Elf64Shdr {
        sh_name: 0,
        sh_type: 0,
        sh_flags: 0,
        sh_addr: 0,
        sh_offset: 0x600,
        sh_size: 0x40,
        sh_link: 0,
        sh_info: 0,
        sh_addralign: 0,
        sh_entsize: 0x1_0000_0000,
    };
    // An entry size that does not fit in an offset is rejected.
    assert_eq!(SectionDimensionsElf::from_elf64_shdr(&shdr64), None);
}

#[test]
fn resolve_overlaps() {
    // `expected_mask` has one character per region, "1" if it stays.
    let run_test = |expected_mask: &str, sorted_regions: Vec<BufferRegion>| {
        let ent_size = 4;
        let n = sorted_regions.len();
        assert_eq!(n, expected_mask.len());
        let mut sorted_dims = Vec::new();
        let mut expected_dims = Vec::new();
        for (i, region) in sorted_regions.iter().enumerate() {
            sorted_dims.push(SectionDimensionsElf::new(
                region.offset,
                region.size,
                ent_size,
            ));
            if expected_mask.as_bytes()[i] == b'1' {
                expected_dims.push(*sorted_dims.last().expect("pushed"));
            }
        }
        assert!(sorted_dims.is_sorted_by(|a, b| !SectionDimensionsElf::sorts_before(b, a)));
        assert!(expected_dims.is_sorted_by(|a, b| !SectionDimensionsElf::sorts_before(b, a)));
        SectionDimensionsElf::resolve_overlaps(&mut sorted_dims);
        assert_eq!(expected_dims, sorted_dims);
    };
    let r = |offset: usize, size: usize| BufferRegion { offset, size };

    // Trivial cases.
    run_test("", vec![]);
    run_test("1", vec![r(0, 100)]);
    // Zero-sized regions are pathological and should be removed.
    run_test("0", vec![r(100, 0)]);
    run_test("00", vec![r(100, 0), r(100, 0)]);
    run_test("110", vec![r(100, 10), r(110, 10), r(110, 0)]);
    // Two disjoint regions: All kept.
    run_test("11", vec![r(0, 100), r(200, 100)]);
    // Adjacent regions: All kept.
    run_test("111", vec![r(100, 100), r(200, 300), r(500, 20)]);
    // Slight overlap: Second region is removed.
    run_test("101", vec![r(101, 100), r(200, 300), r(500, 20)]);
    // Exact overlaps: Duplicated regions are removed.
    run_test(
        "1101",
        vec![r(50, 20), r(100, 100), r(100, 100), r(300, 40)],
    );
    run_test("10100", vec![r(1, 4), r(1, 4), r(7, 4), r(7, 4), r(7, 4)]);
    // Overlap with prefix: Covered region is removed.
    run_test("1101", vec![r(50, 20), r(100, 100), r(100, 40), r(300, 40)]);
    // Overlap with suffix: Covered region is removed.
    run_test("1101", vec![r(50, 20), r(100, 100), r(170, 53), r(300, 40)]);
    // Complete coverage: Covered region is removed.
    run_test("1101", vec![r(50, 20), r(100, 100), r(101, 98), r(300, 40)]);
    // Second straddle between first and third: Second region is removed.
    run_test("101", vec![r(100, 50), r(120, 70), r(150, 100)]);
    // All three overlap: The first one wins.
    run_test("100", vec![r(100, 100), r(120, 100), r(150, 100)]);
    // Small regions shadowed by large one.
    run_test(
        "1000011",
        vec![
            r(100, 100),
            r(110, 20),
            r(130, 20),
            r(160, 20),
            r(190, 20), // Still overlaps, so removed.
            r(205, 5),  // Overlaps with a removed one, so kept.
            r(210, 20),
        ],
    );
    // Linear overlap chain: The first (and alternating ones) survive, even though
    // they have smaller total coverage. This is owing to greedy algorithm.
    run_test(
        "101010",
        vec![
            r(100, 10),
            r(105, 95),
            r(200, 10),
            r(205, 95),
            r(300, 10),
            r(305, 95),
        ],
    );
    // Intersperse zero-sized regions with one non-zero-sized region.
    run_test(
        "010000",
        vec![
            r(90, 0),
            r(100, 10),
            r(100, 0),
            r(104, 0),
            r(110, 0),
            r(120, 0),
        ],
    );
}

#[test]
fn read_write_32() {
    // Set up mock image: Size = 0x3000, .reloc at 0x600. RVA is 0x40000 + offset.
    let image_size = 0x3000;
    let base_rva = 0x40000;
    let reloc_data0 = parse_hex(
        "C0 10 04 00 08 00 00 00 F8 10 04 00 08 AB CD EF \
         00 10 04 00 00 AB CD EF 00 10 04 00 07 AB CD EF",
    );
    let reloc_data1 = parse_hex("BC 20 04 00 08 00 00 00 A0 20 04 00 08 AB CD EF");
    let mut fake = FakeImageWithReloc::new(
        image_size,
        base_rva,
        &[
            RelocSpec {
                start: 0x600,
                data: reloc_data0,
                entry_size: 8,
            },
            RelocSpec {
                start: 0x620,
                data: reloc_data1,
                entry_size: 8,
            },
        ],
        Bitness::Bit32,
        R_386_RELATIVE,
    );

    // Only R_386_RELATIVE references are extracted. Targets are translated from
    // address (e.g., 0x000420BC) to offset (e.g., 0x20BC).
    let exp_refs = vec![
        Reference {
            location: 0x600,
            target: 0x10C0,
        },
        Reference {
            location: 0x608,
            target: 0x10F8,
        },
        Reference {
            location: 0x620,
            target: 0x20BC,
        },
        Reference {
            location: 0x628,
            target: 0x20A0,
        },
    ];
    assert_eq!(exp_refs, fake.extract_reloc_references());

    // Write reference, extract bytes and check.
    fake.write_reference(Reference {
        location: 0x608,
        target: 0x1F83,
    });
    let exp_reloc_data0 = parse_hex(
        "C0 10 04 00 08 00 00 00 83 1F 04 00 08 AB CD EF \
         00 10 04 00 00 AB CD EF 00 10 04 00 07 AB CD EF",
    );
    assert_eq!(exp_reloc_data0, fake.raw_reloc_data(0));
    fake.write_reference(Reference {
        location: 0x628,
        target: 0x2950,
    });
    let exp_reloc_data1 = parse_hex("BC 20 04 00 08 00 00 00 50 29 04 00 08 AB CD EF");
    assert_eq!(exp_reloc_data1, fake.raw_reloc_data(1));
}

#[test]
fn read_sub_range_32() {
    let image_size = 0x3000;
    let base_rva = 0x40000;
    // Bytes in [0x604, 0x60C) form a valid `R_386_RELATIVE` entry to catch
    // 4-byte misaligned entry stepping.
    let reloc_data0 = parse_hex(
        "C0 10 04 00 08 00 04 00 08 10 04 00 08 AB CD EF \
         00 10 04 00 00 AB CD EF 00 10 04 00 07 AB CD EF",
    );
    // Leave a gap [0x620, 0x640) between the two relocation sections.
    let reloc_data1 = parse_hex("BC 20 04 00 08 00 00 00 A0 20 04 00 08 AB CD EF");
    let fake = FakeImageWithReloc::new(
        image_size,
        base_rva,
        &[
            RelocSpec {
                start: 0x600,
                data: reloc_data0,
                entry_size: 8,
            },
            RelocSpec {
                start: 0x640,
                data: reloc_data1,
                entry_size: 8,
            },
        ],
        Bitness::Bit32,
        R_386_RELATIVE,
    );
    let r = |location: OffsetT, target: OffsetT| Reference { location, target };

    // Strictly before the first section.
    assert!(fake
        .extract_reloc_references_in_range(0x000, 0x600)
        .is_empty());
    // Exact first entry.
    assert_eq!(
        vec![r(0x600, 0x10C0)],
        fake.extract_reloc_references_in_range(0x600, 0x608)
    );
    // `lo` truncates 0x600 (excluded); `hi` ends before 0x608.
    assert!(fake
        .extract_reloc_references_in_range(0x601, 0x608)
        .is_empty());
    // `lo` truncates 0x600 (excluded); `hi` truncates 0x608 (included).
    assert_eq!(
        vec![r(0x608, 0x1008)],
        fake.extract_reloc_references_in_range(0x601, 0x609)
    );
    // Gap between the two sections.
    assert!(fake
        .extract_reloc_references_in_range(0x620, 0x640)
        .is_empty());
    // Spans across the gap into the middle of the second section's first entry.
    assert_eq!(
        vec![r(0x608, 0x1008), r(0x640, 0x20BC)],
        fake.extract_reloc_references_in_range(0x608, 0x641)
    );
    // Last entry of the second section.
    assert_eq!(
        vec![r(0x648, 0x20A0)],
        fake.extract_reloc_references_in_range(0x648, 0x650)
    );
    // Strictly past the last section.
    assert!(fake
        .extract_reloc_references_in_range(0x650, 0x700)
        .is_empty());
}

#[test]
fn read_sub_range_64() {
    let image_size = 0x3000;
    let base_rva = 0;
    // Bytes in [0x608, 0x618) form a valid `R_X86_64_RELATIVE` entry to catch
    // 8-byte misaligned entry stepping.
    let reloc_data0 = parse_hex(
        "C0 10 00 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         08 00 00 00 00 00 00 00 08 00 00 00 AB CD EF 01 \
         00 10 00 00 00 00 00 00 00 00 00 00 AB CD EF 01",
    );
    // Leave a gap [0x630, 0x650) between the two relocation sections.
    let reloc_data1 = parse_hex(
        "BC 20 00 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         A0 20 00 00 00 00 00 00 08 00 00 00 AB CD EF 01",
    );
    let fake = FakeImageWithReloc::new(
        image_size,
        base_rva,
        &[
            RelocSpec {
                start: 0x600,
                data: reloc_data0,
                entry_size: 16,
            },
            RelocSpec {
                start: 0x650,
                data: reloc_data1,
                entry_size: 16,
            },
        ],
        Bitness::Bit64,
        R_X86_64_RELATIVE,
    );
    let r = |location: OffsetT, target: OffsetT| Reference { location, target };

    // Exact first entry.
    assert_eq!(
        vec![r(0x600, 0x10C0)],
        fake.extract_reloc_references_in_range(0x600, 0x610)
    );
    // `lo` truncates 0x600 (excluded); `hi` ends before 0x610.
    assert!(fake
        .extract_reloc_references_in_range(0x601, 0x610)
        .is_empty());
    // `lo` truncates 0x600 (excluded); `hi` truncates 0x610 (included).
    assert_eq!(
        vec![r(0x610, 0x0008)],
        fake.extract_reloc_references_in_range(0x601, 0x611)
    );
    // Spans across the gap into the middle of the second section's first entry.
    assert_eq!(
        vec![r(0x610, 0x0008), r(0x650, 0x20BC)],
        fake.extract_reloc_references_in_range(0x610, 0x651)
    );
    // Last entry of the second section.
    assert_eq!(
        vec![r(0x660, 0x20A0)],
        fake.extract_reloc_references_in_range(0x660, 0x670)
    );
}

#[test]
fn read_rela_64() {
    let image_size = 0x3000;
    let base_rva = 0;
    let reloc_start = 0x600;
    // Each `Elf64_Rela` entry is 24 bytes (`r_offset`, `r_info`, `r_addend`).
    // Bytes in [0x610, 0x620) form a valid `R_X86_64_RELATIVE` entry to catch
    // 16-byte (`Elf64_Rel`) stepping.
    let rela_data = parse_hex(
        "C0 10 00 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         08 20 00 00 00 00 00 00 \
         08 00 00 00 00 00 00 00 08 00 00 00 AB CD EF 01 \
         11 22 33 44 55 66 77 88 \
         40 12 00 00 00 00 00 00 00 00 00 00 AB CD EF 01 \
         00 00 00 00 00 00 00 00 \
         80 20 00 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         00 00 00 00 00 00 00 00",
    );
    let fake = FakeImageWithReloc::new(
        image_size,
        base_rva,
        &[RelocSpec {
            start: reloc_start,
            data: rela_data,
            entry_size: 24,
        }],
        Bitness::Bit64,
        R_X86_64_RELATIVE,
    );
    let r = |location: OffsetT, target: OffsetT| Reference { location, target };

    assert_eq!(
        vec![r(0x600, 0x10C0), r(0x618, 0x0008), r(0x648, 0x2080)],
        fake.extract_reloc_references()
    );
    // `lo` truncates 0x600 (excluded); `hi` ends before 0x618.
    assert!(fake
        .extract_reloc_references_in_range(0x601, 0x618)
        .is_empty());
    // `lo` truncates 0x600 (excluded); `hi` truncates 0x618 (included).
    assert_eq!(
        vec![r(0x618, 0x0008)],
        fake.extract_reloc_references_in_range(0x601, 0x619)
    );
}

#[test]
fn limit_32() {
    let image_size = 0x3000;
    let base_rva = 0x40000;
    let reloc_data = parse_hex(
        "00 00 04 00 08 00 00 00 00 10 04 00 08 00 00 00 \
         F0 2F 04 00 08 00 00 00 F8 2F 04 00 08 00 00 00 \
         FC 2F 04 00 08 00 00 00 \
         FD 2F 04 00 08 00 00 00 FE 2F 04 00 08 00 00 00 \
         FF 2F 04 00 08 00 00 00 \
         00 30 04 00 08 00 00 00 01 30 04 00 08 00 00 00 \
         FC FF FF 7F 08 00 00 00 FE FF FF 7F 08 00 00 00 \
         00 00 00 80 08 00 00 00 FC FF FF FF 08 00 00 00 \
         FF FF FF FF 08 00 00 00 \
         34 12 04 00 08 00 00 00",
    );
    let fake = FakeImageWithReloc::new(
        image_size,
        base_rva,
        &[RelocSpec {
            start: 0x600,
            data: reloc_data,
            entry_size: 8,
        }],
        Bitness::Bit32,
        R_386_RELATIVE,
    );
    let exp_refs = vec![
        Reference {
            location: 0x600,
            target: 0x0000,
        },
        Reference {
            location: 0x608,
            target: 0x1000,
        },
        Reference {
            location: 0x610,
            target: 0x2FF0,
        },
        Reference {
            location: 0x618,
            target: 0x2FF8,
        },
        Reference {
            location: 0x620,
            target: 0x2FFC,
        },
        Reference {
            location: 0x678,
            target: 0x1234,
        },
    ];
    assert_eq!(exp_refs, fake.extract_reloc_references());
}

#[test]
fn limit_64() {
    let image_size = 0x3000;
    let base_rva = 0x40000;
    let reloc_data = parse_hex(
        "00 00 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         00 10 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         F0 2F 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         F4 2F 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         F8 2F 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         F9 2F 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         FC 2F 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         FF 2F 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         00 30 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         01 30 04 00 00 00 00 00 08 00 00 00 00 00 00 00 \
         FC FF FF 7F 00 00 00 00 08 00 00 00 00 00 00 00 \
         FE FF FF 7F 00 00 00 00 08 00 00 00 00 00 00 00 \
         00 00 00 80 00 00 00 00 08 00 00 00 00 00 00 00 \
         FC FF FF FF 00 00 00 00 08 00 00 00 00 00 00 00 \
         FF FF FF FF 00 00 00 00 08 00 00 00 00 00 00 00 \
         00 00 04 00 01 00 00 00 08 00 00 00 00 00 00 00 \
         FF FF FF FF FF FF FF FF 08 00 00 00 00 00 00 00 \
         F8 FF FF FF FF FF FF FF 08 00 00 00 00 00 00 00 \
         34 12 04 00 00 00 00 00 08 00 00 00 00 00 00 00",
    );
    let fake = FakeImageWithReloc::new(
        image_size,
        base_rva,
        &[RelocSpec {
            start: 0x600,
            data: reloc_data,
            entry_size: 16,
        }],
        Bitness::Bit64,
        R_X86_64_RELATIVE,
    );
    let exp_refs = vec![
        Reference {
            location: 0x600,
            target: 0x0000,
        },
        Reference {
            location: 0x610,
            target: 0x1000,
        },
        Reference {
            location: 0x620,
            target: 0x2FF0,
        },
        Reference {
            location: 0x630,
            target: 0x2FF4,
        },
        Reference {
            location: 0x640,
            target: 0x2FF8,
        },
        Reference {
            location: 0x720,
            target: 0x1234,
        },
    ];
    assert_eq!(exp_refs, fake.extract_reloc_references());
}
