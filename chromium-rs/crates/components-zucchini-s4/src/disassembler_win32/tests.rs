// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `disassembler_win32`. The C++ file has no unit test file, so these
//! tests use small PE files built here, with the values that the C++ code
//! reads from its headers.

use super::*;
use components_signin_s1::image_utils::ExecutableType;

fn put_u16(buf: &mut [u8], pos: usize, value: u16) {
    buf[pos..pos + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(buf: &mut [u8], pos: usize, value: u32) {
    buf[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
}

/// Builds a PE file with one code section, `.text`, at RVA 0x1000 and file
/// offset 0x200, of size 0x200. The optional header has the magic of the
/// architecture, unless `magic` is given.
fn make_pe(is_64: bool, magic: Option<u16>, section_characteristics: u32) -> Vec<u8> {
    let pe_pos = 0x40usize;
    let coff_pos = pe_pos + 4;
    let optional_size = if is_64 {
        size_of::<ImageOptionalHeader64>()
    } else {
        size_of::<ImageOptionalHeader>()
    };
    let optional_pos = coff_pos + FILE_HEADER_SIZE;
    let section_pos = optional_pos + optional_size;
    let mut buf = vec![0u8; 0x400];

    // DOS header.
    buf[0..2].copy_from_slice(b"MZ");
    put_u32(
        &mut buf,
        offset_of!(ImageDosHeader, e_lfanew),
        pe_pos as u32,
    );

    // PE magic and file header.
    buf[pe_pos..pe_pos + 4].copy_from_slice(&[b'P', b'E', 0, 0]);
    put_u16(
        &mut buf,
        coff_pos + offset_of!(ImageFileHeader, number_of_sections),
        1,
    );
    put_u16(
        &mut buf,
        coff_pos + offset_of!(ImageFileHeader, size_of_optional_header),
        optional_size as u16,
    );

    // Optional header.
    let default_magic = if is_64 { 0x20B } else { 0x10B };
    put_u16(
        &mut buf,
        optional_pos + offset_of!(ImageOptionalHeader, magic),
        magic.unwrap_or(default_magic),
    );
    if is_64 {
        let base = offset_of!(ImageOptionalHeader64, image_base);
        buf[optional_pos + base..optional_pos + base + 8]
            .copy_from_slice(&0x1_4000_0000u64.to_le_bytes());
        put_u32(
            &mut buf,
            optional_pos + offset_of!(ImageOptionalHeader64, size_of_image),
            0x2000,
        );
        put_u32(
            &mut buf,
            optional_pos + offset_of!(ImageOptionalHeader64, number_of_rva_and_sizes),
            16,
        );
    } else {
        put_u32(
            &mut buf,
            optional_pos + offset_of!(ImageOptionalHeader, image_base),
            0x40_0000,
        );
        put_u32(
            &mut buf,
            optional_pos + offset_of!(ImageOptionalHeader, size_of_image),
            0x2000,
        );
        put_u32(
            &mut buf,
            optional_pos + offset_of!(ImageOptionalHeader, number_of_rva_and_sizes),
            16,
        );
    }

    // The section header of `.text`.
    buf[section_pos..section_pos + 5].copy_from_slice(b".text");
    let s = |field: usize| section_pos + field;
    put_u32(
        &mut buf,
        s(offset_of!(ImageSectionHeader, virtual_size)),
        0x100,
    );
    put_u32(
        &mut buf,
        s(offset_of!(ImageSectionHeader, virtual_address)),
        0x1000,
    );
    put_u32(
        &mut buf,
        s(offset_of!(ImageSectionHeader, size_of_raw_data)),
        0x200,
    );
    put_u32(
        &mut buf,
        s(offset_of!(ImageSectionHeader, file_offset_of_raw_data)),
        0x200,
    );
    put_u32(
        &mut buf,
        s(offset_of!(ImageSectionHeader, characteristics)),
        section_characteristics,
    );
    buf
}

const CODE: u32 = CODE_CHARACTERISTICS;

#[test]
fn quick_detect_accepts_pe_and_rejects_others() {
    let pe32 = make_pe(false, None, CODE);
    assert!(DisassemblerWin32::<Win32X86Traits>::quick_detect(
        ConstBufferView::new(&pe32)
    ));
    assert!(!DisassemblerWin32::<Win32X86Traits>::quick_detect(
        ConstBufferView::new(b"MZ")
    ));
    assert!(!DisassemblerWin32::<Win32X86Traits>::quick_detect(
        ConstBufferView::new(b"\x7fELF")
    ));

    // A PE header that is not aligned to 8 bytes is rejected.
    let mut misaligned = pe32.clone();
    put_u32(&mut misaligned, offset_of!(ImageDosHeader, e_lfanew), 0x41);
    assert!(!DisassemblerWin32::<Win32X86Traits>::quick_detect(
        ConstBufferView::new(&misaligned)
    ));
}

#[test]
fn parse_x86_pe_shrinks_image_and_describes_references() {
    let pe32 = make_pe(false, None, CODE);
    let image = ConstBufferView::new(&pe32);
    let mut disasm = DisassemblerWin32::<Win32X86Traits>::new();
    assert!(disasm.parse(image));
    assert_eq!(disasm.exe_type(), ExecutableType::Win32X86);
    assert_eq!(disasm.exe_type_string(), "Windows PE x86");
    // The image ends where the section data ends.
    assert_eq!(disasm.size(), 0x400);

    let traits = disasm.reference_type_traits();
    let widths: Vec<OffsetT> = traits.iter().map(|t| t.width).collect();
    assert_eq!(widths, vec![2, 4, 4]);

    // There is no reloc table, so the reloc reader is empty.
    let mut relocs = disasm.make_read_relocs(0, 0x400);
    assert!(relocs.get_next().is_none());
}

#[test]
fn parse_x64_pe_has_eight_byte_absolute_addresses() {
    let pe64 = make_pe(true, None, CODE);
    let mut disasm = DisassemblerWin32::<Win32X64Traits>::new();
    assert!(disasm.parse(ConstBufferView::new(&pe64)));
    assert_eq!(disasm.exe_type(), ExecutableType::Win32X64);
    assert_eq!(disasm.exe_type_string(), "Windows PE x64");
    let widths: Vec<OffsetT> = disasm
        .reference_type_traits()
        .iter()
        .map(|t| t.width)
        .collect();
    assert_eq!(widths, vec![2, 8, 4]);
}

#[test]
fn parse_rejects_wrong_magic_and_missing_code() {
    // The 64-bit magic in a 32-bit optional header.
    let wrong_magic = make_pe(false, Some(0x20B), CODE);
    let mut disasm = DisassemblerWin32::<Win32X86Traits>::new();
    assert!(!disasm.parse(ConstBufferView::new(&wrong_magic)));

    // A file without a code section is rejected.
    let no_code = make_pe(false, None, 0);
    let mut disasm = DisassemblerWin32::<Win32X86Traits>::new();
    assert!(!disasm.parse(ConstBufferView::new(&no_code)));
}
