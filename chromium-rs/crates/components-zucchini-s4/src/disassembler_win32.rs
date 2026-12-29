// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/disassembler_win32.{h,cc}`: the PE files of
//! Windows, for x86 (32-bit) and x64 (64-bit).
//!
//! The C++ class is a template over `Win32X86Traits` and `Win32X64Traits`,
//! which are [`Win32Traits`] here. The lazily parsed reference storage is
//! filled by the methods that read it, as in the C++.
//!
//! The C++ `Disassembler` subclass is not implemented as the
//! [`Disassembler`](chrome_installer_s2::disassembler::Disassembler) trait.
//! Its `MakeReferenceGroups()` gives each reference type a pair of
//! `std::function`-like factories, and the `ReferenceGroup` of that crate
//! stores them as `'static` closures that receive only `&dyn Disassembler`.
//! Such a closure cannot reach the parsed state, which borrows the image and
//! the translator, without `unsafe` code. The methods here take `&mut self`
//! and return readers and writers that borrow the disassembler.

use std::collections::VecDeque;
use std::marker::PhantomData;
use std::mem::{offset_of, size_of};

use chrome_installer_s2::disassembler::{
    DisassemblerBase, EmptyReferenceReader, EmptyReferenceWriter,
};
use components_affiliations_s1::type_win_pe::{
    ImageDataDirectory, ImageDosHeader, ImageFileHeader, ImageOptionalHeader,
    ImageOptionalHeader64, ImageSectionHeader, CODE_CHARACTERISTICS,
    IMAGE_NUMBER_OF_DIRECTORY_ENTRIES, INDEX_OF_BASE_RELOCATION_TABLE,
};
use components_signin_s1::algorithm::range_is_bounded;
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView, MutableBufferView, Pod};
use components_signin_s1::image_utils::{
    Bitness, ExecutableType, OffsetT, PoolTag, ReferenceReader, ReferenceTypeTraits,
    ReferenceWriter, TypeTag, INVALID_OFFSET,
};
use components_zucchini_s1::address_translator::{
    AddressTranslator, RvaT, RvaToOffsetCache, Unit, RVA_BOUND,
};
use components_zucchini_s3::abs32_utils::{
    remove_overlapping_abs32_locations, remove_untranslatable_abs32, Abs32ReaderWin32,
    Abs32RvaExtractorWin32, Abs32WriterWin32, AbsoluteAddress,
};
use components_zucchini_s3::rel32_finder::{
    Abs32GapFinder, Rel32Finder, Rel32FinderX64, Rel32FinderX86, Rel32IntelResult,
};
use components_zucchini_s3::rel32_utils::{Rel32ReaderX86, Rel32WriterX86};

use crate::reloc_win32::{RelocReaderWin32, RelocRvaReaderWin32, RelocWriterWin32};

#[cfg(test)]
mod tests;

/// The size of `pe::ImageDataDirectory`.
const DATA_DIRECTORY_SIZE: usize = size_of::<ImageDataDirectory>();

/// The size of `pe::ImageSectionHeader`.
const SECTION_HEADER_SIZE: usize = size_of::<ImageSectionHeader>();

/// The size of `pe::ImageFileHeader`.
const FILE_HEADER_SIZE: usize = size_of::<ImageFileHeader>();

/// `ReferenceType`: the types of references of a PE file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ReferenceType {
    Reloc = 0,
    Abs32 = 1,
    Rel32 = 2,
}

/// The number of [`ReferenceType`]s, `kTypeCount`.
pub const TYPE_COUNT: usize = 3;

/// The traits of a PE architecture, `Win32X86Traits` and `Win32X64Traits`.
pub trait Win32Traits {
    /// The reference finder of the rel32 references of this architecture.
    type RelFinder<'a>: Rel32Finder<'a, Rel32 = Rel32IntelResult>;

