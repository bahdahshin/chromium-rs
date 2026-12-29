// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/disassembler_elf.{h,cc}`: the ELF executables
//! of Linux and Android, for x86, x64, ARM (AArch32) and AArch64.
//!
//! The C++ class templates over `Elf32IntelTraits` and the other traits are
//! [`ElfTraits`] here. The C++ base class `DisassemblerElf` is [`ElfCore`],
//! and the architecture subclasses hold it: [`DisassemblerElfIntel`] for x86 and
//! x64, [`DisassemblerElfArm`] for ARM and AArch64. The C++ virtual functions
//! `ParseExecSection()` and `PostProcessRel32()` are methods of the subclass.
//!
//! The ELF header, the program headers and the section headers are read into
//! plain values, as the C++ reads them through pointers into the image.
//!
//! The C++ `Disassembler` subclasses are not implemented as the
//! [`Disassembler`](chrome_installer_s2::disassembler::Disassembler) trait, for
//! the reason given in [`crate::disassembler_win32`]: `MakeReferenceGroups()`
//! cannot be ported with the `ReferenceGroup` of that crate. The methods here
//! take `&mut self` and return readers and writers that borrow the disassembler.

use std::collections::VecDeque;
use std::mem::{offset_of, size_of};

use chrome_installer_s2::disassembler::{DisassemblerBase, EmptyReferenceReader};
use components_optimization_guide_s11::type_elf::{
    Elf32Ehdr, Elf32Phdr, Elf32Rel, Elf32Rela, Elf32Shdr, Elf64Ehdr, Elf64Phdr, Elf64Rel,
    Elf64Rela, Elf64Shdr, EI_CLASS, EI_DATA, EI_VERSION, ET_DYN, ET_EXEC, SHF_EXECINSTR, SHF_TLS,
    SHT_NOBITS, SHT_PROGBITS, SHT_REL, SHT_RELA,
};
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{
    Bitness, ExecutableType, OffsetT, ReferenceMixer, ReferenceReader, ReferenceWriter,
    INVALID_OFFSET,
};
use components_zucchini_s1::address_translator::{
    AddressTranslator, RvaT, RvaToOffsetCache, Status, Unit,
};
use components_zucchini_s3::abs32_utils::{
    remove_overlapping_abs32_locations, remove_untranslatable_abs32, Abs32ReaderWin32,
    Abs32RvaExtractorWin32, Abs32WriterWin32, AbsoluteAddress,
};
use components_zucchini_s3::arm_utils::{
    AArch32AddrType, AArch64AddrType, ArmAddrTraits, ArmAddrType,
};
use components_zucchini_s3::rel32_finder::{
    Abs32GapFinder, Rel32ArmResult, Rel32Finder, Rel32FinderAArch32, Rel32FinderAArch64,
    Rel32FinderX64, Rel32FinderX86, Rel32IntelResult,
};
use components_zucchini_s3::rel32_utils::{
    Rel32MixerArm, Rel32ReaderArm, Rel32ReaderX86, Rel32WriterArm, Rel32WriterX86,
};

use crate::disassembler_win32::{read_value, region};
use crate::reloc_elf::{RelocReaderElf, RelocWriterElf, SectionDimensionsElf};

#[cfg(test)]
mod tests;

/// `kElfImageBase`: the image base of ELF files, which is 0.
const ELF_IMAGE_BASE: u64 = 0;

/// `kSizeBound`: the bound of section addresses and sizes.
const SIZE_BOUND: usize = 0x7FFF_0000;

/// `kAArch32BitCondAlwaysDensityThreshold`.
const AARCH32_BIT_COND_ALWAYS_DENSITY_THRESHOLD: f64 = 0.4;

/// `SectionJudgement`: what a section may be used for.
const SECTION_BIT_SAFE: i32 = 1 << 0;
const SECTION_BIT_USEFUL_FOR_ADDRESS_TRANSLATOR: i32 = 1 << 1;
const SECTION_BIT_USEFUL_FOR_OFFSET_BOUND: i32 = 1 << 2;
const SECTION_BIT_MAYBE_USEFUL_FOR_POINTERS: i32 = 1 << 3;
const SECTION_IS_MALFORMED: i32 = 0;
const SECTION_IS_USELESS: i32 = SECTION_BIT_SAFE;

/// The fields of an ELF file header (`Elf32_Ehdr` and `Elf64_Ehdr`), with
/// offsets and counts widened to 64 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElfHeader {
    pub e_ident: [u8; 16],
    pub e_type: u16,
    pub e_machine: u16,
    pub e_version: u32,
    pub e_phoff: u64,
    pub e_shoff: u64,
    pub e_shentsize: u16,
    pub e_phnum: u16,
    pub e_shnum: u16,
    pub e_shstrndx: u16,
}

/// The fields of a program header that the parser uses, `p_offset` and
/// `p_filesz`, widened to 64 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElfSegment {
    pub p_offset: u64,
    pub p_filesz: u64,
}

/// The fields of a section header that the parser uses, as a trait so that
/// the 32-bit and 64-bit headers share the code. The values are widened to 64
/// bits.
pub trait ElfShdr: Copy {
    fn sh_type(&self) -> u32;
    fn sh_flags(&self) -> u64;
    fn sh_addr(&self) -> u64;
    fn sh_offset(&self) -> u64;
    fn sh_size(&self) -> u64;
    fn sh_entsize(&self) -> u64;
    /// `SectionDimensionsElf(section)`: `None` if a field does not fit.
    fn section_dimensions(&self) -> Option<SectionDimensionsElf>;
}

impl ElfShdr for Elf32Shdr {
    fn sh_type(&self) -> u32 {
        self.sh_type
    }
    fn sh_flags(&self) -> u64 {
        u64::from(self.sh_flags)
    }
    fn sh_addr(&self) -> u64 {
        u64::from(self.sh_addr)
    }
    fn sh_offset(&self) -> u64 {
        u64::from(self.sh_offset)
    }
    fn sh_size(&self) -> u64 {
        u64::from(self.sh_size)
    }
    fn sh_entsize(&self) -> u64 {
        u64::from(self.sh_entsize)
    }
    fn section_dimensions(&self) -> Option<SectionDimensionsElf> {
        SectionDimensionsElf::from_elf32_shdr(self)
    }
}

