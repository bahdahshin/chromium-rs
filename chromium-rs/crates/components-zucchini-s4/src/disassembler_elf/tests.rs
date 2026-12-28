// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/disassembler_elf_unittest.cc`.
//!
//! The C++ tests build the disassemblers with `Disassembler::Make()` and read
//! the references through `ReferenceGroup`s. Here the same disassemblers are
//! built with `parse()` and read through the `make_read_*()` methods, which
//! perform the same lazy parsing. The `ReferenceGroup` indirection is not
//! ported (see `crate` docs).

use super::*;
use components_optimization_guide_s11::type_elf::{
    Elf32Ehdr, Elf64Ehdr, Elf64Rela, Elf64Shdr, EI_CLASS, EI_DATA, EI_VERSION, ELFCLASS64, EM_386,
    EM_AARCH64, EM_X86_64, ET_DYN, ET_EXEC, R_AARCH64_RELATIVE, R_X86_64_RELATIVE, SHF_ALLOC,
    SHF_EXECINSTR, SHF_WRITE, SHT_PROGBITS, SHT_RELA, SHT_STRTAB,
};
use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView, Pod};
use components_signin_s1::image_utils::{Reference, ReferenceMixer};
use components_zucchini_s3::arm_utils::{AddrTraitsImmd14, AddrTraitsImmd19, AddrTraitsImmd26};

/// `ParseHexString`: hexadecimal byte pairs separated by spaces.
fn parse_hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).expect("hex byte"))
        .collect()
}

/// Writes `value` at `pos` of `buf`, little-endian.
fn put<T: Pod>(buf: &mut [u8], pos: usize, value: T) {
    MutableBufferView::new(buf).write(pos, value);
}

/// Reads all references of `reader`, in order.
fn read_all(reader: &mut dyn ReferenceReader) -> Vec<Reference> {
    let mut refs = Vec::new();
    while let Some(reference) = reader.get_next() {
        refs.push(reference);
    }
    refs
}

/// A section header that carries only the fields that `IsTargetOffsetInElfSectionList()` reads.
#[derive(Clone, Copy)]
struct FakeElfShdr {
    sh_offset: u64,
    sh_size: u64,
}

impl ElfShdr for FakeElfShdr {
    fn sh_type(&self) -> u32 {
        0
    }
    fn sh_flags(&self) -> u64 {
        0
    }
    fn sh_addr(&self) -> u64 {
        0
    }
    fn sh_offset(&self) -> u64 {
        self.sh_offset
    }
    fn sh_size(&self) -> u64 {
        self.sh_size
    }
    fn sh_entsize(&self) -> u64 {
        0
    }
    fn section_dimensions(&self) -> Option<SectionDimensionsElf> {
        None
    }
}

