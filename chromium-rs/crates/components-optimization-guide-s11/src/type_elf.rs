// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/type_elf.h`: the ELF file format types, which
//! are plain data. The structs are `repr(C, packed)` as the C++ is packed with
//! `#pragma pack(push, 1)`. The C `Elf32_*` and `Elf64_*` names become
//! `Elf32*` and `Elf64*` in Rust style.
//!
//! The C enumerations are unscoped and their values are used as integers, so
//! each enumerator is a constant of the type of the field it is compared with.

// Types of the ELF format.
pub type Elf32Addr = u32; // Unsigned program address.
pub type Elf32Half = u16; // Unsigned medium integer.
pub type Elf32Off = u32; // Unsigned file offset.
pub type Elf32Sword = i32; // Signed large integer.
pub type Elf32Word = u32; // Unsigned large integer.

pub type Elf64Addr = u64; // Unsigned program address.
pub type Elf64Half = u16; // Unsigned medium integer.
pub type Elf64Off = u64; // Unsigned file offset.
pub type Elf64Sword = i32; // Signed large integer.
pub type Elf64Word = u32; // Unsigned large integer.
pub type Elf64Sxword = i64; // Signed extra large integer.
pub type Elf64Xword = u64; // Unsigned extra large integer.

/// `zucchini::elf::Elf32_Ehdr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf32Ehdr {
    pub e_ident: [u8; 16],
    pub e_type: Elf32Half,
    pub e_machine: Elf32Half,
    pub e_version: Elf32Word,
    pub e_entry: Elf32Addr,
    pub e_phoff: Elf32Off,
    pub e_shoff: Elf32Off,
    pub e_flags: Elf32Word,
    pub e_ehsize: Elf32Half,
    pub e_phentsize: Elf32Half,
    pub e_phnum: Elf32Half,
    pub e_shentsize: Elf32Half,
    pub e_shnum: Elf32Half,
    pub e_shstrndx: Elf32Half,
}

/// `zucchini::elf::Elf64_Ehdr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf64Ehdr {
    pub e_ident: [u8; 16],
    pub e_type: Elf64Half,
    pub e_machine: Elf64Half,
    pub e_version: Elf64Word,
    pub e_entry: Elf64Addr,
    pub e_phoff: Elf64Off,
    pub e_shoff: Elf64Off,
    pub e_flags: Elf64Word,
    pub e_ehsize: Elf64Half,
    pub e_phentsize: Elf64Half,
    pub e_phnum: Elf64Half,
    pub e_shentsize: Elf64Half,
    pub e_shnum: Elf64Half,
    pub e_shstrndx: Elf64Half,
}

/// `zucchini::elf::IdentificationIndex`: the indexes into `e_ident`.
pub const EI_MAG0: usize = 0; // File identification.
pub const EI_MAG1: usize = 1; // File identification.
pub const EI_MAG2: usize = 2; // File identification.
pub const EI_MAG3: usize = 3; // File identification.
pub const EI_CLASS: usize = 4; // File class.
pub const EI_DATA: usize = 5; // Data encoding.
pub const EI_VERSION: usize = 6; // File version.
pub const EI_OSABI: usize = 7; // Operating system/ABI identification.
pub const EI_ABIVERSION: usize = 8; // ABI version.
pub const EI_PAD: usize = 9; // Start of padding bytes.
pub const EI_NIDENT: usize = 16; // Size of e_ident[].

/// `zucchini::elf::FileClass`: the value of `e_ident[EI_CLASS]`.
pub const ELFCLASSNONE: u8 = 0; // Invalid class.
pub const ELFCLASS32: u8 = 1; // 32-bit objects.
pub const ELFCLASS64: u8 = 2; // 64-bit objects.

/// `zucchini::elf::FileType`: the value of `e_type`.
pub const ET_NONE: Elf32Half = 0; // No file type
pub const ET_REL: Elf32Half = 1; // Relocatable file
pub const ET_EXEC: Elf32Half = 2; // Executable file
pub const ET_DYN: Elf32Half = 3; // Shared object file
pub const ET_CORE: Elf32Half = 4; // Core file
pub const ET_LOPROC: Elf32Half = 0xFF00; // Processor-specific
pub const ET_HIPROC: Elf32Half = 0xFFFF; // Processor-specific