impl ElfShdr for Elf64Shdr {
    fn sh_type(&self) -> u32 {
        self.sh_type
    }
    fn sh_flags(&self) -> u64 {
        self.sh_flags
    }
    fn sh_addr(&self) -> u64 {
        self.sh_addr
    }
    fn sh_offset(&self) -> u64 {
        self.sh_offset
    }
    fn sh_size(&self) -> u64 {
        self.sh_size
    }
    fn sh_entsize(&self) -> u64 {
        self.sh_entsize
    }
    fn section_dimensions(&self) -> Option<SectionDimensionsElf> {
        SectionDimensionsElf::from_elf64_shdr(self)
    }
}

/// The traits of an ELF architecture: `Elf32Traits`, `Elf64Traits` and the
/// architecture traits of the C++ (`Elf32IntelTraits` and so on).
pub trait ElfTraits {
    /// `Elf_Shdr`.
    type Shdr: ElfShdr;

    /// `kBitness`.
    const BITNESS: Bitness;
    /// `kIdentificationClass`: `ELFCLASS32` or `ELFCLASS64`.
    const IDENTIFICATION_CLASS: u8;
    /// `kMachineValue`: the value of `e_machine`.
    const MACHINE: u16;
    /// `kRelType`: the relocation type to look for.
    const REL_TYPE: u32;
    /// `kVAWidth`: the width of an absolute address.
    const VA_WIDTH: u32;
    /// `kExeType`.
    const EXE_TYPE: ExecutableType;
    /// `kExeTypeString`.
    const EXE_TYPE_STRING: &'static str;
    /// `sizeof(Elf_Rel)`.
    const REL_SIZE: usize;
    /// `sizeof(Elf_Rela)`.
    const RELA_SIZE: usize;
    /// `sizeof(Elf_Shdr)`.
    const SHDR_SIZE: usize;
    /// `sizeof(Elf_Ehdr)`.
    const EHDR_SIZE: usize;
    /// `sizeof(Elf_Phdr)`.
    const PHDR_SIZE: usize;

