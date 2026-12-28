// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/reloc_elf.{h,cc}`: the relocation sections of
//! ELF files.
//!
//! The C++ reads `Elf32_Rel` and `Elf64_Rel` structs with `BufferView::read`.
//! The Rust types of `components_optimization_guide_s11::type_elf` are not
//! [`Pod`](components_signin_s1::buffer_view::Pod), so the two fields of each
//! struct are read one by one, in native byte order, as the C++ does.
//!
//! The C++ `CHECK`s on `checked_cast` become `Option` results here, and a
//! section whose data does not fit in the offset type ends the reader.

use components_optimization_guide_s11::type_elf::{Elf32Rel, Elf32Shdr, Elf64Rel, Elf64Shdr};
use components_signin_s1::algorithm::align_ceil;
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{
    width_of, Bitness, OffsetT, Reference, ReferenceReader, ReferenceWriter, INVALID_OFFSET,
};
use components_zucchini_s1::address_translator::{
    AddressTranslator, OffsetToRvaCache, RvaT, RvaToOffsetCache, INVALID_RVA,
};

#[cfg(test)]
mod tests;

/// `SectionStart(section)`: the file offset where `section` starts.
fn section_start(section: &SectionDimensionsElf) -> usize {
    section.region.offset
}

/// Converts `value` to an `OffsetT`, or `None` if it does not fit.
fn to_offset(value: usize) -> Option<OffsetT> {
    OffsetT::try_from(value).ok()
}

/// Section dimensions for ELF files, to store relevant dimensions data from
/// `Elf32_Shdr` and `Elf64_Shdr`. The C++ `SectionDimensionsElf`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SectionDimensionsElf {
    /// The offset and the size of the section.
    pub region: BufferRegion,
    /// The entry size of the section. Varies across REL / RELA sections.
    pub entry_size: OffsetT,
}

impl SectionDimensionsElf {
    /// `SectionDimensionsElf(offset, size, entsize)`.
    pub fn new(offset: usize, size: usize, entsize: OffsetT) -> Self {
        SectionDimensionsElf {
            region: BufferRegion { offset, size },
            entry_size: entsize,
        }
    }

    /// `SectionDimensionsElf(const Elf32_Shdr&)`. Returns `None` if `entsize`
    /// does not fit in an `OffsetT`. The C++ `checked_cast` stops the process.
    pub fn from_elf32_shdr(section: &Elf32Shdr) -> Option<Self> {
        Self::from_fields(
            u64::from(section.sh_offset),
            u64::from(section.sh_size),
            u64::from(section.sh_entsize),
        )
    }

    /// `SectionDimensionsElf(const Elf64_Shdr&)`. Returns `None` if a field
    /// does not fit in the type of the C++ `checked_cast`.
    pub fn from_elf64_shdr(section: &Elf64Shdr) -> Option<Self> {
        Self::from_fields(section.sh_offset, section.sh_size, section.sh_entsize)
    }

    fn from_fields(offset: u64, size: u64, entsize: u64) -> Option<Self> {
        Some(SectionDimensionsElf::new(
            usize::try_from(offset).ok()?,
            usize::try_from(size).ok()?,
            OffsetT::try_from(entsize).ok()?,
        ))
    }

    /// `SortsBefore(a, b)`: whether `a` sorts before `b`, by increasing offset
    /// and then by decreasing size.
    pub fn sorts_before(a: &SectionDimensionsElf, b: &SectionDimensionsElf) -> bool {
        if a.region.offset != b.region.offset {
            a.region.offset < b.region.offset
        } else {
            a.region.size > b.region.size
        }
    }

    /// `ResolveOverlaps(sorted_dims)`: removes zero-sized entries and overlaps
    /// from `sorted_dims`, which must be sorted by [`Self::sorts_before`].
    /// Keeps each non-overlapping entry greedily, in order.
    pub fn resolve_overlaps(sorted_dims: &mut Vec<SectionDimensionsElf>) {
        let mut hi = 0usize;
        sorted_dims.retain(|v| {
            if v.region.size > 0 && v.region.lo() >= hi {
                // Keep if good.
                hi = v.region.hi();
                true
            } else {
                false
            }
        });
    }
}

/// Reads an `Elf32_Rel` at `pos` in native byte order, or `None` if it does not
/// fit in `image`.
fn read_elf32_rel(image: &ConstBufferView<'_>, pos: usize) -> Option<Elf32Rel> {
    if !image.can_access::<u32>(pos) || !image.can_access::<u32>(pos.checked_add(4)?) {
        return None;
    }
    Some(Elf32Rel {
        r_offset: image.read::<u32>(pos),
        r_info: image.read::<u32>(pos + 4),
    })
}