    /// `kVersion`.
    const VERSION: u16;
    /// `kBitness`.
    const BITNESS: Bitness;
    /// `kExeType`.
    const EXE_TYPE: ExecutableType;
    /// `kMagic`: the magic number of the optional header.
    const MAGIC: u16;
    /// `kRelocType`: the type of the reloc entries of this architecture.
    const RELOC_TYPE: u16;
    /// `kVAWidth`: the width of an absolute address.
    const VA_WIDTH: u32;
    /// `kExeTypeString`.
    const EXE_TYPE_STRING: &'static str;

    /// `sizeof(Traits::ImageOptionalHeader)`.
    fn optional_header_size() -> usize;
    /// `offsetof(ImageOptionalHeader, data_directory)`.
    fn data_directory_offset() -> usize;
    /// `offsetof(ImageOptionalHeader, number_of_rva_and_sizes)`.
    fn number_of_rva_and_sizes_offset() -> usize;
    /// `offsetof(ImageOptionalHeader, size_of_image)`.
    fn size_of_image_offset() -> usize;
    /// `image_base` of the optional header at `pos`, or `None` if it does not
    /// fit in `image`.
    fn read_image_base(image: &ConstBufferView<'_>, pos: usize) -> Option<u64>;

    /// Makes the rel32 reference finder of this architecture.
    fn make_rel_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
    ) -> Self::RelFinder<'a>;
}

/// `Win32X86Traits`.
pub struct Win32X86Traits;

impl Win32Traits for Win32X86Traits {
    type RelFinder<'a> = Rel32FinderX86<'a>;

    const VERSION: u16 = 1;
    const BITNESS: Bitness = Bitness::Bit32;
    const EXE_TYPE: ExecutableType = ExecutableType::Win32X86;
    const MAGIC: u16 = 0x10B;
    const RELOC_TYPE: u16 = 3;
    const VA_WIDTH: u32 = 4;
    const EXE_TYPE_STRING: &'static str = "Windows PE x86";

    fn optional_header_size() -> usize {
        size_of::<ImageOptionalHeader>()
    }
    fn data_directory_offset() -> usize {
        offset_of!(ImageOptionalHeader, data_directory)
    }
    fn number_of_rva_and_sizes_offset() -> usize {
        offset_of!(ImageOptionalHeader, number_of_rva_and_sizes)
    }
    fn size_of_image_offset() -> usize {
        offset_of!(ImageOptionalHeader, size_of_image)
    }
    fn read_image_base(image: &ConstBufferView<'_>, pos: usize) -> Option<u64> {
        let field = pos.checked_add(offset_of!(ImageOptionalHeader, image_base))?;
        read_value::<u32>(image, field).map(u64::from)
    }
    fn make_rel_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
    ) -> Rel32FinderX86<'a> {
        Rel32FinderX86::new(image, translator)
    }
}

/// `Win32X64Traits`.
pub struct Win32X64Traits;

impl Win32Traits for Win32X64Traits {
    type RelFinder<'a> = Rel32FinderX64<'a>;

    const VERSION: u16 = 1;
    const BITNESS: Bitness = Bitness::Bit64;
    const EXE_TYPE: ExecutableType = ExecutableType::Win32X64;
    const MAGIC: u16 = 0x20B;
    const RELOC_TYPE: u16 = 10;
    const VA_WIDTH: u32 = 8;
    const EXE_TYPE_STRING: &'static str = "Windows PE x64";

    fn optional_header_size() -> usize {
        size_of::<ImageOptionalHeader64>()
    }
    fn data_directory_offset() -> usize {
        offset_of!(ImageOptionalHeader64, data_directory)
    }
    fn number_of_rva_and_sizes_offset() -> usize {
        offset_of!(ImageOptionalHeader64, number_of_rva_and_sizes)
    }
    fn size_of_image_offset() -> usize {
        offset_of!(ImageOptionalHeader64, size_of_image)
    }
    fn read_image_base(image: &ConstBufferView<'_>, pos: usize) -> Option<u64> {
        let field = pos.checked_add(offset_of!(ImageOptionalHeader64, image_base))?;
        read_value::<u64>(image, field)
    }
    fn make_rel_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
    ) -> Rel32FinderX64<'a> {
        Rel32FinderX64::new(image, translator)
    }
}