    /// Reads the ELF file header at the start of `image`.
    fn read_ehdr(image: &ConstBufferView<'_>) -> Option<ElfHeader>;
    /// Reads the program header at `pos`.
    fn read_phdr(image: &ConstBufferView<'_>, pos: usize) -> Option<ElfSegment>;
    /// Reads the section header at `pos`.
    fn read_shdr(image: &ConstBufferView<'_>, pos: usize) -> Option<Self::Shdr>;

    /// `supported_architecture()`: the `e_machine` that this handles.
    fn supported_architecture() -> u16 {
        Self::MACHINE
    }
    /// `supported_relocation_type()`: the relocation type to look for.
    fn supported_relocation_type() -> u32 {
        Self::REL_TYPE
    }
}

/// Reads the ELF file header of a 32-bit file.
fn read_ehdr32(image: &ConstBufferView<'_>) -> Option<ElfHeader> {
    if !image.covers(&region(0, size_of::<Elf32Ehdr>())) {
        return None;
    }
    let mut e_ident = [0u8; 16];
    e_ident.copy_from_slice(image.as_span().get(0..16)?);
    Some(ElfHeader {
        e_ident,
        e_type: read_value(image, offset_of!(Elf32Ehdr, e_type))?,
        e_machine: read_value(image, offset_of!(Elf32Ehdr, e_machine))?,
        e_version: read_value(image, offset_of!(Elf32Ehdr, e_version))?,
        e_phoff: u64::from(read_value::<u32>(image, offset_of!(Elf32Ehdr, e_phoff))?),
        e_shoff: u64::from(read_value::<u32>(image, offset_of!(Elf32Ehdr, e_shoff))?),
        e_shentsize: read_value(image, offset_of!(Elf32Ehdr, e_shentsize))?,
        e_phnum: read_value(image, offset_of!(Elf32Ehdr, e_phnum))?,
        e_shnum: read_value(image, offset_of!(Elf32Ehdr, e_shnum))?,
        e_shstrndx: read_value(image, offset_of!(Elf32Ehdr, e_shstrndx))?,
    })
}

/// Reads the ELF file header of a 64-bit file.
fn read_ehdr64(image: &ConstBufferView<'_>) -> Option<ElfHeader> {
    if !image.covers(&region(0, size_of::<Elf64Ehdr>())) {
        return None;
    }
    let mut e_ident = [0u8; 16];
    e_ident.copy_from_slice(image.as_span().get(0..16)?);
    Some(ElfHeader {
        e_ident,
        e_type: read_value(image, offset_of!(Elf64Ehdr, e_type))?,
        e_machine: read_value(image, offset_of!(Elf64Ehdr, e_machine))?,
        e_version: read_value(image, offset_of!(Elf64Ehdr, e_version))?,
        e_phoff: read_value(image, offset_of!(Elf64Ehdr, e_phoff))?,
        e_shoff: read_value(image, offset_of!(Elf64Ehdr, e_shoff))?,
        e_shentsize: read_value(image, offset_of!(Elf64Ehdr, e_shentsize))?,
        e_phnum: read_value(image, offset_of!(Elf64Ehdr, e_phnum))?,
        e_shnum: read_value(image, offset_of!(Elf64Ehdr, e_shnum))?,
        e_shstrndx: read_value(image, offset_of!(Elf64Ehdr, e_shstrndx))?,
    })
}

/// Reads the program header of a 32-bit file at `pos`.
fn read_phdr32(image: &ConstBufferView<'_>, pos: usize) -> Option<ElfSegment> {
    if !image.covers(&region(pos, size_of::<Elf32Phdr>())) {
        return None;
    }
    Some(ElfSegment {
        p_offset: u64::from(read_value::<u32>(
            image,
            pos + offset_of!(Elf32Phdr, p_offset),
        )?),
        p_filesz: u64::from(read_value::<u32>(
            image,
            pos + offset_of!(Elf32Phdr, p_filesz),
        )?),
    })
}

/// Reads the program header of a 64-bit file at `pos`.
fn read_phdr64(image: &ConstBufferView<'_>, pos: usize) -> Option<ElfSegment> {
    if !image.covers(&region(pos, size_of::<Elf64Phdr>())) {
        return None;
    }
    Some(ElfSegment {
        p_offset: read_value(image, pos + offset_of!(Elf64Phdr, p_offset))?,
        p_filesz: read_value(image, pos + offset_of!(Elf64Phdr, p_filesz))?,
    })
}

/// Reads the section header of a 32-bit file at `pos`.
fn read_shdr32(image: &ConstBufferView<'_>, pos: usize) -> Option<Elf32Shdr> {
    if !image.covers(&region(pos, size_of::<Elf32Shdr>())) {
        return None;
    }
    let at = |field: usize| pos.checked_add(field);
    Some(Elf32Shdr {
        sh_name: read_value(image, at(offset_of!(Elf32Shdr, sh_name))?)?,
        sh_type: read_value(image, at(offset_of!(Elf32Shdr, sh_type))?)?,
        sh_flags: read_value(image, at(offset_of!(Elf32Shdr, sh_flags))?)?,
        sh_addr: read_value(image, at(offset_of!(Elf32Shdr, sh_addr))?)?,
        sh_offset: read_value(image, at(offset_of!(Elf32Shdr, sh_offset))?)?,
        sh_size: read_value(image, at(offset_of!(Elf32Shdr, sh_size))?)?,
        sh_link: read_value(image, at(offset_of!(Elf32Shdr, sh_link))?)?,
        sh_info: read_value(image, at(offset_of!(Elf32Shdr, sh_info))?)?,
        sh_addralign: read_value(image, at(offset_of!(Elf32Shdr, sh_addralign))?)?,
        sh_entsize: read_value(image, at(offset_of!(Elf32Shdr, sh_entsize))?)?,
    })
}

/// Reads the section header of a 64-bit file at `pos`.
fn read_shdr64(image: &ConstBufferView<'_>, pos: usize) -> Option<Elf64Shdr> {
    if !image.covers(&region(pos, size_of::<Elf64Shdr>())) {
        return None;
    }
    let at = |field: usize| pos.checked_add(field);
    Some(Elf64Shdr {
        sh_name: read_value(image, at(offset_of!(Elf64Shdr, sh_name))?)?,
        sh_type: read_value(image, at(offset_of!(Elf64Shdr, sh_type))?)?,
        sh_flags: read_value(image, at(offset_of!(Elf64Shdr, sh_flags))?)?,
        sh_addr: read_value(image, at(offset_of!(Elf64Shdr, sh_addr))?)?,
        sh_offset: read_value(image, at(offset_of!(Elf64Shdr, sh_offset))?)?,
        sh_size: read_value(image, at(offset_of!(Elf64Shdr, sh_size))?)?,
        sh_link: read_value(image, at(offset_of!(Elf64Shdr, sh_link))?)?,
        sh_info: read_value(image, at(offset_of!(Elf64Shdr, sh_info))?)?,
        sh_addralign: read_value(image, at(offset_of!(Elf64Shdr, sh_addralign))?)?,
        sh_entsize: read_value(image, at(offset_of!(Elf64Shdr, sh_entsize))?)?,
    })
}

/// `Elf32Traits`, with the fields that the 32-bit architectures share.
macro_rules! elf32_common {
    () => {
        type Shdr = Elf32Shdr;
        const BITNESS: Bitness = Bitness::Bit32;
        const IDENTIFICATION_CLASS: u8 = 1;
        const REL_SIZE: usize = size_of::<Elf32Rel>();
        const RELA_SIZE: usize = size_of::<Elf32Rela>();
        const SHDR_SIZE: usize = size_of::<Elf32Shdr>();
        const EHDR_SIZE: usize = size_of::<Elf32Ehdr>();
        const PHDR_SIZE: usize = size_of::<Elf32Phdr>();
        fn read_ehdr(image: &ConstBufferView<'_>) -> Option<ElfHeader> {
            read_ehdr32(image)
        }
        fn read_phdr(image: &ConstBufferView<'_>, pos: usize) -> Option<ElfSegment> {
            read_phdr32(image, pos)
        }
        fn read_shdr(image: &ConstBufferView<'_>, pos: usize) -> Option<Elf32Shdr> {
            read_shdr32(image, pos)
        }
    };
}

/// `Elf64Traits`, with the fields that the 64-bit architectures share.
macro_rules! elf64_common {
    () => {
        type Shdr = Elf64Shdr;
        const BITNESS: Bitness = Bitness::Bit64;
        const IDENTIFICATION_CLASS: u8 = 2;
        const REL_SIZE: usize = size_of::<Elf64Rel>();
        const RELA_SIZE: usize = size_of::<Elf64Rela>();
        const SHDR_SIZE: usize = size_of::<Elf64Shdr>();
        const EHDR_SIZE: usize = size_of::<Elf64Ehdr>();
        const PHDR_SIZE: usize = size_of::<Elf64Phdr>();
        fn read_ehdr(image: &ConstBufferView<'_>) -> Option<ElfHeader> {
            read_ehdr64(image)
        }
        fn read_phdr(image: &ConstBufferView<'_>, pos: usize) -> Option<ElfSegment> {
            read_phdr64(image, pos)
        }
        fn read_shdr(image: &ConstBufferView<'_>, pos: usize) -> Option<Elf64Shdr> {
            read_shdr64(image, pos)
        }
    };
}

/// The traits of x86 and x64: the rel32 finder of each.
pub trait ElfIntelTraits: ElfTraits {
    /// The rel32 finder, `Traits::Rel32FinderUse`.
    type RelFinder<'a>: Rel32Finder<'a, Rel32 = Rel32IntelResult>;

    /// `Rel32FinderUse(image, translator)`.
    fn make_intel_rel32_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
    ) -> Self::RelFinder<'a>;
}

/// `Elf32IntelTraits`.
pub struct Elf32IntelTraits;

impl ElfIntelTraits for Elf32IntelTraits {
    type RelFinder<'a> = Rel32FinderX86<'a>;

    fn make_intel_rel32_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
    ) -> Rel32FinderX86<'a> {
        Rel32FinderX86::new(image, translator)
    }
}

impl ElfTraits for Elf32IntelTraits {
    elf32_common!();
    const MACHINE: u16 = 3; // EM_386.
    const REL_TYPE: u32 = 8; // R_386_RELATIVE.
    const VA_WIDTH: u32 = 4;
    const EXE_TYPE: ExecutableType = ExecutableType::ElfX86;
    const EXE_TYPE_STRING: &'static str = "ELF x86";
}

/// `ElfAArch32Traits`.
pub struct ElfAArch32Traits;