#[test]
fn is_target_offset_in_elf_section_list_sweeps() {
    // Calls IsTargetOffsetInElfSectionList() for fixed `sorted_list`, and sweeps
    // offsets in [lo, hi). Renders results into a string consisting of '.' (not
    // in list) and '*' (in list).
    let test = |sorted_list: &[FakeElfShdr], lo: OffsetT, hi: OffsetT| -> String {
        // Ensure `sorted_list` is indeed sorted, without overlaps.
        for pair in sorted_list.windows(2) {
            if pair[1].sh_offset < pair[0].sh_offset + pair[0].sh_size {
                return "(Bad input)".to_string();
            }
        }
        (lo..hi)
            .map(|offset| {
                if is_target_offset_in_elf_section_list(sorted_list, offset) {
                    '*'
                } else {
                    '.'
                }
            })
            .collect()
    };
    let h = |sh_offset: u64, sh_size: u64| FakeElfShdr { sh_offset, sh_size };

    assert_eq!("..........", test(&[], 0, 10));
    assert_eq!("*.........", test(&[h(0, 1)], 0, 10));
    assert_eq!("...*......", test(&[h(3, 1)], 0, 10));
    assert_eq!("...****...", test(&[h(3, 4)], 0, 10));
    assert_eq!("...****...", test(&[h(10003, 4)], 10000, 10010));
    assert_eq!("...********...", test(&[h(3, 4), h(7, 4)], 0, 14));
    assert_eq!("...****.****...", test(&[h(3, 4), h(8, 4)], 0, 15));
    assert_eq!("...****..****...", test(&[h(3, 4), h(9, 4)], 0, 16));
    assert_eq!("..****...*****..", test(&[h(2, 4), h(9, 5)], 0, 16));
    assert_eq!("...***......***..", test(&[h(3, 3), h(12, 3)], 0, 17));

    // Many small ranges.
    assert_eq!(
        "..**.**.*.*...*.*.**...**.*.**.*..",
        test(
            &[
                h(2, 2),
                h(5, 2),
                h(8, 1),
                h(10, 1),
                h(14, 1),
                h(16, 1),
                h(18, 2),
                h(23, 2),
                h(26, 1),
                h(28, 2),
                h(31, 1),
            ],
            0,
            34
        )
    );
    assert_eq!(
        "..*****.****.***.**.*..",
        test(
            &[h(137, 5), h(143, 4), h(148, 3), h(152, 2), h(155, 1)],
            135,
            158
        )
    );
    // Consecutive.
    assert_eq!(
        "..***************..",
        test(
            &[h(137, 5), h(142, 4), h(146, 3), h(149, 2), h(151, 1)],
            135,
            154
        )
    );
    // Hover around 32 (power of 2).
    assert_eq!(
        "..*******************************..",
        test(&[h(2002, 31)], 2000, 2035)
    );
    assert_eq!(
        "..********************************..",
        test(&[h(5002, 32)], 5000, 5036)
    );
    assert_eq!(
        "..*********************************..",
        test(&[h(8002, 33)], 8000, 8037)
    );
    // Consecutive + small gap.
    assert_eq!(
        "..*****************.***********..",
        test(
            &[h(9876543, 8), h(9876551, 9), h(9876561, 11)],
            9876541,
            9876574
        )
    );
    // Sample internal of big range.
    assert_eq!(
        "**************************************************",
        test(&[h(100, 1000000)], 5000, 5050)
    );
    // Sample boundaries of big range.
    assert_eq!(
        ".........................*************************",
        test(&[h(100, 1000000)], 75, 125)
    );
    assert_eq!(
        "*************************.........................",
        test(&[h(100, 1000000)], 1000075, 1000125)
    );
    // 1E9 is still good.
    assert_eq!(
        ".....*.....",
        test(&[h(1000000000, 1)], 999999995, 1000000006)
    );
}