/// Reads an `Elf64_Rel` at `pos` in native byte order, or `None` if it does not
/// fit in `image`.
fn read_elf64_rel(image: &ConstBufferView<'_>, pos: usize) -> Option<Elf64Rel> {
    if !image.can_access::<u64>(pos) || !image.can_access::<u64>(pos.checked_add(8)?) {
        return None;
    }
    Some(Elf64Rel {
        r_offset: image.read::<u64>(pos),
        r_info: image.read::<u64>(pos + 8),
    })
}

/// Visits reloc structs in `[lo, hi)` (excluding a struct truncated at `lo`,
/// including one truncated at `hi`) and emits valid [`Reference`]s matching
/// `rel_type`. `reloc_section_dimensions` must be sorted by `region.offset`, and
/// outlive this reader. The C++ `RelocReaderElf`.
pub struct RelocReaderElf<'a> {
    image: ConstBufferView<'a>,
    bitness: Bitness,
    rel_type: u32,
    reloc_section_dimensions: &'a [SectionDimensionsElf],
    /// Index of the current section. It may go past the end of the sections.
    cur_section: usize,
    hi: OffsetT,
    cursor: OffsetT,
    target_rva_to_offset: RvaToOffsetCache<'a>,
    /// Set when the reader can emit nothing, for example for an empty list of
    /// sections or for a zero entry size.
    exhausted: bool,
}

impl<'a> RelocReaderElf<'a> {
    /// `RelocReaderElf(image, bitness, reloc_section_dims, rel_type, lo, hi,
    /// translator)`.
    pub fn new(
        image: ConstBufferView<'a>,
        bitness: Bitness,
        reloc_section_dims: &'a [SectionDimensionsElf],
        rel_type: u32,
        lo: OffsetT,
        hi: OffsetT,
        translator: &'a AddressTranslator,
    ) -> Self {
        let mut reader = RelocReaderElf {
            image,
            bitness,
            rel_type,
            reloc_section_dimensions: reloc_section_dims,
            cur_section: 0,
            hi,
            cursor: 0,
            target_rva_to_offset: RvaToOffsetCache::new(translator),
            exhausted: false,
        };
        if reloc_section_dims.is_empty() {
            reader.exhausted = true;
            return reader;
        }

        // Find the relocation section at or right before `lo`: the first
        // section that starts after `lo`, minus one.
        let lo_usize = lo as usize;
        let cur = reloc_section_dims
            .partition_point(|s| section_start(s) <= lo_usize)
            .saturating_sub(1);
        reader.cur_section = cur;
        let section = reloc_section_dims[cur];

        // `lo` and `hi_` do not cut across a reloc reference (e.g.,
        // Elf_Rel::r_offset), but may cut across a reloc struct (e.g. Elf_Rel).
        // `cursor` is `lo` aligned up to the next reloc struct, and `hi` is
        // aligned up if it is in a reloc section.
        let Some(first_start) = to_offset(section.region.offset) else {
            reader.exhausted = true;
            return reader;
        };
        reader.cursor = first_start;
        if reader.cursor < lo {
            if section.entry_size == 0 {
                reader.exhausted = true;
                return reader;
            }
            reader.cursor = reader
                .cursor
                .wrapping_add(align_ceil(lo - reader.cursor, section.entry_size));
        }

        let end_idx = reloc_section_dims.partition_point(|s| section_start(s) <= hi as usize);
        if end_idx != 0 {
            let end_section = reloc_section_dims[end_idx - 1];
            // `end_section.region.offset` is at most `hi` here.
            if (hi as usize) - end_section.region.offset < end_section.region.size {
                let Some(end_region_offset) = to_offset(end_section.region.offset) else {
                    reader.exhausted = true;
                    return reader;
                };
                if end_section.entry_size == 0 {
                    reader.exhausted = true;
                    return reader;
                }
                reader.hi = end_region_offset
                    .wrapping_add(align_ceil(hi - end_region_offset, end_section.entry_size));
            }
        }
        reader
    }

    /// `GetRelocationTarget(Elf32_Rel)`: if `rel` has the type of this reader,
    /// returns its RVA. Otherwise returns `INVALID_RVA`. Also handles
    /// `Elf32_Rela`, which has `Elf32_Rel` as a prefix.
    pub fn get_relocation_target_elf32(&self, rel: Elf32Rel) -> RvaT {
        // The least significant byte of `r_info` is the type. The other 3
        // bytes store the symbol, which is ignored.
        let r_info = rel.r_info;
        let r_offset = rel.r_offset;
        let typ = r_info & 0xFF;
        if typ == self.rel_type {
            return r_offset;
        }
        INVALID_RVA
    }