impl ElfTraits for ElfAArch32Traits {
    elf32_common!();
    const MACHINE: u16 = 40; // EM_ARM.
    const REL_TYPE: u32 = 23; // R_ARM_RELATIVE.
    const VA_WIDTH: u32 = 4;
    const EXE_TYPE: ExecutableType = ExecutableType::ElfAArch32;
    const EXE_TYPE_STRING: &'static str = "ELF ARM";
}

/// `Elf64IntelTraits`.
pub struct Elf64IntelTraits;

impl ElfIntelTraits for Elf64IntelTraits {
    type RelFinder<'a> = Rel32FinderX64<'a>;

    fn make_intel_rel32_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
    ) -> Rel32FinderX64<'a> {
        Rel32FinderX64::new(image, translator)
    }
}

impl ElfTraits for Elf64IntelTraits {
    elf64_common!();
    const MACHINE: u16 = 62; // EM_X86_64.
    const REL_TYPE: u32 = 8; // R_X86_64_RELATIVE.
    const VA_WIDTH: u32 = 8;
    const EXE_TYPE: ExecutableType = ExecutableType::ElfX64;
    const EXE_TYPE_STRING: &'static str = "ELF x64";
}

/// `ElfAArch64Traits`.
pub struct ElfAArch64Traits;

impl ElfTraits for ElfAArch64Traits {
    elf64_common!();
    const MACHINE: u16 = 183; // EM_AARCH64.
    const REL_TYPE: u32 = 0x403; // R_AARCH64_RELATIVE.
    const VA_WIDTH: u32 = 8;
    const EXE_TYPE: ExecutableType = ExecutableType::ElfAArch64;
    const EXE_TYPE_STRING: &'static str = "ELF ARM64";
}

/// The architecture traits of ARM (AArch32 and AArch64): the rel32 address
/// types and the rel32 finder of each.
pub trait ElfArmTraits: ElfTraits {
    /// The number of rel32 address types, `kNumAddrType` of the translator.
    const NUM_ADDR_TYPE: usize;
    /// The rel32 address type.
    type AddrType: ArmAddrType;
    /// The rel32 finder, `Traits::Rel32FinderUse`.
    type Finder<'a>: Rel32Finder<'a, Rel32 = Rel32ArmResult<Self::AddrType>>;

    /// `MakeRel32Finder(section)`.
    fn make_rel32_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
        section: &Self::Shdr,
    ) -> Self::Finder<'a>;
}

impl ElfArmTraits for ElfAArch32Traits {
    const NUM_ADDR_TYPE: usize = 5;
    type AddrType = AArch32AddrType;
    type Finder<'a> = Rel32FinderAArch32<'a>;

    fn make_rel32_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
        section: &Elf32Shdr,
    ) -> Rel32FinderAArch32<'a> {
        let is_thumb2 = is_exec_section_thumb2(&image, section);
        Rel32FinderAArch32::new(image, translator, is_thumb2)
    }
}

impl ElfArmTraits for ElfAArch64Traits {
    const NUM_ADDR_TYPE: usize = 3;
    type AddrType = AArch64AddrType;
    type Finder<'a> = Rel32FinderAArch64<'a>;

    fn make_rel32_finder<'a>(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
        _section: &Elf64Shdr,
    ) -> Rel32FinderAArch64<'a> {
        Rel32FinderAArch64::new(image, translator)
    }
}

/// `IsExecSectionThumb2(section)`: under the naive assumption that an
/// executable section is entirely ARM mode or THUMB2 mode, a heuristic that
/// tells the two apart. Returns true if the section is THUMB2 mode.
fn is_exec_section_thumb2<S: ElfShdr>(image: &ConstBufferView<'_>, section: &S) -> bool {
    if !section.sh_addr().is_multiple_of(4) || !section.sh_size().is_multiple_of(4) {
        return true;
    }
    let (Ok(offset), Ok(size)) = (
        usize::try_from(section.sh_offset()),
        usize::try_from(section.sh_size()),
    ) else {
        return true;
    };
    let Some(bytes) = image
        .as_span()
        .get(offset..)
        .and_then(|rest| rest.get(..size))
    else {
        return true;
    };
    let mut num = 0usize;
    let mut den = 0usize;
    for chunk in bytes.chunks_exact(4) {
        // Only the top byte of each 4-byte word is looked at.
        if chunk[3] & 0xF0 == 0xE0 {
            num += 1;
        }
        den += 1;
    }
    (num as f64) < (den as f64) * AARCH32_BIT_COND_ALWAYS_DENSITY_THRESHOLD
}

/// `JudgeSection<Traits>(image_size, section)`: what the section may be used
/// for. Returns `SECTION_IS_MALFORMED` for a section that is not safe.
fn judge_section<S: ElfShdr>(image_size: usize, section: &S) -> i32 {
    let (Ok(addr), Ok(offset), Ok(size)) = (
        usize::try_from(section.sh_addr()),
        usize::try_from(section.sh_offset()),
        usize::try_from(section.sh_size()),
    ) else {
        return SECTION_IS_MALFORMED;
    };
    if !(BufferRegion { offset: addr, size }).fits_in(SIZE_BOUND) {
        return SECTION_IS_MALFORMED;
    }
    let offset_bound = if section.sh_type() == SHT_NOBITS {
        SIZE_BOUND
    } else {
        image_size
    };
    if !(BufferRegion { offset, size }).fits_in(offset_bound) {
        return SECTION_IS_MALFORMED;
    }
    if size == 0 {
        return SECTION_IS_USELESS;
    }
    if addr == 0 {
        return SECTION_IS_USELESS;
    }
    if section.sh_type() == SHT_NOBITS {
        if offset == 0 {
            return SECTION_IS_USELESS;
        }
        if section.sh_flags() & u64::from(SHF_TLS) != 0 {
            return SECTION_IS_USELESS;
        }
        return SECTION_BIT_SAFE | SECTION_BIT_USEFUL_FOR_ADDRESS_TRANSLATOR;
    }
    SECTION_BIT_SAFE
        | SECTION_BIT_USEFUL_FOR_ADDRESS_TRANSLATOR
        | SECTION_BIT_USEFUL_FOR_OFFSET_BOUND
        | SECTION_BIT_MAYBE_USEFUL_FOR_POINTERS
}

/// `IsRelocSection<Traits>(section)`. The section must not be empty.
fn is_reloc_section<T: ElfTraits>(section: &T::Shdr) -> bool {
    if section.sh_type() == SHT_REL {
        return section.sh_entsize() == T::REL_SIZE as u64;
    }
    if section.sh_type() == SHT_RELA {
        return section.sh_entsize() == T::RELA_SIZE as u64;
    }
    false
}