/// Reads a `T` at `pos`, or `None` if it does not fit in `image`.
pub(crate) fn read_value<T: Pod>(image: &ConstBufferView<'_>, pos: usize) -> Option<T> {
    if image.can_access::<T>(pos) {
        Some(image.read::<T>(pos))
    } else {
        None
    }
}

/// `BufferRegion{offset, size}`.
pub(crate) fn region(offset: usize, size: usize) -> BufferRegion {
    BufferRegion { offset, size }
}

/// `ReadWin32Header(image, source)`: checks the DOS and PE headers. On success
/// returns the offset just after the `PE\0\0` magic, which is where the file
/// header starts.
fn read_win32_header(image: &ConstBufferView<'_>) -> Option<usize> {
    // Check "MZ" magic of DOS header.
    let bytes = image.as_span();
    if bytes.get(0..2)? != b"MZ" {
        return None;
    }
    // The DOS header must fit in the image.
    if !image.covers(&region(0, size_of::<ImageDosHeader>())) {
        return None;
    }
    // For `e_lfanew`, reject on misalignment or overlap with DOS header.
    let e_lfanew: u32 = read_value(image, offset_of!(ImageDosHeader, e_lfanew))?;
    if e_lfanew & 7 != 0 || (e_lfanew as usize) < size_of::<ImageDosHeader>() {
        return None;
    }
    // Offset to PE header is in DOS header. Check 'PE\0\0' magic.
    let pe_pos = e_lfanew as usize;
    if bytes.get(pe_pos..pe_pos.checked_add(4)?)? != [b'P', b'E', 0, 0] {
        return None;
    }
    pe_pos.checked_add(4)
}

/// `IsWin32CodeSection(section)`.
fn is_win32_code_section(section: &ImageSectionHeader) -> bool {
    (section.characteristics & CODE_CHARACTERISTICS) == CODE_CHARACTERISTICS
}

/// `DisassemblerWin32<TraitsT>`, without the `Disassembler` trait (see the
/// module documentation).
pub struct DisassemblerWin32<'a, T: Win32Traits> {
    base: DisassemblerBase<'a>,
    /// In-memory copy of sections.
    sections: Vec<ImageSectionHeader>,
    /// Image base address to translate between RVA and VA.
    image_base: u64,
    /// The data directory entry of the relocation table.
    base_relocation_table: Option<ImageDataDirectory>,
    /// Translator between offsets and RVAs.
    translator: AddressTranslator,
    /// Reference storage.
    reloc_region: BufferRegion,
    reloc_block_offsets: Vec<OffsetT>,
    abs32_locations: VecDeque<OffsetT>,
    rel32_locations: VecDeque<OffsetT>,
    /// Initialization states of reference storage, used for lazy
    /// initialization.
    has_parsed_relocs: bool,
    has_parsed_abs32: bool,
    has_parsed_rel32: bool,
    traits: PhantomData<T>,
}

impl<'a, T: Win32Traits> DisassemblerWin32<'a, T> {
    /// `DisassemblerWin32()`: the base class has 2 equivalence iterations.
    pub fn new() -> Self {
        DisassemblerWin32 {
            base: DisassemblerBase::new(2),
            sections: Vec::new(),
            image_base: 0,
            base_relocation_table: None,
            translator: AddressTranslator::new(),
            reloc_region: BufferRegion {
                offset: INVALID_OFFSET as usize,
                size: 0,
            },
            reloc_block_offsets: Vec::new(),
            abs32_locations: VecDeque::new(),
            rel32_locations: VecDeque::new(),
            has_parsed_relocs: false,
            has_parsed_abs32: false,
            has_parsed_rel32: false,
            traits: PhantomData,
        }
    }