/// `zucchini::elf::MachineArchitecture`: the value of `e_machine`.
pub const EM_NONE: Elf32Half = 0; // No machine.
pub const EM_386: Elf32Half = 3; // Intel Architecture.
pub const EM_ARM: Elf32Half = 40; // ARM Architecture.
pub const EM_X86_64: Elf32Half = 62; // Intel x86-64 Architecture.
pub const EM_AARCH64: Elf32Half = 183; // ARM Architecture, 64-bit.
                                       // Other values skipped.

/// `zucchini::elf::Elf32_Shdr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf32Shdr {
    pub sh_name: Elf32Word,
    pub sh_type: Elf32Word,
    pub sh_flags: Elf32Word,
    pub sh_addr: Elf32Addr,
    pub sh_offset: Elf32Off,
    pub sh_size: Elf32Word,
    pub sh_link: Elf32Word,
    pub sh_info: Elf32Word,
    pub sh_addralign: Elf32Word,
    pub sh_entsize: Elf32Word,
}

/// `zucchini::elf::Elf64_Shdr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf64Shdr {
    pub sh_name: Elf64Word,
    pub sh_type: Elf64Word,
    pub sh_flags: Elf64Xword,
    pub sh_addr: Elf64Addr,
    pub sh_offset: Elf64Off,
    pub sh_size: Elf64Xword,
    pub sh_link: Elf64Word,
    pub sh_info: Elf64Word,
    pub sh_addralign: Elf64Xword,
    pub sh_entsize: Elf64Xword,
}

/// `zucchini::elf::SectionHeaderType`: the value of `sh_type`.
pub const SHT_NULL: Elf32Word = 0;
pub const SHT_PROGBITS: Elf32Word = 1;
pub const SHT_SYMTAB: Elf32Word = 2;
pub const SHT_STRTAB: Elf32Word = 3;
pub const SHT_RELA: Elf32Word = 4;
pub const SHT_HASH: Elf32Word = 5;
pub const SHT_DYNAMIC: Elf32Word = 6;
pub const SHT_NOTE: Elf32Word = 7;
pub const SHT_NOBITS: Elf32Word = 8;
pub const SHT_REL: Elf32Word = 9;
pub const SHT_SHLIB: Elf32Word = 10;
pub const SHT_DYNSYM: Elf32Word = 11;
pub const SHT_INIT_ARRAY: Elf32Word = 14;
pub const SHT_FINI_ARRAY: Elf32Word = 15;
pub const SHT_LOPROC: Elf32Word = 0x70000000;
pub const SHT_HIPROC: Elf32Word = 0x7FFFFFFF;
pub const SHT_LOUSER: Elf32Word = 0x80000000;
pub const SHT_HIUSER: Elf32Word = 0xFFFFFFFF;

/// `zucchini::elf::SectionHeaderFlag`: the bits of `sh_flags`. The flags of
/// the 32-bit and 64-bit headers are both held in 32 bits here, as the values
/// are all below bit 12.
pub const SHF_WRITE: Elf32Word = 1 << 0;
pub const SHF_ALLOC: Elf32Word = 1 << 1;
pub const SHF_EXECINSTR: Elf32Word = 1 << 2;
// 1 << 3 is reserved.
pub const SHF_MERGE: Elf32Word = 1 << 4;
pub const SHF_STRINGS: Elf32Word = 1 << 5;
pub const SHF_INFO_LINK: Elf32Word = 1 << 6;
pub const SHF_LINK_ORDER: Elf32Word = 1 << 7;
pub const SHF_OS_NONCONFORMING: Elf32Word = 1 << 8;
pub const SHF_GROUP: Elf32Word = 1 << 9;
pub const SHF_TLS: Elf32Word = 1 << 10;
pub const SHF_COMPRESSED: Elf32Word = 1 << 11;

/// `zucchini::elf::Elf32_Phdr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf32Phdr {
    pub p_type: Elf32Word,
    pub p_offset: Elf32Off,
    pub p_vaddr: Elf32Addr,
    pub p_paddr: Elf32Addr,
    pub p_filesz: Elf32Word,
    pub p_memsz: Elf32Word,
    pub p_flags: Elf32Word,
    pub p_align: Elf32Word,
}

/// `zucchini::elf::Elf64_Phdr`. Its `p_flags` comes second, as in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf64Phdr {
    pub p_type: Elf64Word,
    pub p_flags: Elf64Word,
    pub p_offset: Elf64Off,
    pub p_vaddr: Elf64Addr,
    pub p_paddr: Elf64Addr,
    pub p_filesz: Elf64Xword,
    pub p_memsz: Elf64Xword,
    pub p_align: Elf64Xword,
}