/// `IsExecSection<Traits>(section)`. The section must not be empty.
fn is_exec_section<S: ElfShdr>(section: &S) -> bool {
    section.sh_type() == SHT_PROGBITS && (section.sh_flags() & u64::from(SHF_EXECINSTR)) != 0
}

/// `IsTargetOffsetInElfSectionList(sorted_headers, offset)`: whether `offset`
/// is in one of the sections. `sorted_headers` is sorted by `sh_offset`. Uses a
/// binary search, as `AddressTranslator::OffsetToUnit()` does.
pub fn is_target_offset_in_elf_section_list<S: ElfShdr>(
    sorted_headers: &[S],
    offset: OffsetT,
) -> bool {
    let offset = u64::from(offset);
    let index = sorted_headers.partition_point(|header| header.sh_offset() <= offset);
    if index == 0 {
        return false;
    }
    let header = sorted_headers[index - 1];
    // Just check the offset without worrying about the width, since this is a
    // target.
    offset >= header.sh_offset() && offset - header.sh_offset() < header.sh_size()
}

/// `ElfQuickDetect`: the quick checks of `DisassemblerElf::QuickDetect`.
pub fn quick_detect<T: ElfTraits>(image: ConstBufferView<'_>) -> bool {
    if image.as_span().get(0..4) != Some(&[0x7F, b'E', b'L', b'F']) {
        return false;
    }
    let Some(header) = T::read_ehdr(&image) else {
        return false;
    };
    if header.e_ident[EI_CLASS] != T::IDENTIFICATION_CLASS {
        return false;
    }
    // Only ELFDATA2LSB is supported.
    if header.e_ident[EI_DATA] != 1 {
        return false;
    }
    if header.e_type != ET_EXEC && header.e_type != ET_DYN {
        return false;
    }
    if header.e_version != 1 || header.e_ident[EI_VERSION] != 1 {
        return false;
    }
    if header.e_machine != T::supported_architecture() {
        return false;
    }
    if usize::from(header.e_shentsize) != T::SHDR_SIZE {
        return false;
    }
    true
}

/// The state and the parsing of `DisassemblerElf`, which the architecture
/// subclasses hold.
pub struct ElfCore<'a, T: ElfTraits> {
    base: DisassemblerBase<'a>,
    /// Main ELF header.
    header: Option<ElfHeader>,
    /// Section header table, ordered by section id.
    sections: Vec<T::Shdr>,
    /// The bit fields that say which role each section may play.
    section_judgements: Vec<i32>,
    /// Translator between offsets and RVAs.
    translator: AddressTranslator,
    /// Guards for lazy section and reference parsing.
    has_parsed_section_headers: bool,
    has_parsed_abs32: bool,
    has_parsed_rel32: bool,
    /// Extracted relocation section dimensions data, sorted by file offsets.
    reloc_section_dims: Vec<SectionDimensionsElf>,
    /// Headers of executable sections, sorted by the file offsets of the data
    /// each header points to.
    exec_headers: Vec<T::Shdr>,
    /// Sorted file offsets of abs32 locations.
    abs32_locations: VecDeque<OffsetT>,
}

impl<'a, T: ElfTraits> ElfCore<'a, T> {
    /// `DisassemblerElf()`: the base class has 2 equivalence iterations.
    pub fn new() -> Self {
        ElfCore {
            base: DisassemblerBase::new(2),
            header: None,
            sections: Vec::new(),
            section_judgements: Vec::new(),
            translator: AddressTranslator::new(),
            has_parsed_section_headers: false,
            has_parsed_abs32: false,
            has_parsed_rel32: false,
            reloc_section_dims: Vec::new(),
            exec_headers: Vec::new(),
            abs32_locations: VecDeque::new(),
        }
    }