#[test]
fn quick_detect() {
    // Empty.
    assert!(!DisassemblerElfX86::quick_detect(ConstBufferView::new(&[])));
    assert!(!DisassemblerElfX64::quick_detect(ConstBufferView::new(&[])));

    // Unrelated.
    let data = parse_hex("DE AD");
    assert!(!DisassemblerElfX86::quick_detect(ConstBufferView::new(
        &data
    )));
    assert!(!DisassemblerElfX64::quick_detect(ConstBufferView::new(
        &data
    )));

    // Only Magic.
    let data = parse_hex("7F 45 4C 46");
    assert!(!DisassemblerElfX86::quick_detect(ConstBufferView::new(
        &data
    )));
    assert!(!DisassemblerElfX64::quick_detect(ConstBufferView::new(
        &data
    )));

    // Only identification.
    let data = parse_hex("7F 45 4C 46 01 01 01 00 00 00 00 00 00 00 00 00");
    assert!(!DisassemblerElfX86::quick_detect(ConstBufferView::new(
        &data
    )));
    assert!(!DisassemblerElfX64::quick_detect(ConstBufferView::new(
        &data
    )));

    // Large enough, filled with zeros.
    let data = vec![0u8; size_of::<Elf32Ehdr>()];
    assert!(!DisassemblerElfX86::quick_detect(ConstBufferView::new(
        &data
    )));
    assert!(!DisassemblerElfX64::quick_detect(ConstBufferView::new(
        &data
    )));

    // Not random: the C++ uses `base::RandBytes()`, which is replaced here by a
    // fixed byte pattern that does not start with the magic.
    let data: Vec<u8> = (0..64u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    assert!(!DisassemblerElfX86::quick_detect(ConstBufferView::new(
        &data
    )));
    assert!(!DisassemblerElfX64::quick_detect(ConstBufferView::new(
        &data
    )));

    // Typical x86 elf header.
    {
        let mut data = vec![0u8; size_of::<Elf32Ehdr>()];
        data[..16].copy_from_slice(&parse_hex(
            "7F 45 4C 46 01 01 01 00 00 00 00 00 00 00 00 00",
        ));
        put(&mut data, offset_of!(Elf32Ehdr, e_type), ET_EXEC);
        put(&mut data, offset_of!(Elf32Ehdr, e_machine), EM_386);
        put(&mut data, offset_of!(Elf32Ehdr, e_version), 1u32);
        put(
            &mut data,
            offset_of!(Elf32Ehdr, e_shentsize),
            size_of::<Elf32Shdr>() as u16,
        );
        assert!(DisassemblerElfX86::quick_detect(ConstBufferView::new(
            &data
        )));
        assert!(!DisassemblerElfX64::quick_detect(ConstBufferView::new(
            &data
        )));
    }

    // Typical x64 elf header.
    {
        let mut data = vec![0u8; size_of::<Elf64Ehdr>()];
        data[..16].copy_from_slice(&parse_hex(
            "7F 45 4C 46 02 01 01 00 00 00 00 00 00 00 00 00",
        ));
        put(&mut data, offset_of!(Elf64Ehdr, e_type), ET_EXEC);
        put(&mut data, offset_of!(Elf64Ehdr, e_machine), EM_X86_64);
        put(&mut data, offset_of!(Elf64Ehdr, e_version), 1u32);
        put(
            &mut data,
            offset_of!(Elf64Ehdr, e_shentsize),
            size_of::<Elf64Shdr>() as u16,
        );
        assert!(!DisassemblerElfX86::quick_detect(ConstBufferView::new(
            &data
        )));
        assert!(DisassemblerElfX64::quick_detect(ConstBufferView::new(
            &data
        )));
    }
}

/// File offsets of the minimal ELF64 image built by `build_minimal_elf64()`.
const TEXT_OFF: usize = 0x1000;
const TEXT_SIZE: usize = 0x40;
const DATA_OFF: usize = 0x2000;
const DATA_SIZE: usize = 0x10;
const RELA_OFF: usize = 0x2100;
const STRTAB_OFF: usize = 0x2200;
const SHDR_OFF: usize = 0x2300;
const NUM_SECTIONS: usize = 5;

/// The fields of a 64-bit section header that the tests set, in the order
/// `sh_type`, `sh_flags`, `sh_addr`, `sh_offset`, `sh_size`, `sh_entsize`.
type Shdr64Fields = (u32, u64, u64, u64, u64, u64);

/// Writes section header `index` of the minimal ELF64 image built by
/// `build_minimal_elf64()`.
fn write_shdr64(buf: &mut [u8], index: usize, fields: Shdr64Fields) {
    let (sh_type, sh_flags, sh_addr, sh_offset, sh_size, sh_entsize) = fields;
    let base = SHDR_OFF + index * size_of::<Elf64Shdr>();
    put(buf, base + offset_of!(Elf64Shdr, sh_type), sh_type);
    put(buf, base + offset_of!(Elf64Shdr, sh_flags), sh_flags);
    put(buf, base + offset_of!(Elf64Shdr, sh_addr), sh_addr);
    put(buf, base + offset_of!(Elf64Shdr, sh_offset), sh_offset);
    put(buf, base + offset_of!(Elf64Shdr, sh_size), sh_size);
    put(buf, base + offset_of!(Elf64Shdr, sh_entsize), sh_entsize);
}

/// Builds a minimal 64-bit ELF image with .text (offset 0x1000, size 0x40),
/// .data (offset 0x2000, size 0x10, 1 abs32 pointer to .text+0x20), and
/// .rela.dyn (offset 0x2100, 1 relative relocation targeting .data+0).
fn build_minimal_elf64(machine: u16, rel_type: u32, text_bytes: &[u8]) -> Vec<u8> {
    let image_size = SHDR_OFF + NUM_SECTIONS * size_of::<Elf64Shdr>();
    let mut buf = vec![0u8; image_size];

    buf[..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
    buf[EI_CLASS] = ELFCLASS64;
    buf[EI_DATA] = 1; // ELFDATA2LSB.
    buf[EI_VERSION] = 1;
    put(&mut buf, offset_of!(Elf64Ehdr, e_type), ET_DYN);
    put(&mut buf, offset_of!(Elf64Ehdr, e_machine), machine);
    put(&mut buf, offset_of!(Elf64Ehdr, e_version), 1u32);
    put(&mut buf, offset_of!(Elf64Ehdr, e_shoff), SHDR_OFF as u64);
    put(
        &mut buf,
        offset_of!(Elf64Ehdr, e_ehsize),
        size_of::<Elf64Ehdr>() as u16,
    );
    put(&mut buf, offset_of!(Elf64Ehdr, e_phnum), 0u16);
    put(
        &mut buf,
        offset_of!(Elf64Ehdr, e_shentsize),
        size_of::<Elf64Shdr>() as u16,
    );
    put(
        &mut buf,
        offset_of!(Elf64Ehdr, e_shnum),
        NUM_SECTIONS as u16,
    );
    put(&mut buf, offset_of!(Elf64Ehdr, e_shstrndx), 4u16);

    // Copy executable instructions into .text.
    assert!(text_bytes.len() <= TEXT_SIZE);
    buf[TEXT_OFF..TEXT_OFF + text_bytes.len()].copy_from_slice(text_bytes);

    // Store an abs32 target RVA pointing to .text + 0x20.
    put(&mut buf, DATA_OFF, (TEXT_OFF + 0x20) as u64);

    // Store one relative relocation pointing to .data + 0.
    put(
        &mut buf,
        RELA_OFF + offset_of!(Elf64Rela, r_offset),
        DATA_OFF as u64,
    );
    put(
        &mut buf,
        RELA_OFF + offset_of!(Elf64Rela, r_info),
        u64::from(rel_type),
    );
    put(&mut buf, RELA_OFF + offset_of!(Elf64Rela, r_addend), 0u64);

    // Section 0: SHT_NULL (already zeroed).
    // Section 1: .text (ALLOC | EXECINSTR).
    write_shdr64(
        &mut buf,
        1,
        (
            SHT_PROGBITS,
            u64::from(SHF_ALLOC | SHF_EXECINSTR),
            TEXT_OFF as u64,
            TEXT_OFF as u64,
            TEXT_SIZE as u64,
            0,
        ),
    );
    // Section 2: .data (ALLOC | WRITE).
    write_shdr64(
        &mut buf,
        2,
        (
            SHT_PROGBITS,
            u64::from(SHF_ALLOC | SHF_WRITE),
            DATA_OFF as u64,
            DATA_OFF as u64,
            DATA_SIZE as u64,
            0,
        ),
    );
    // Section 3: .rela.dyn (SHT_RELA).
    write_shdr64(
        &mut buf,
        3,
        (
            SHT_RELA,
            u64::from(SHF_ALLOC),
            RELA_OFF as u64,
            RELA_OFF as u64,
            size_of::<Elf64Rela>() as u64,
            size_of::<Elf64Rela>() as u64,
        ),
    );
    // Section 4: .shstrtab (1 null byte).
    write_shdr64(&mut buf, 4, (SHT_STRTAB, 0, 0, STRTAB_OFF as u64, 1, 0));

    buf
}

/// Builds three AArch64 branch instructions placed at 0x1000..0x100C in .text
/// all targeting 0x1020:
///   0x1000: tbz  x0, #0, +0x20  (Immd14: 0x36000100)
///   0x1004: b.eq +0x1C          (Immd19: 0x540000E0)
///   0x1008: bl   +0x18          (Immd26: 0x94000006)
fn build_minimal_aarch64_text() -> Vec<u8> {
    let mut text = vec![0u8; 12];
    put(&mut text, 0, 0x3600_0100u32);
    put(&mut text, 4, 0x5400_00E0u32);
    put(&mut text, 8, 0x9400_0006u32);
    text
}

/// The groups of the AArch64 disassembler, in the order of `AArch64ReferenceType`.
#[derive(Clone, Copy, Debug)]
enum AArch64Group {
    Reloc,
    Abs32,
    Immd14,
    Immd19,
    Immd26,
}

const AARCH64_GROUPS: [AArch64Group; 5] = [
    AArch64Group::Reloc,
    AArch64Group::Abs32,
    AArch64Group::Immd14,
    AArch64Group::Immd19,
    AArch64Group::Immd26,
];

/// Reads all references of an AArch64 group, over `[0, hi)`.
fn read_aarch64_group(
    disasm: &mut DisassemblerElfAArch64<'_>,
    group: AArch64Group,
    hi: OffsetT,
) -> Vec<Reference> {
    let mut reader = match group {
        AArch64Group::Reloc => disasm.make_read_relocs(0, hi),
        AArch64Group::Abs32 => disasm.make_read_abs32(0, hi),
        AArch64Group::Immd14 => disasm.make_read_rel32::<AddrTraitsImmd14>(0, hi),
        AArch64Group::Immd19 => disasm.make_read_rel32::<AddrTraitsImmd19>(0, hi),
        AArch64Group::Immd26 => disasm.make_read_rel32::<AddrTraitsImmd26>(0, hi),
    };
    read_all(reader.as_mut())
}

/// The groups of the x64 disassembler, in the order of its `ReferenceType`.
#[derive(Clone, Copy, Debug)]
enum X64Group {
    Reloc,
    Abs32,
    Rel32,
}

/// Reads all references of an x64 group, over `[0, hi)`.
fn read_x64_group(
    disasm: &mut DisassemblerElfX64<'_>,
    group: X64Group,
    hi: OffsetT,
) -> Vec<Reference> {
    let mut reader = match group {
        X64Group::Reloc => disasm.make_read_relocs(0, hi),
        X64Group::Abs32 => disasm.make_read_abs32(0, hi),
        X64Group::Rel32 => disasm.make_read_rel32(0, hi),
    };
    read_all(reader.as_mut())
}

#[test]
fn aarch64_rel32_and_mix() {
    let buf = build_minimal_elf64(
        EM_AARCH64,
        R_AARCH64_RELATIVE,
        &build_minimal_aarch64_text(),
    );
    let mut disasm = DisassemblerElfAArch64::new();
    assert!(disasm.parse(ConstBufferView::new(&buf)));
    let hi = disasm.image().size() as OffsetT;

    assert_eq!(
        read_aarch64_group(&mut disasm, AArch64Group::Immd14, hi),
        vec![Reference {
            location: 0x1000,
            target: 0x1020
        }]
    );
    assert_eq!(
        read_aarch64_group(&mut disasm, AArch64Group::Immd19, hi),
        vec![Reference {
            location: 0x1004,
            target: 0x1020
        }]
    );
    assert_eq!(
        read_aarch64_group(&mut disasm, AArch64Group::Immd26, hi),
        vec![Reference {
            location: 0x1008,
            target: 0x1020
        }]
    );

    // Exercise the mixer with distinct src/dst instructions (different
    // opcode/condition/register and displacement) so mixing must combine dst's
    // operation bits with src's displacement payload.
    //   0x1000: tbnz x1, #0, +0x24 (Immd14: 0x37000121) -> mix yields 0x37000101
    //   0x1004: b.ne +0x20         (Immd19: 0x54000101) -> mix yields 0x540000E1
    //   0x1008: b    +0x1C         (Immd26: 0x14000007) -> mix yields 0x14000006
    let mut dst_buf = buf.clone();
    put(&mut dst_buf, 0x1000, 0x3700_0121u32);
    put(&mut dst_buf, 0x1004, 0x5400_0101u32);
    put(&mut dst_buf, 0x1008, 0x1400_0007u32);
    let src = ConstBufferView::new(&buf);
    let dst = ConstBufferView::new(&dst_buf);

    fn check_mix(mut mixer: Box<dyn ReferenceMixer + '_>, loc: OffsetT, expected: u32) {
        let mixed = mixer.mix(loc, loc);
        assert_eq!(mixed.size(), 4);
        assert_eq!(mixed.read::<u32>(0), expected);
    }
    check_mix(
        disasm.make_mix_rel32::<AddrTraitsImmd14>(src, dst),
        0x1000,
        0x3700_0101,
    );
    check_mix(
        disasm.make_mix_rel32::<AddrTraitsImmd19>(src, dst),
        0x1004,
        0x5400_00E1,
    );
    check_mix(
        disasm.make_mix_rel32::<AddrTraitsImmd26>(src, dst),
        0x1008,
        0x1400_0006,
    );
}

#[test]
fn aarch64_lazy_parse() {
    let buf = build_minimal_elf64(
        EM_AARCH64,
        R_AARCH64_RELATIVE,
        &build_minimal_aarch64_text(),
    );
    let image = ConstBufferView::new(&buf);

    // Disassembler 1: read rel32 first (before relocs/abs32) to verify lazy
    // parsing defers work during parse() and triggers prerequisites automatically.
    let mut disasm_rel32_first = DisassemblerElfAArch64::new();
    assert!(disasm_rel32_first.parse(image));
    assert!(!disasm_rel32_first.has_parsed_section_headers_for_testing());
    assert!(!disasm_rel32_first.has_parsed_abs32_for_testing());
    assert!(!disasm_rel32_first.has_parsed_rel32_for_testing());
    let hi = disasm_rel32_first.image().size() as OffsetT;

    assert_eq!(
        read_aarch64_group(&mut disasm_rel32_first, AArch64Group::Immd14, hi),
        vec![Reference {
            location: 0x1000,
            target: 0x1020
        }]
    );
    assert!(disasm_rel32_first.has_parsed_section_headers_for_testing());
    assert!(disasm_rel32_first.has_parsed_abs32_for_testing());
    assert!(disasm_rel32_first.has_parsed_rel32_for_testing());
    assert_eq!(
        read_aarch64_group(&mut disasm_rel32_first, AArch64Group::Immd19, hi),
        vec![Reference {
            location: 0x1004,
            target: 0x1020
        }]
    );
    assert_eq!(
        read_aarch64_group(&mut disasm_rel32_first, AArch64Group::Immd26, hi),
        vec![Reference {
            location: 0x1008,
            target: 0x1020
        }]
    );
    assert_eq!(
        read_aarch64_group(&mut disasm_rel32_first, AArch64Group::Abs32, hi),
        vec![Reference {
            location: 0x2000,
            target: 0x1020
        }]
    );
    assert_eq!(
        read_aarch64_group(&mut disasm_rel32_first, AArch64Group::Reloc, hi),
        vec![Reference {
            location: 0x2100,
            target: 0x2000
        }]
    );

    // Disassembler 2: read abs32 first on a fresh disassembler to exercise
    // the lazy trigger of make_read_abs32() without parsing rel32.
    let mut disasm_abs32_first = DisassemblerElfAArch64::new();
    assert!(disasm_abs32_first.parse(image));
    assert!(!disasm_abs32_first.has_parsed_section_headers_for_testing());
    assert!(!disasm_abs32_first.has_parsed_abs32_for_testing());
    assert!(!disasm_abs32_first.has_parsed_rel32_for_testing());
    assert_eq!(
        read_aarch64_group(&mut disasm_abs32_first, AArch64Group::Abs32, hi),
        vec![Reference {
            location: 0x2000,
            target: 0x1020
        }]
    );
    assert!(disasm_abs32_first.has_parsed_section_headers_for_testing());
    assert!(disasm_abs32_first.has_parsed_abs32_for_testing());
    assert!(!disasm_abs32_first.has_parsed_rel32_for_testing());

    // Disassembler 3: read in forward order (reloc -> abs32 -> rel32) to verify
    // progressive lazy parsing, identical results, and idempotent repeated reads.
    let mut disasm_forward = DisassemblerElfAArch64::new();
    assert!(disasm_forward.parse(image));
    assert_eq!(
        read_aarch64_group(&mut disasm_forward, AArch64Group::Reloc, hi),
        vec![Reference {
            location: 0x2100,
            target: 0x2000
        }]
    );
    assert!(disasm_forward.has_parsed_section_headers_for_testing());
    assert!(!disasm_forward.has_parsed_abs32_for_testing());
    assert!(!disasm_forward.has_parsed_rel32_for_testing());
    for group in AARCH64_GROUPS {
        let first = read_aarch64_group(&mut disasm_forward, group, hi);
        let second = read_aarch64_group(&mut disasm_forward, group, hi);
        assert_eq!(first, second);
        assert_eq!(
            first,
            read_aarch64_group(&mut disasm_rel32_first, group, hi)
        );
    }

    // Writers work on a fresh disassembler without triggering any lazy section
    // or reference parsing (matching the new image during patch apply).
    let mut mutable_buf = buf.clone();
    let mut disasm_write_only = DisassemblerElfAArch64::new();
    assert!(disasm_write_only.parse(ConstBufferView::new(&buf)));
    assert!(!disasm_write_only.has_parsed_section_headers_for_testing());
    assert!(!disasm_write_only.has_parsed_abs32_for_testing());
    assert!(!disasm_write_only.has_parsed_rel32_for_testing());
    {
        let mut bl_writer = disasm_write_only
            .make_write_rel32::<AddrTraitsImmd26>(MutableBufferView::new(&mut mutable_buf));
        bl_writer.put_next(Reference {
            location: 0x1008,
            target: 0x1024,
        });
    }
    // BL from 0x1008 to 0x1024 is +0x1C (imm26 = 7 -> 0x94000007).
    assert_eq!(
        ConstBufferView::new(&mutable_buf).read::<u32>(0x1008),
        0x9400_0007
    );
    assert!(!disasm_write_only.has_parsed_section_headers_for_testing());
    assert!(!disasm_write_only.has_parsed_abs32_for_testing());
    assert!(!disasm_write_only.has_parsed_rel32_for_testing());
}

#[test]
fn aarch64_lazy_rel32_masks_abs32() {
    // Verify parse_and_store_rel32() lazily parses abs32 before scanning .text:
    // place an 8-byte abs32 pointer inside .text at 0x1010 whose lower 4 bytes
    // (0x14000004) also decode as an AArch64 `b +0x10` (Immd26 -> 0x1020).
    const TEXT_BASE_RVA: u64 = 0x1400_0000;
    let mut buf = build_minimal_elf64(
        EM_AARCH64,
        R_AARCH64_RELATIVE,
        &build_minimal_aarch64_text(),
    );
    // Update .text sh_addr to TEXT_BASE_RVA so 0x14000004 is a valid RVA in
    // .text (offset 0x1004).
    write_shdr64(
        &mut buf,
        1,
        (
            SHT_PROGBITS,
            u64::from(SHF_ALLOC | SHF_EXECINSTR),
            TEXT_BASE_RVA,
            TEXT_OFF as u64,
            TEXT_SIZE as u64,
            0,
        ),
    );
    // Write 0x0000000014000004 at .text + 0x10 (offset 0x1010) and update
    // .data's pointer to target .text + 0x20 under TEXT_BASE_RVA.
    put(&mut buf, 0x1010, TEXT_BASE_RVA + 4);
    put(&mut buf, DATA_OFF, TEXT_BASE_RVA + 0x20);
    // Point .rela.dyn entry 0 to .text + 0x10 so it is an abs32 in .text.
    put(
        &mut buf,
        RELA_OFF + offset_of!(Elf64Rela, r_offset),
        TEXT_BASE_RVA + 0x10,
    );
    put(
        &mut buf,
        RELA_OFF + offset_of!(Elf64Rela, r_info),
        u64::from(R_AARCH64_RELATIVE),
    );
    put(&mut buf, RELA_OFF + offset_of!(Elf64Rela, r_addend), 0u64);

    // Reading Immd26 first must mask out 0x1010 via lazy abs32 parsing.
    let mut disasm_masked = DisassemblerElfAArch64::new();
    assert!(disasm_masked.parse(ConstBufferView::new(&buf)));
    let hi = disasm_masked.image().size() as OffsetT;
    assert_eq!(
        read_aarch64_group(&mut disasm_masked, AArch64Group::Immd26, hi),
        vec![Reference {
            location: 0x1008,
            target: 0x1020
        }]
    );
    assert_eq!(
        read_aarch64_group(&mut disasm_masked, AArch64Group::Abs32, hi),
        vec![Reference {
            location: 0x1010,
            target: 0x1004
        }]
    );

    // Control: without that relocation, the same bytes at 0x1010 decode as
    // Immd26 -> 0x1020, confirming abs32 masking is what suppressed it.
    put(
        &mut buf,
        RELA_OFF + offset_of!(Elf64Rela, r_offset),
        DATA_OFF as u64,
    );
    let mut disasm_unmasked = DisassemblerElfAArch64::new();
    assert!(disasm_unmasked.parse(ConstBufferView::new(&buf)));
    let hi = disasm_unmasked.image().size() as OffsetT;
    assert_eq!(
        read_aarch64_group(&mut disasm_unmasked, AArch64Group::Immd26, hi),
        vec![
            Reference {
                location: 0x1008,
                target: 0x1020
            },
            Reference {
                location: 0x1010,
                target: 0x1020
            },
        ]
    );
}

#[test]
fn x64_lazy_parse() {
    // 0x1000: call +0x1B -> target 0x1005 + 0x1B = 0x1020 (rel32 at 0x1001).
    let text = [0xE8, 0x1B, 0x00, 0x00, 0x00];
    let buf = build_minimal_elf64(EM_X86_64, R_X86_64_RELATIVE, &text);
    let image = ConstBufferView::new(&buf);

    let mut disasm = DisassemblerElfX64::new();
    assert!(disasm.parse(image));
    assert!(!disasm.has_parsed_section_headers_for_testing());
    assert!(!disasm.has_parsed_abs32_for_testing());
    assert!(!disasm.has_parsed_rel32_for_testing());
    let hi = disasm.image().size() as OffsetT;

    // Read rel32 first, then abs32 and relocs.
    assert_eq!(
        read_x64_group(&mut disasm, X64Group::Rel32, hi),
        vec![Reference {
            location: 0x1001,
            target: 0x1020
        }]
    );
    assert!(disasm.has_parsed_section_headers_for_testing());
    assert!(disasm.has_parsed_abs32_for_testing());
    assert!(disasm.has_parsed_rel32_for_testing());
    assert_eq!(
        read_x64_group(&mut disasm, X64Group::Abs32, hi),
        vec![Reference {
            location: 0x2000,
            target: 0x1020
        }]
    );
    assert_eq!(
        read_x64_group(&mut disasm, X64Group::Reloc, hi),
        vec![Reference {
            location: 0x2100,
            target: 0x2000
        }]
    );

    // Read abs32 first on a fresh disassembler to exercise the lazy trigger of
    // make_read_abs32() without parsing rel32.
    let mut disasm_abs32_first = DisassemblerElfX64::new();
    assert!(disasm_abs32_first.parse(image));
    assert!(!disasm_abs32_first.has_parsed_section_headers_for_testing());
    assert!(!disasm_abs32_first.has_parsed_abs32_for_testing());
    assert!(!disasm_abs32_first.has_parsed_rel32_for_testing());
    assert_eq!(
        read_x64_group(&mut disasm_abs32_first, X64Group::Abs32, hi),
        vec![Reference {
            location: 0x2000,
            target: 0x1020
        }]
    );
    assert!(disasm_abs32_first.has_parsed_section_headers_for_testing());
    assert!(disasm_abs32_first.has_parsed_abs32_for_testing());
    assert!(!disasm_abs32_first.has_parsed_rel32_for_testing());
}