    /// `GetRelocationTarget(Elf64_Rel)`. If the type matches and `r_offset`
    /// does not fit in 32 bits, the C++ logs a warning, which is not written
    /// here, and returns `INVALID_RVA`.
    pub fn get_relocation_target_elf64(&self, rel: Elf64Rel) -> RvaT {
        // The least significant 4 bytes of `r_info` are the type. The other 4
        // bytes store the symbol, which is ignored.
        let r_info = rel.r_info;
        let r_offset = rel.r_offset;
        let typ = (r_info & 0xFFFF_FFFF) as u32;
        if typ == self.rel_type {
            // Assume `r_offset` fits within 32-bit integer.
            if (r_offset & 0xFFFF_FFFF) == r_offset {
                return r_offset as RvaT;
            }
        }
        INVALID_RVA
    }

    /// The C++ `GetNext()` loop, as a method that gets the next reference.
    fn next_reference(&mut self) -> Option<Reference> {
        if self.exhausted {
            return None;
        }
        let dims = self.reloc_section_dimensions;
        let mut section = *dims.get(self.cur_section)?;
        let mut cur_entry_size = section.entry_size;
        let mut cur_section_end = to_offset(section.region.hi())?;

        loop {
            // Condition of the `for` loop of the C++.
            if cur_entry_size == 0 || self.cursor.wrapping_add(cur_entry_size) > self.hi {
                // A zero entry size would make the C++ loop repeat one entry.
                return None;
            }

            while self.cursor >= cur_section_end {
                self.cur_section += 1;
                section = *dims.get(self.cur_section)?;
                cur_entry_size = section.entry_size;
                self.cursor = to_offset(section.region.offset)?;
                if cur_entry_size == 0 || self.cursor.wrapping_add(cur_entry_size) > self.hi {
                    return None;
                }
                cur_section_end = to_offset(section.region.hi())?;
            }

            let rel_pos = self.cursor as usize;
            let target_rva = match self.bitness {
                Bitness::Bit32 => {
                    let rel = read_elf32_rel(&self.image, rel_pos)?;
                    self.get_relocation_target_elf32(rel)
                }
                Bitness::Bit64 => {
                    let rel = read_elf64_rel(&self.image, rel_pos)?;
                    self.get_relocation_target_elf64(rel)
                }
            };

            if target_rva != INVALID_RVA {
                // The reference body should not straddle a section boundary.
                // This check is looser than the C++ check, which is not finished.
                let target = self.target_rva_to_offset.convert(target_rva);
                if target != INVALID_OFFSET {
                    // `target` will be used to obtain abs32 references, so it
                    // must lie inside `image`.
                    let region = BufferRegion {
                        offset: target as usize,
                        size: width_of(self.bitness) as usize,
                    };
                    if self.image.covers(&region) {
                        let location = self.cursor;
                        self.cursor = self.cursor.wrapping_add(cur_entry_size);
                        return Some(Reference { location, target });
                    }
                }
            }
            self.cursor = self.cursor.wrapping_add(cur_entry_size);
        }
    }
}

impl ReferenceReader for RelocReaderElf<'_> {
    /// `GetNext()`: the next reference, or `None` at the end.
    fn get_next(&mut self) -> Option<Reference> {
        self.next_reference()
    }
}

/// Writes references to the reloc structs of an ELF image. The C++
/// `RelocWriterElf`.
pub struct RelocWriterElf<'a> {
    image: MutableBufferView<'a>,
    bitness: Bitness,
    target_offset_to_rva: OffsetToRvaCache<'a>,
}

impl<'a> RelocWriterElf<'a> {
    /// `RelocWriterElf(image, bitness, translator)`.
    pub fn new(
        image: MutableBufferView<'a>,
        bitness: Bitness,
        translator: &'a AddressTranslator,
    ) -> Self {
        RelocWriterElf {
            image,
            bitness,
            target_offset_to_rva: OffsetToRvaCache::new(translator),
        }
    }
}

impl ReferenceWriter for RelocWriterElf<'_> {
    /// `PutNext(ref)`: writes the target of `reference` as an RVA in its reloc
    /// struct. `r_info` is left alone. A write that does not fit in the image
    /// is skipped; the C++ `BufferView::write` checks its bounds and stops the
    /// process instead.
    fn put_next(&mut self, reference: Reference) {
        let rva = self.target_offset_to_rva.convert(reference.target);
        let location = reference.location as usize;
        match self.bitness {
            Bitness::Bit32 => {
                if self.image.can_access::<u32>(location) {
                    self.image.write::<u32>(location, rva);
                }
            }
            Bitness::Bit64 => {
                if self.image.can_access::<u64>(location) {
                    self.image.write::<u64>(location, u64::from(rva));
                }
            }
        }
        // Leave `reloc.r_info` alone.
    }
}