    /// `image()`.
    pub fn image(&self) -> ConstBufferView<'a> {
        self.base.image()
    }

    /// `translator()`.
    pub fn translator(&self) -> &AddressTranslator {
        &self.translator
    }

    /// `Parse(image)`: sets the image and parses its headers.
    pub fn parse(&mut self, image: ConstBufferView<'a>) -> bool {
        self.base.set_image(image);
        self.parse_header()
    }

    /// `ParseHeader()`: parses the ELF header and the section headers, and
    /// performs basic validation. Returns whether parsing was successful.
    fn parse_header(&mut self) -> bool {
        let image = self.image();
        let Ok(image_size) = OffsetT::try_from(image.size()) else {
            return false;
        };
        if !quick_detect::<T>(image) {
            return false;
        }
        let Some(header) = T::read_ehdr(&image) else {
            return false;
        };
        self.header = Some(header);

        // Section headers.
        let Ok(shoff) = usize::try_from(header.e_shoff) else {
            return false;
        };
        let section_count = usize::from(header.e_shnum);
        let Some(sections_size) = section_count.checked_mul(T::SHDR_SIZE) else {
            return false;
        };
        if section_count == 0 || !image.covers(&region(shoff, sections_size)) {
            return false;
        }
        let mut sections = Vec::with_capacity(section_count);
        for i in 0..section_count {
            let Some(section) = T::read_shdr(&image, shoff + i * T::SHDR_SIZE) else {
                return false;
            };
            sections.push(section);
        }
        let section_table_end = shoff + sections_size;
        self.sections = sections;

        // Program headers.
        let segment_count = usize::from(header.e_phnum);
        let phoff = usize::try_from(header.e_phoff).unwrap_or(usize::MAX);
        let segment_table_end = if segment_count == 0 {
            // An empty table ends where it starts, clamped to the image.
            phoff.min(image.size())
        } else {
            let Some(size) = segment_count.checked_mul(T::PHDR_SIZE) else {
                return false;
            };
            if !image.covers(&region(phoff, size)) {
                return false;
            }
            phoff + size
        };
        let mut segments = Vec::with_capacity(segment_count);
        for i in 0..segment_count {
            let Some(segment) = T::read_phdr(&image, phoff + i * T::PHDR_SIZE) else {
                return false;
            };
            segments.push(segment);
        }

        // Section names.
        let string_section_id = usize::from(header.e_shstrndx);
        let Some(names_section) = self.sections.get(string_section_id) else {
            return false;
        };
        let (Ok(names_offset), Ok(names_size)) = (
            usize::try_from(names_section.sh_offset()),
            usize::try_from(names_section.sh_size()),
        ) else {
            return false;
        };
        if names_size > 0 {
            if !image.covers(&region(names_offset, names_size)) {
                return false;
            }
            let last = names_offset + names_size - 1;
            if image.as_span().get(last) != Some(&0) {
                return false;
            }
        }

        let mut offset_bound = section_table_end.max(segment_table_end);
        for segment in &segments {
            let Ok(p_offset) = usize::try_from(segment.p_offset) else {
                return false;
            };
            let Ok(p_filesz) = usize::try_from(segment.p_filesz) else {
                return false;
            };
            let Some(segment_end) = p_offset.checked_add(p_filesz) else {
                return false;
            };
            let Ok(segment_end) = OffsetT::try_from(segment_end) else {
                return false;
            };
            if !image.covers(&region(p_offset, p_filesz)) {
                return false;
            }
            offset_bound = offset_bound.max(segment_end as usize);
        }

        let mut units = Vec::with_capacity(self.sections.len());
        self.section_judgements.clear();
        for section in &self.sections {
            let judgement = judge_section(image.size(), section);
            self.section_judgements.push(judgement);
            if judgement & SECTION_BIT_SAFE == 0 {
                return false;
            }
            let (Ok(sh_size), Ok(sh_offset), Ok(sh_addr)) = (
                OffsetT::try_from(section.sh_size()),
                OffsetT::try_from(section.sh_offset()),
                RvaT::try_from(section.sh_addr()),
            ) else {
                return false;
            };
            if judgement & SECTION_BIT_USEFUL_FOR_ADDRESS_TRANSLATOR != 0 {
                units.push(Unit {
                    offset_begin: sh_offset,
                    offset_size: sh_size,
                    rva_begin: sh_addr,
                    rva_size: sh_size,
                });
            }
            if judgement & SECTION_BIT_USEFUL_FOR_OFFSET_BOUND != 0 {
                let Some(section_end) = sh_offset.checked_add(sh_size) else {
                    return false;
                };
                offset_bound = offset_bound.max(section_end as usize);
            }
        }
        if self.translator.initialize(units) != Status::Success {
            return false;
        }
        if offset_bound > image_size as usize {
            return false;
        }
        self.base.shrink_image(offset_bound);
        true
    }

    /// `ParseAndStoreInterestingSectionHeaders()`: extracts the relocation
    /// sections and the executable sections, once.
    fn parse_and_store_interesting_section_headers(&mut self) {
        if self.has_parsed_section_headers {
            return;
        }
        self.has_parsed_section_headers = true;
        for (section, judgement) in self.sections.iter().zip(&self.section_judgements) {
            if judgement & SECTION_BIT_MAYBE_USEFUL_FOR_POINTERS != 0 {
                if is_reloc_section::<T>(section) {
                    // The C++ `checked_cast` stops the process when the entry
                    // size does not fit. Such a section is skipped here.
                    if let Some(dims) = section.section_dimensions() {
                        self.reloc_section_dims.push(dims);
                    }
                } else if is_exec_section(section) {
                    self.exec_headers.push(*section);
                }
            }
        }
        self.reloc_section_dims.sort_by(sort_ordering);
        SectionDimensionsElf::resolve_overlaps(&mut self.reloc_section_dims);
        self.exec_headers.sort_by_key(|header| header.sh_offset());
    }

    /// `MakeReadRelocs(lo, hi)`: a reader of the reloc references in
    /// `[lo, hi)`. An empty reader if there is no reloc section.
    pub fn make_read_relocs(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.parse_and_store_interesting_section_headers();
        if self.reloc_section_dims.is_empty() {
            return Box::new(EmptyReferenceReader);
        }
        let image = self.image();
        Box::new(RelocReaderElf::new(
            image,
            T::BITNESS,
            &self.reloc_section_dims,
            T::supported_relocation_type(),
            lo,
            hi,
            &self.translator,
        ))
    }

    /// `MakeWriteRelocs(image)`: a writer of the reloc references to `image`.
    pub fn make_write_relocs<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        Box::new(RelocWriterElf::new(image, T::BITNESS, &self.translator))
    }

    /// `ParseAndStoreAbs32()`: extracts the abs32 references, once.
    pub fn parse_and_store_abs32(&mut self) {
        if self.has_parsed_abs32 {
            return;
        }
        self.has_parsed_abs32 = true;
        self.parse_and_store_interesting_section_headers();
        let Ok(hi) = OffsetT::try_from(self.base.size()) else {
            return;
        };
        // Read reloc targets as preliminary abs32 locations.
        let targets: Vec<OffsetT> = {
            let mut relocs = self.make_read_relocs(0, hi);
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
        let addr = AbsoluteAddress::new(T::BITNESS, ELF_IMAGE_BASE);
        let _num_untranslatable =
            remove_untranslatable_abs32(image, addr, &self.translator, &mut self.abs32_locations);
        let _num_overlapping =
            remove_overlapping_abs32_locations(T::VA_WIDTH, &mut self.abs32_locations);
    }

    /// `MakeReadAbs32`, shared by the subclasses: the abs32 reader, after the
    /// lazy parse.
    fn make_read_abs32_core(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.parse_and_store_abs32();
        let image = self.image();
        let addr = AbsoluteAddress::new(T::BITNESS, ELF_IMAGE_BASE);
        let abs_rva_extractor =
            Abs32RvaExtractorWin32::new(image, addr, &self.abs32_locations, lo, hi);
        Box::new(Abs32ReaderWin32::new(abs_rva_extractor, &self.translator))
    }

    /// `MakeWriteAbs32`, shared by the subclasses.
    fn make_write_abs32_core<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        let addr = AbsoluteAddress::new(T::BITNESS, ELF_IMAGE_BASE);
        Box::new(Abs32WriterWin32::new(image, addr, &self.translator))
    }
}

impl<T: ElfTraits> Default for ElfCore<'_, T> {
    fn default() -> Self {
        Self::new()
    }
}