    /// `image()`.
    pub fn image(&self) -> ConstBufferView<'a> {
        self.base.image()
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.base.size()
    }

    /// `QuickDetect(image)`: quick checks whether `image` *may* point to the
    /// start of an executable.
    pub fn quick_detect(image: ConstBufferView<'_>) -> bool {
        read_win32_header(&image).is_some()
    }

    /// `GetExeType()`.
    pub fn exe_type(&self) -> ExecutableType {
        T::EXE_TYPE
    }

    /// `GetExeTypeString()`.
    pub fn exe_type_string(&self) -> String {
        T::EXE_TYPE_STRING.to_string()
    }

    /// The reference types of `MakeReferenceGroups()`, in order: the width,
    /// the type tag and the pool tag of each. The factories are not included.
    pub fn reference_type_traits(&self) -> [ReferenceTypeTraits; TYPE_COUNT] {
        [
            ReferenceTypeTraits::new(
                2,
                TypeTag::new(ReferenceType::Reloc as u8),
                PoolTag::new(ReferenceType::Reloc as u8),
            ),
            ReferenceTypeTraits::new(
                T::VA_WIDTH,
                TypeTag::new(ReferenceType::Abs32 as u8),
                PoolTag::new(ReferenceType::Abs32 as u8),
            ),
            ReferenceTypeTraits::new(
                4,
                TypeTag::new(ReferenceType::Rel32 as u8),
                PoolTag::new(ReferenceType::Rel32 as u8),
            ),
        ]
    }

    /// `Parse(image)`: sets the image and parses its headers.
    pub fn parse(&mut self, image: ConstBufferView<'a>) -> bool {
        self.base.set_image(image);
        self.parse_header()
    }

    /// `ParseHeader()`: parses the file header. Returns true iff successful.
    fn parse_header(&mut self) -> bool {
        let image = self.image();
        let Some(pe_pos) = read_win32_header(&image) else {
            return false;
        };

        // The file header follows the PE magic.
        let coff_pos = pe_pos;
        if !image.covers(&region(coff_pos, FILE_HEADER_SIZE)) {
            return false;
        }
        let Some(size_of_optional_header) = read_value::<u16>(
            &image,
            coff_pos + offset_of!(ImageFileHeader, size_of_optional_header),
        ) else {
            return false;
        };
        let Some(number_of_sections) = read_value::<u16>(
            &image,
            coff_pos + offset_of!(ImageFileHeader, number_of_sections),
        ) else {
            return false;
        };
        let size_of_optional_header = size_of_optional_header as usize;
        let data_dir_base = T::data_directory_offset();
        if size_of_optional_header < data_dir_base {
            return false;
        }

        // The optional header follows the file header.
        let optional_pos = coff_pos + FILE_HEADER_SIZE;
        let optional_size = T::optional_header_size();
        if !image.covers(&region(optional_pos, optional_size)) {
            return false;
        }
        let Some(magic) = read_value::<u16>(
            &image,
            optional_pos + offset_of!(ImageOptionalHeader, magic),
        ) else {
            return false;
        };
        if magic != T::MAGIC {
            return false;
        }

        // Check `number_of_rva_and_sizes`.
        let data_dir_size = size_of_optional_header - data_dir_base;
        let num_data_dir = data_dir_size / DATA_DIRECTORY_SIZE;
        let Some(number_of_rva_and_sizes) =
            read_value::<u32>(&image, optional_pos + T::number_of_rva_and_sizes_offset())
        else {
            return false;
        };
        if num_data_dir != number_of_rva_and_sizes as usize
            || num_data_dir * DATA_DIRECTORY_SIZE != data_dir_size
            || num_data_dir > IMAGE_NUMBER_OF_DIRECTORY_ENTRIES
        {
            return false;
        }
        if num_data_dir <= INDEX_OF_BASE_RELOCATION_TABLE {
            return false;
        }
        let dir_pos =
            optional_pos + data_dir_base + INDEX_OF_BASE_RELOCATION_TABLE * DATA_DIRECTORY_SIZE;
        let (Some(relocs_rva), Some(relocs_size)) = (
            read_value::<u32>(&image, dir_pos),
            read_value::<u32>(&image, dir_pos + 4),
        ) else {
            return false;
        };
        self.base_relocation_table = Some(ImageDataDirectory {
            virtual_address: relocs_rva,
            size: relocs_size,
        });
        let Some(image_base) = T::read_image_base(&image, optional_pos) else {
            return false;
        };
        self.image_base = image_base;

        // `size_of_image` is the size of the image when loaded into memory, and
        // not the actual size on disk.
        let Some(rva_bound) = read_value::<u32>(&image, optional_pos + T::size_of_image_offset())
        else {
            return false;
        };
        if rva_bound >= RVA_BOUND {
            return false;
        }

        // An exclusive upper bound of all offsets used in the image. This gets
        // updated as sections get visited. The sections follow the end of the
        // optional header structure.
        let mut offset_bound = optional_pos + optional_size;

        // Extract `sections`.
        let section_count = number_of_sections as usize;
        if section_count == 0 {
            return false;
        }
        let sections_pos = optional_pos + optional_size;
        let Some(sections_size) = section_count.checked_mul(SECTION_HEADER_SIZE) else {
            return false;
        };
        if !image.covers(&region(sections_pos, sections_size)) {
            return false;
        }
        let sections: Vec<ImageSectionHeader> = (0..section_count)
            .filter_map(|i| read_section_header(&image, sections_pos + i * SECTION_HEADER_SIZE))
            .collect();
        if sections.len() != section_count {
            return false;
        }
        self.sections = sections;

        // Prepare `units` for offset-RVA translation.
        let mut units = Vec::with_capacity(self.sections.len());
        // Visit each section, validate, and add address translation data to
        // `units`.
        let mut has_text_section = false;
        for section in &self.sections {
            // Apply strict checks on section bounds.
            let raw_region = region(
                section.file_offset_of_raw_data as usize,
                section.size_of_raw_data as usize,
            );
            if !image.covers(&raw_region) {
                return false;
            }
            if !range_is_bounded(
                section.virtual_address,
                section.virtual_size,
                rva_bound as usize,
            ) {
                return false;
            }
            // Add `section` data for offset-RVA translation.
            units.push(Unit {
                offset_begin: section.file_offset_of_raw_data,
                offset_size: section.size_of_raw_data,
                rva_begin: section.virtual_address,
                rva_size: section.virtual_size,
            });
            let end_offset = raw_region.hi();
            offset_bound = offset_bound.max(end_offset);
            if is_win32_code_section(section) {
                has_text_section = true;
            }
        }
        if offset_bound > image.size() {
            return false;
        }
        if !has_text_section {
            return false;
        }

        // Initialize `translator` for offset-RVA translations. Any inconsistency
        // (e.g., 2 offsets correspond to the same RVA) would invalidate the PE
        // file.
        if self.translator.initialize(units)
            != components_zucchini_s1::address_translator::Status::Success
        {
            return false;
        }

        // Resize `image` to include only contents claimed by sections. Note
        // that this may miss digital signatures at end of PE files, but for
        // patching this is of minor concern.
        self.base.shrink_image(offset_bound);
        true
    }

    /// `ParseAndStoreRelocBlocks()`: parses the reloc blocks once. Returns true
    /// if they are available.
    fn parse_and_store_reloc_blocks(&mut self) -> bool {
        if self.has_parsed_relocs {
            return self.reloc_region.lo() != INVALID_OFFSET as usize;
        }
        self.has_parsed_relocs = true;
        let Some(table) = self.base_relocation_table else {
            return false;
        };
        let relocs_offset = self.translator.rva_to_offset(table.virtual_address);
        let relocs_size = table.size as usize;
        let temp_reloc_region = region(relocs_offset as usize, relocs_size);

        // Reject bogus relocs. It's possible to have no reloc, so this is
        // non-fatal.
        let image = self.image();
        if relocs_offset == INVALID_OFFSET || !image.covers(&temp_reloc_region) {
            return false;
        }

        // Precompute offsets of all reloc blocks.
        if !RelocRvaReaderWin32::find_reloc_blocks(
            image,
            temp_reloc_region,
            &mut self.reloc_block_offsets,
        ) {
            return false;
        }

        // Reassign `reloc_region` only on success.
        self.reloc_region = temp_reloc_region;
        true
    }

    /// `ParseAndStoreAbs32()`: parses the abs32 references once. Returns true
    /// if they are available.
    fn parse_and_store_abs32(&mut self) -> bool {
        if self.has_parsed_abs32 {
            return true;
        }
        self.has_parsed_abs32 = true;

        // Read reloc targets as preliminary abs32 locations.
        let Ok(size) = OffsetT::try_from(self.size()) else {
            return false;
        };
        let targets: Vec<OffsetT> = {
            let mut relocs = self.make_read_relocs(0, size);
            let mut targets = Vec::new();
            while let Some(reference) = relocs.get_next() {
                targets.push(reference.target);
            }
            targets
        };
        self.abs32_locations.extend(targets);
        self.abs32_locations.make_contiguous().sort_unstable();

        // Abs32 references must have targets translatable to offsets. Remove
        // those that are unable to do so.
        let image = self.image();
        let addr = AbsoluteAddress::new(T::BITNESS, self.image_base);
        let _num_untranslatable =
            remove_untranslatable_abs32(image, addr, &self.translator, &mut self.abs32_locations);

        // Abs32 reference bodies must not overlap. If found, simply remove them.
        let _num_overlapping =
            remove_overlapping_abs32_locations(T::VA_WIDTH, &mut self.abs32_locations);
        true
    }

    /// `ParseAndStoreRel32()`: parses the rel32 references once. Returns true
    /// if they are available.
    fn parse_and_store_rel32(&mut self) -> bool {
        if self.has_parsed_rel32 {
            return true;
        }
        self.has_parsed_rel32 = true;
        self.parse_and_store_abs32();

        let image = self.image();
        let translator = &self.translator;
        let abs32_locations = &self.abs32_locations;
        let rel32_locations = &mut self.rel32_locations;
        let target_rva_checker = RvaToOffsetCache::new(translator);
        for section in &self.sections {
            if !is_win32_code_section(section) {
                continue;
            }
            let start_rva: RvaT = section.virtual_address;
            let end_rva: RvaT = start_rva.wrapping_add(section.virtual_size);

            // `virtual_size < size_of_raw_data` is possible. In this case,
            // disassembly should not proceed beyond `virtual_size`, so rel32
            // location RVAs remain translatable to file offsets.
            let size_to_use = section.virtual_size.min(section.size_of_raw_data);
            let section_region = region(
                section.file_offset_of_raw_data as usize,
                size_to_use as usize,
            );
            if !image.covers(&section_region) {
                return false;
            }

            let mut gap_finder =
                Abs32GapFinder::new(image, section_region, abs32_locations, T::VA_WIDTH as usize);
            let mut rel_finder = T::make_rel_finder(image, translator);
            // Iterate over gaps between abs32 references, to avoid collision.
            while gap_finder.find_next() {
                rel_finder.set_region(gap_finder.gap());
                // Heuristically detect rel32 references, store if valid.
                while rel_finder.find_next() {
                    let rel32 = *rel_finder.get_rel32();
                    if target_rva_checker.is_valid(rel32.target_rva)
                        && (rel32.can_point_outside_section
                            || (start_rva <= rel32.target_rva && rel32.target_rva < end_rva))
                    {
                        rel_finder.accept();
                        rel32_locations.push_back(rel32.location);
                    }
                }
            }
        }
        self.rel32_locations.make_contiguous().sort_unstable();
        true
    }

    /// `MakeReadRelocs(lo, hi)`: a reader of the reloc references in
    /// `[lo, hi)`. An empty reader if the reloc table cannot be parsed.
    pub fn make_read_relocs(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        if !self.parse_and_store_reloc_blocks() {
            return Box::new(EmptyReferenceReader);
        }
        let image = self.image();
        let va_width = T::VA_WIDTH as usize;
        if image.size() < va_width {
            return Box::new(EmptyReferenceReader);
        }
        let Ok(offset_bound) = OffsetT::try_from(image.size() - va_width + 1) else {
            return Box::new(EmptyReferenceReader);
        };
        let reloc_rva_reader =
            RelocRvaReaderWin32::new(image, self.reloc_region, &self.reloc_block_offsets, lo, hi);
        Box::new(RelocReaderWin32::new(
            reloc_rva_reader,
            T::RELOC_TYPE,
            offset_bound,
            &self.translator,
        ))
    }

    /// `MakeReadAbs32(lo, hi)`: a reader of the abs32 references in `[lo, hi)`.
    pub fn make_read_abs32(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.parse_and_store_abs32();
        let image = self.image();
        let addr = AbsoluteAddress::new(T::BITNESS, self.image_base);
        let abs_rva_extractor =
            Abs32RvaExtractorWin32::new(image, addr, &self.abs32_locations, lo, hi);
        Box::new(Abs32ReaderWin32::new(abs_rva_extractor, &self.translator))
    }

    /// `MakeReadRel32(lo, hi)`: a reader of the rel32 references in `[lo, hi)`.
    pub fn make_read_rel32(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.parse_and_store_rel32();
        Box::new(Rel32ReaderX86::new(
            self.image(),
            lo,
            hi,
            &self.rel32_locations,
            &self.translator,
        ))
    }

    /// `MakeWriteRelocs(image)`: a writer of the reloc references to `image`.
    pub fn make_write_relocs<'b>(
        &'b mut self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        if !self.parse_and_store_reloc_blocks() {
            return Box::new(EmptyReferenceWriter);
        }
        let this: &'b Self = self;
        Box::new(RelocWriterWin32::new(
            T::RELOC_TYPE,
            image,
            this.reloc_region,
            &this.reloc_block_offsets,
            &this.translator,
        ))
    }

    /// `MakeWriteAbs32(image)`: a writer of the abs32 references to `image`.
    pub fn make_write_abs32<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        let addr = AbsoluteAddress::new(T::BITNESS, self.image_base);
        Box::new(Abs32WriterWin32::new(image, addr, &self.translator))
    }

    /// `MakeWriteRel32(image)`: a writer of the rel32 references to `image`.
    pub fn make_write_rel32<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        Box::new(Rel32WriterX86::new(image, &self.translator))
    }
}

