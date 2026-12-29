// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/type_win_pe.h`: the structures of the Portable
//! Executable (PE) format, taken from WINNT.h, and their layout.
//!
//! The C++ `#pragma pack(push, 1)` is `#[repr(C, packed)]`. Fields of a packed
//! struct are read by copy, never by reference. Each `static_assert` of the
//! C++ is a `const` assertion here.

/// `pe::kImageNumberOfDirectoryEntries` (`IMAGE_NUMBEROF_DIRECTORY_ENTRIES`).
pub const IMAGE_NUMBER_OF_DIRECTORY_ENTRIES: usize = 16;

/// `pe::kIndexOfBaseRelocationTable` (`IMAGE_FILE_BASE_RELOCATION_TABLE`).
pub const INDEX_OF_BASE_RELOCATION_TABLE: usize = 5;

/// `pe::kImageScnMemExecute` (`IMAGE_SCN_MEM_EXECUTE`).
pub const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;

/// `pe::kImageScnMemRead` (`IMAGE_SCN_MEM_READ`).
pub const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;

/// `pe::ImageDOSHeader` (`IMAGE_DOS_HEADER`).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct ImageDosHeader {
    /// 0x00.
    pub e_magic: u16,
    pub e_cblp: u16,
    pub e_cp: u16,
    pub e_crlc: u16,
    pub e_cparhdr: u16,
    pub e_minalloc: u16,
    pub e_maxalloc: u16,
    pub e_ss: u16,
    /// 0x10.
    pub e_sp: u16,
    pub e_csum: u16,
    pub e_ip: u16,
    pub e_cs: u16,
    pub e_lfarlc: u16,
    pub e_ovno: u16,
    pub e_res: [u16; 4],
    /// 0x24.
    pub e_oemid: u16,
    pub e_oeminfo: u16,
    pub e_res2: [u16; 10],
    /// 0x3C.
    pub e_lfanew: u32,
}
const _: () = assert!(size_of::<ImageDosHeader>() == 0x40);

/// `pe::ImageSectionHeader` (`IMAGE_SECTION_HEADER`).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct ImageSectionHeader {
    pub name: [u8; 8],
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub size_of_raw_data: u32,
    pub file_offset_of_raw_data: u32,
    /// Always zero in an image.
    pub pointer_to_relocations: u32,
    /// Always zero in an image.
    pub pointer_to_line_numbers: u32,
    /// Always zero in an image.
    pub number_of_relocations: u16,
    /// Always zero in an image.
    pub number_of_line_numbers: u16,
    pub characteristics: u32,
}
const _: () = assert!(size_of::<ImageSectionHeader>() == 0x28);

/// `pe::ImageDataDirectory` (`IMAGE_DATA_DIRECTORY`).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct ImageDataDirectory {
    pub virtual_address: u32,
    pub size: u32,
}
const _: () = assert!(size_of::<ImageDataDirectory>() == 0x08);

/// `pe::ImageFileHeader` (`IMAGE_FILE_HEADER`).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct ImageFileHeader {
    pub machine: u16,
    pub number_of_sections: u16,
    pub time_date_stamp: u32,
    pub pointer_to_symbol_table: u32,
    pub number_of_symbols: u32,
    pub size_of_optional_header: u16,
    pub characteristics: u16,
}
const _: () = assert!(size_of::<ImageFileHeader>() == 0x14);

/// `pe::ImageOptionalHeader` (`IMAGE_OPTIONAL_HEADER`, PE32).
///
/// The number of entries of `data_directory` is `number_of_rva_and_sizes`, so
/// an access to `data_directory` must check it against that bound.
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct ImageOptionalHeader {
    /// 0x00: 0x10B.
    pub magic: u16,
    pub major_linker_version: u8,
    pub minor_linker_version: u8,
    pub size_of_code: u32,
    pub size_of_initialized_data: u32,
    pub size_of_uninitialized_data: u32,
    /// 0x10.
    pub address_of_entry_point: u32,
    pub base_of_code: u32,
    pub base_of_data: u32,
    pub image_base: u32,
    /// 0x20.
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub major_operating_system_version: u16,
    pub minor_operating_system_version: u16,
    pub major_image_version: u16,
    pub minor_image_version: u16,
    /// 0x30.
    pub major_subsystem_version: u16,
    pub minor_subsystem_version: u16,
    pub win32_version_value: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    /// 0x40.
    pub check_sum: u32,
    pub subsystem: u16,
    pub dll_characteristics: u16,
    pub size_of_stack_reserve: u32,
    pub size_of_stack_commit: u32,
    /// 0x50.
    pub size_of_heap_reserve: u32,
    pub size_of_heap_commit: u32,
    pub loader_flags: u32,
    pub number_of_rva_and_sizes: u32,
    /// 0x60.
    pub data_directory: [ImageDataDirectory; IMAGE_NUMBER_OF_DIRECTORY_ENTRIES],
}
const _: () = assert!(size_of::<ImageOptionalHeader>() == 0xE0);

/// `pe::ImageOptionalHeader64` (`IMAGE_OPTIONAL_HEADER64`, PE32+).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct ImageOptionalHeader64 {
    /// 0x00: 0x20B.
    pub magic: u16,
    pub major_linker_version: u8,
    pub minor_linker_version: u8,
    pub size_of_code: u32,
    pub size_of_initialized_data: u32,
    pub size_of_uninitialized_data: u32,
    /// 0x10.
    pub address_of_entry_point: u32,
    pub base_of_code: u32,
    pub image_base: u64,
    /// 0x20.
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub major_operating_system_version: u16,
    pub minor_operating_system_version: u16,
    pub major_image_version: u16,
    pub minor_image_version: u16,
    /// 0x30.
    pub major_subsystem_version: u16,
    pub minor_subsystem_version: u16,
    pub win32_version_value: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    /// 0x40.
    pub check_sum: u32,
    pub subsystem: u16,
    pub dll_characteristics: u16,
    pub size_of_stack_reserve: u64,
    /// 0x50.
    pub size_of_stack_commit: u64,
    pub size_of_heap_reserve: u64,
    /// 0x60.
    pub size_of_heap_commit: u64,
    pub loader_flags: u32,
    pub number_of_rva_and_sizes: u32,
    /// 0x70.
    pub data_directory: [ImageDataDirectory; IMAGE_NUMBER_OF_DIRECTORY_ENTRIES],
}
const _: () = assert!(size_of::<ImageOptionalHeader64>() == 0xF0);

/// `pe::RelocHeader`: the header of a block of base relocations.
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
pub struct RelocHeader {
    pub rva_hi: u32,
    pub size: u32,
}
const _: () = assert!(size_of::<RelocHeader>() == 8);

/// `zucchini::kCodeCharacteristics`: the characteristics usually associated
/// with code sections.
pub const CODE_CHARACTERISTICS: u32 = IMAGE_SCN_MEM_EXECUTE | IMAGE_SCN_MEM_READ;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_characteristics_combine_execute_and_read() {
        assert_eq!(CODE_CHARACTERISTICS, 0x6000_0000);
    }

    #[test]
    fn packed_fields_read_back_by_copy() {
        let header = ImageDataDirectory {
            virtual_address: 0x1234,
            size: 0x56,
        };
        let copied = header;
        let virtual_address = copied.virtual_address;
        let size = copied.size;
        assert_eq!(virtual_address, 0x1234);
        assert_eq!(size, 0x56);
    }
}