/// The order of `SectionDimensionsElf::SortsBefore`, as a comparison.
fn sort_ordering(a: &SectionDimensionsElf, b: &SectionDimensionsElf) -> std::cmp::Ordering {
    if SectionDimensionsElf::sorts_before(a, b) {
        std::cmp::Ordering::Less
    } else if SectionDimensionsElf::sorts_before(b, a) {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// `DisassemblerElfIntel`: x86 and x64, with rel32 references that have a
/// single type.
pub struct DisassemblerElfIntel<'a, T: ElfIntelTraits> {
    core: ElfCore<'a, T>,
    /// Sorted file offsets of rel32 locations.
    rel32_locations: VecDeque<OffsetT>,
}

/// `DisassemblerElfX86`.
pub type DisassemblerElfX86<'a> = DisassemblerElfIntel<'a, Elf32IntelTraits>;
/// `DisassemblerElfX64`.
pub type DisassemblerElfX64<'a> = DisassemblerElfIntel<'a, Elf64IntelTraits>;

impl<'a, T: ElfIntelTraits> DisassemblerElfIntel<'a, T> {
    /// `DisassemblerElfIntel()`.
    pub fn new() -> Self {
        DisassemblerElfIntel {
            core: ElfCore::new(),
            rel32_locations: VecDeque::new(),
        }
    }

    /// `QuickDetect(image)`.
    pub fn quick_detect(image: ConstBufferView<'_>) -> bool {
        quick_detect::<T>(image)
    }

    /// `Parse(image)`.
    pub fn parse(&mut self, image: ConstBufferView<'a>) -> bool {
        self.core.parse(image)
    }

    /// `image()`.
    pub fn image(&self) -> ConstBufferView<'a> {
        self.core.image()
    }

    /// `translator()`.
    pub fn translator(&self) -> &AddressTranslator {
        self.core.translator()
    }

    /// `GetExeType()`.
    pub fn exe_type(&self) -> ExecutableType {
        T::EXE_TYPE
    }

    /// `GetExeTypeString()`.
    pub fn exe_type_string(&self) -> String {
        T::EXE_TYPE_STRING.to_string()
    }

    /// `has_parsed_section_headers_for_testing()`.
    pub fn has_parsed_section_headers_for_testing(&self) -> bool {
        self.core.has_parsed_section_headers
    }

    /// `has_parsed_abs32_for_testing()`.
    pub fn has_parsed_abs32_for_testing(&self) -> bool {
        self.core.has_parsed_abs32
    }

    /// `has_parsed_rel32_for_testing()`.
    pub fn has_parsed_rel32_for_testing(&self) -> bool {
        self.core.has_parsed_rel32
    }

    /// `ParseAndStoreRel32()`: extracts the rel32 references, once.
    fn parse_and_store_rel32(&mut self) {
        if self.core.has_parsed_rel32 {
            return;
        }
        self.core.has_parsed_rel32 = true;
        self.core.parse_and_store_abs32();
        let sections = self.core.exec_headers.clone();
        for section in &sections {
            self.parse_exec_section(section);
        }
        self.post_process_rel32();
    }

    /// `ParseExecSection(section)`: finds the rel32 references of an executable
    /// section.
    fn parse_exec_section(&mut self, section: &T::Shdr) {
        let image = self.core.image();
        let translator = &self.core.translator;
        let abs32_locations = &self.core.abs32_locations;
        let rel32_locations = &mut self.rel32_locations;
        let (Ok(start_rva), Ok(sh_size)) = (
            RvaT::try_from(section.sh_addr()),
            usize::try_from(section.sh_size()),
        ) else {
            return;
        };
        let Some(end_rva) = start_rva.checked_add(sh_size as RvaT) else {
            return;
        };
        let target_rva_checker = RvaToOffsetCache::new(translator);
        let Ok(sh_offset) = usize::try_from(section.sh_offset()) else {
            return;
        };
        let section_region = region(sh_offset, sh_size);
        if !image.covers(&section_region) {
            return;
        }
        let mut gap_finder =
            Abs32GapFinder::new(image, section_region, abs32_locations, T::VA_WIDTH as usize);
        let mut rel_finder = T::make_intel_rel32_finder(image, translator);
        // Iterate over gaps between abs32 references, to avoid collision.
        while gap_finder.find_next() {
            rel_finder.set_region(gap_finder.gap());
            // Heuristically detect rel32 references, store if valid.
            while rel_finder.find_next() {
                let rel32: Rel32IntelResult = *rel_finder.get_rel32();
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

    /// `PostProcessRel32()`: sorts the rel32 locations.
    fn post_process_rel32(&mut self) {
        self.rel32_locations.make_contiguous().sort_unstable();
    }

    /// `MakeReadAbs32(lo, hi)`.
    pub fn make_read_abs32(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.core.make_read_abs32_core(lo, hi)
    }

    /// `MakeWriteAbs32(image)`.
    pub fn make_write_abs32<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        self.core.make_write_abs32_core(image)
    }

    /// `MakeReadRel32(lo, hi)`.
    pub fn make_read_rel32(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.parse_and_store_rel32();
        Box::new(Rel32ReaderX86::new(
            self.core.image(),
            lo,
            hi,
            &self.rel32_locations,
            &self.core.translator,
        ))
    }

    /// `MakeWriteRel32(image)`.
    pub fn make_write_rel32<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        Box::new(Rel32WriterX86::new(image, &self.core.translator))
    }

    /// `MakeReadRelocs(lo, hi)`.
    pub fn make_read_relocs(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.core.make_read_relocs(lo, hi)
    }

    /// `MakeWriteRelocs(image)`.
    pub fn make_write_relocs<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        self.core.make_write_relocs(image)
    }
}

impl<T: ElfIntelTraits> Default for DisassemblerElfIntel<'_, T> {
    fn default() -> Self {
        Self::new()
    }
}

/// `DisassemblerElfArm`: ARM and AArch64, with rel32 references of several
/// address types.
pub struct DisassemblerElfArm<'a, T: ElfArmTraits> {
    core: ElfCore<'a, T>,
    /// Sorted file offsets of rel32 locations for each rel32 address type.
    rel32_locations_table: Vec<VecDeque<OffsetT>>,
}

/// `DisassemblerElfAArch32`.
pub type DisassemblerElfAArch32<'a> = DisassemblerElfArm<'a, ElfAArch32Traits>;
/// `DisassemblerElfAArch64`.
pub type DisassemblerElfAArch64<'a> = DisassemblerElfArm<'a, ElfAArch64Traits>;

impl<'a, T: ElfArmTraits> DisassemblerElfArm<'a, T> {
    /// `DisassemblerElfArm()`.
    pub fn new() -> Self {
        DisassemblerElfArm {
            core: ElfCore::new(),
            rel32_locations_table: (0..T::NUM_ADDR_TYPE).map(|_| VecDeque::new()).collect(),
        }
    }