impl<T: Win32Traits> Default for DisassemblerWin32<'_, T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Reads a `pe::ImageSectionHeader` at `pos`, or `None` if it does not fit.
fn read_section_header(image: &ConstBufferView<'_>, pos: usize) -> Option<ImageSectionHeader> {
    let at = |field: usize| pos.checked_add(field);
    let name_pos = at(offset_of!(ImageSectionHeader, name))?;
    let mut name = [0u8; 8];
    for (i, byte) in name.iter_mut().enumerate() {
        *byte = read_value::<u8>(image, name_pos + i)?;
    }
    Some(ImageSectionHeader {
        name,
        virtual_size: read_value(image, at(offset_of!(ImageSectionHeader, virtual_size))?)?,
        virtual_address: read_value(image, at(offset_of!(ImageSectionHeader, virtual_address))?)?,
        size_of_raw_data: read_value(image, at(offset_of!(ImageSectionHeader, size_of_raw_data))?)?,
        file_offset_of_raw_data: read_value(
            image,
            at(offset_of!(ImageSectionHeader, file_offset_of_raw_data))?,
        )?,
        pointer_to_relocations: read_value(
            image,
            at(offset_of!(ImageSectionHeader, pointer_to_relocations))?,
        )?,
        pointer_to_line_numbers: read_value(
            image,
            at(offset_of!(ImageSectionHeader, pointer_to_line_numbers))?,
        )?,
        number_of_relocations: read_value(
            image,
            at(offset_of!(ImageSectionHeader, number_of_relocations))?,
        )?,
        number_of_line_numbers: read_value(
            image,
            at(offset_of!(ImageSectionHeader, number_of_line_numbers))?,
        )?,
        characteristics: read_value(image, at(offset_of!(ImageSectionHeader, characteristics))?)?,
    })
}