/// `zucchini::elf::ProgramHeaderType`: the value of `p_type`.
pub const PT_NULL: Elf32Word = 0;
pub const PT_LOAD: Elf32Word = 1;
pub const PT_DYNAMIC: Elf32Word = 2;
pub const PT_INTERP: Elf32Word = 3;
pub const PT_NOTE: Elf32Word = 4;
pub const PT_SHLIB: Elf32Word = 5;
pub const PT_PHDR: Elf32Word = 6;
pub const PT_LOPROC: Elf32Word = 0x70000000;
pub const PT_HIPROC: Elf32Word = 0x7FFFFFFF;

/// `zucchini::elf::Elf32_Rel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf32Rel {
    pub r_offset: Elf32Addr,
    pub r_info: Elf32Word,
}

/// `zucchini::elf::Elf64_Rel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf64Rel {
    pub r_offset: Elf64Addr,
    pub r_info: Elf64Xword,
}

/// `zucchini::elf::Elf32_Rela`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf32Rela {
    pub r_offset: Elf32Addr,
    pub r_info: Elf32Word,
    pub r_addend: Elf32Sword,
}

/// `zucchini::elf::Elf64_Rela`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C, packed)]
pub struct Elf64Rela {
    pub r_offset: Elf64Addr,
    pub r_info: Elf64Xword,
    pub r_addend: Elf64Sxword,
}

/// `zucchini::elf::Elf32Rel386Type`: relocation types of x86 (i386).
pub const R_386_NONE: u32 = 0;
pub const R_386_32: u32 = 1;
pub const R_386_PC32: u32 = 2;
pub const R_386_GOT32: u32 = 3;
pub const R_386_PLT32: u32 = 4;
pub const R_386_COPY: u32 = 5;
pub const R_386_GLOB_DAT: u32 = 6;
pub const R_386_JMP_SLOT: u32 = 7;
pub const R_386_RELATIVE: u32 = 8;
pub const R_386_GOTOFF: u32 = 9;
pub const R_386_GOTPC: u32 = 10;
pub const R_386_TLS_TPOFF: u32 = 14;

/// `zucchini::elf::Elf64RelX64Type`: relocation types of x86-64.
pub const R_X86_64_NONE: u32 = 0;
pub const R_X86_64_64: u32 = 1;
pub const R_X86_64_PC32: u32 = 2;
pub const R_X86_64_GOT32: u32 = 3;
pub const R_X86_64_PLT32: u32 = 4;
pub const R_X86_64_COPY: u32 = 5;
pub const R_X86_64_GLOB_DAT: u32 = 6;
pub const R_X86_64_JUMP_SLOT: u32 = 7;
pub const R_X86_64_RELATIVE: u32 = 8;
pub const R_X86_64_GOTPCREL: u32 = 9;
pub const R_X86_64_32: u32 = 10;
pub const R_X86_64_32S: u32 = 11;
pub const R_X86_64_16: u32 = 12;
pub const R_X86_64_PC16: u32 = 13;
pub const R_X86_64_8: u32 = 14;
pub const R_X86_64_PC8: u32 = 15;

/// `zucchini::elf::Elf32RelArmType`: relocation types of ARM.
pub const R_ARM_RELATIVE: u32 = 23;

/// `zucchini::elf::Elf64RelAArch64Type`: relocation types of AArch64.
pub const R_AARCH64_GLOB_DAT: u32 = 0x401;
pub const R_AARCH64_JUMP_SLOT: u32 = 0x402;
pub const R_AARCH64_RELATIVE: u32 = 0x403;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_sizes_match_the_elf_format() {
        assert_eq!(std::mem::size_of::<Elf32Ehdr>(), 52);
        assert_eq!(std::mem::size_of::<Elf64Ehdr>(), 64);
        assert_eq!(std::mem::size_of::<Elf32Shdr>(), 40);
        assert_eq!(std::mem::size_of::<Elf64Shdr>(), 64);
        assert_eq!(std::mem::size_of::<Elf32Phdr>(), 32);
        assert_eq!(std::mem::size_of::<Elf64Phdr>(), 56);
        assert_eq!(std::mem::size_of::<Elf32Rela>(), 12);
        assert_eq!(std::mem::size_of::<Elf64Rela>(), 24);
    }

    #[test]
    fn identification_indexes() {
        assert_eq!(EI_NIDENT, 16);
        assert_eq!(EI_CLASS, 4);
        assert_eq!(ELFCLASS64, 2);
        assert_eq!(R_AARCH64_RELATIVE, 0x403);
    }
}