    /// `QuickDetect(image)`.
    pub fn quick_detect(image: ConstBufferView<'_>) -> bool {
        quick_detect::<T>(image)
    }

    /// `Parse(image)`.
    pub fn parse(&mut self, image: ConstBufferView<'a>) -> bool {
        self.core.parse(image)
    }

    /// `image()`.
    pub fn image(&self) -> ConstBufferView<'a> {
        self.core.image()
    }

    /// `translator()`.
    pub fn translator(&self) -> &AddressTranslator {
        self.core.translator()
    }

    /// `GetExeType()`.
    pub fn exe_type(&self) -> ExecutableType {
        T::EXE_TYPE
    }

    /// `GetExeTypeString()`.
    pub fn exe_type_string(&self) -> String {
        T::EXE_TYPE_STRING.to_string()
    }

    /// `has_parsed_section_headers_for_testing()`.
    pub fn has_parsed_section_headers_for_testing(&self) -> bool {
        self.core.has_parsed_section_headers
    }

    /// `has_parsed_abs32_for_testing()`.
    pub fn has_parsed_abs32_for_testing(&self) -> bool {
        self.core.has_parsed_abs32
    }

    /// `has_parsed_rel32_for_testing()`.
    pub fn has_parsed_rel32_for_testing(&self) -> bool {
        self.core.has_parsed_rel32
    }

    /// `IsTargetOffsetInExecSection(offset)`. Requires the section headers to
    /// have been parsed.
    pub fn is_target_offset_in_exec_section(&self, offset: OffsetT) -> bool {
        is_target_offset_in_elf_section_list(&self.core.exec_headers, offset)
    }

    /// `ParseAndStoreRel32()`: extracts the rel32 references, once.
    fn parse_and_store_rel32(&mut self) {
        if self.core.has_parsed_rel32 {
            return;
        }
        self.core.has_parsed_rel32 = true;
        self.core.parse_and_store_abs32();
        let sections = self.core.exec_headers.clone();
        for section in &sections {
            self.parse_exec_section(section);
        }
        self.post_process_rel32();
    }

    /// `ParseExecSection(section)`: finds the rel32 references of an executable
    /// section, of each address type.
    fn parse_exec_section(&mut self, section: &T::Shdr) {
        let image = self.core.image();
        let translator = &self.core.translator;
        let abs32_locations = &self.core.abs32_locations;
        let exec_headers = &self.core.exec_headers;
        let Ok(sh_offset) = usize::try_from(section.sh_offset()) else {
            return;
        };
        let Ok(sh_size) = usize::try_from(section.sh_size()) else {
            return;
        };
        let section_region = region(sh_offset, sh_size);
        if !image.covers(&section_region) {
            return;
        }
        let mut gap_finder =
            Abs32GapFinder::new(image, section_region, abs32_locations, T::VA_WIDTH as usize);
        let mut rel_finder = T::make_rel32_finder(image, translator, section);
        let rva_to_offset = RvaToOffsetCache::new(translator);
        while gap_finder.find_next() {
            rel_finder.set_region(gap_finder.gap());
            while rel_finder.find_next() {
                let rel32 = *rel_finder.get_rel32();
                let target_offset = rva_to_offset.convert(rel32.target_rva);
                if target_offset != INVALID_OFFSET
                    && is_target_offset_in_elf_section_list(exec_headers, target_offset)
                {
                    rel_finder.accept();
                    let index = rel32.type_.to_u32() as usize;
                    if let Some(table) = self.rel32_locations_table.get_mut(index) {
                        table.push_back(rel32.location);
                    }
                }
            }
        }
    }

    /// `PostProcessRel32()`: sorts the rel32 locations of each address type.
    fn post_process_rel32(&mut self) {
        for table in &mut self.rel32_locations_table {
            table.make_contiguous().sort_unstable();
        }
    }

    /// `MakeReadAbs32(lo, hi)`.
    pub fn make_read_abs32(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.core.make_read_abs32_core(lo, hi)
    }

    /// `MakeWriteAbs32(image)`.
    pub fn make_write_abs32<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        self.core.make_write_abs32_core(image)
    }

    /// `MakeReadRel32<AddrTraits>(lower, upper)`. The table of the address type
    /// of `A` is `rel32_locations_table[A::kAddrType]`, which the C++ checks
    /// at compile time. Here an address type outside the table gives an empty
    /// reader.
    pub fn make_read_rel32<A: ArmAddrTraits + 'static>(
        &mut self,
        lower: OffsetT,
        upper: OffsetT,
    ) -> Box<dyn ReferenceReader + '_> {
        self.parse_and_store_rel32();
        let index = A::ADDR_TYPE.to_u32() as usize;
        let Some(locations) = self.rel32_locations_table.get(index) else {
            return Box::new(EmptyReferenceReader);
        };
        Box::new(Rel32ReaderArm::<A>::new(
            &self.core.translator,
            self.core.image(),
            locations,
            lower,
            upper,
        ))
    }

    /// `MakeWriteRel32<AddrTraits>(image)`.
    pub fn make_write_rel32<'b, A: ArmAddrTraits + 'static>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        Box::new(Rel32WriterArm::<A>::new(&self.core.translator, image))
    }

    /// `MakeMixRel32<AddrTraits>(old_image, new_image)`.
    pub fn make_mix_rel32<'b, A: ArmAddrTraits + 'static>(
        &self,
        src_image: ConstBufferView<'b>,
        dst_image: ConstBufferView<'b>,
    ) -> Box<dyn ReferenceMixer + 'b> {
        Box::new(Rel32MixerArm::<A>::new(src_image, dst_image))
    }

    /// `MakeReadRelocs(lo, hi)`.
    pub fn make_read_relocs(&mut self, lo: OffsetT, hi: OffsetT) -> Box<dyn ReferenceReader + '_> {
        self.core.make_read_relocs(lo, hi)
    }

    /// `MakeWriteRelocs(image)`.
    pub fn make_write_relocs<'b>(
        &'b self,
        image: MutableBufferView<'b>,
    ) -> Box<dyn ReferenceWriter + 'b> {
        self.core.make_write_relocs(image)
    }
}

impl<T: ElfArmTraits> Default for DisassemblerElfArm<'_, T> {
    fn default() -> Self {
        Self::new()
    }
}
