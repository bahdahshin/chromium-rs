// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the relocation and disassembler code of zucchini for ELF and
//! Win32 executables: `components/zucchini/reloc_elf.{h,cc}`,
//! `reloc_win32.{h,cc}`, `disassembler_elf.{h,cc}` and
//! `disassembler_win32.{h,cc}`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `MakeReferenceGroups()` of every disassembler, and the `Disassembler`
//!   trait implementations. The `ReferenceGroup` factories of
//!   `chrome_installer_s2` are `'static` closures that receive a
//!   `&dyn Disassembler`, so they cannot reach the parsed state of a
//!   disassembler, which borrows the image with a lifetime. Making them work
//!   needs a factory signature in `chrome_installer_s2` that takes the
//!   disassembler state with a non-`'static` lifetime, or a downcast. Without
//!   it, `DisassemblerWin32::MakeReferenceGroups` and the `MakeReferenceGroups`
//!   of the ELF disassemblers are marked `missing` in `PORTED.tsv`.
//! - `Disassembler::Make()` and `ReferenceGroup::GetReader()`,
//!   `GetWriter()` and `GetMixer()`. The readers, writers and mixers they
//!   return are available directly as `make_read_*()`, `make_write_*()` and
//!   `make_mix_rel32()`.
//! - The `LOG(INFO)` in `IsExecSectionThumb2()`, which is not written.
//!
//! ## Tests not ported
//!
//! The tests of `disassembler_elf_unittest.cc` are ported without the
//! `ReferenceGroup` indirection: `ReadAllGroupRefs()` is replaced by reading
//! each reader returned by `make_read_*()`. The `QuickDetect` test with
//! `base::RandBytes()` uses a fixed byte pattern instead, which is not
//! random.
//!
//! ## Differences from the C++
//!
//! - The C++ `CHECK`s on data, such as `checked_cast` of section fields that
//!   do not fit, are replaced by returning `false` or skipping the section.
//!   The C++ stops the process in those cases. `DCHECK`s on the parsed image
//!   become `false` results in `parse_header`.
//! - The readers stop at the first out-of-bounds read instead of reading past
//!   the image. The ELF reloc reader ends its sequence when a section entry size
//!   is zero.
//! - `find_reloc_blocks()` in `reloc_win32` returns `false` for a region too
//!   big for an offset bound.
//! - The unused `reloc_end_` field of the Win32 disassembler is not ported.
//! - The ELF section headers and program headers are read into plain values,
//!   not referenced in place through pointers into the image.
//! - The `RELA` addend is not used by the ELF reloc reader, as in the C++,
//!   where this is left unfinished.

pub mod disassembler_elf;
pub mod disassembler_win32;
pub mod reloc_elf;
pub mod reloc_win32;
