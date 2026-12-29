// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/reloc_win32.{h,cc}`: the base relocation
//! table of PE files.
//!
//! The C++ `pe::RelocHeader` is `{rva_hi, size}`, two `uint32_t` values. The
//! Rust `components_affiliations_s1::type_win_pe::RelocHeader` is not
//! [`Pod`](components_signin_s1::buffer_view::Pod), so its two fields are read
//! here one by one, in native byte order.
//!
//! The C++ `BufferSource` cursors are positions in the image here. A cursor
//! that is skipped past its end stops at the end, as in the C++.

use components_signin_s1::algorithm::align_ceil;
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{
    OffsetT, Reference, ReferenceReader, ReferenceWriter, INVALID_OFFSET, OFFSET_BOUND,
};
use components_zucchini_s1::address_translator::{
    AddressTranslator, OffsetToRvaCache, RvaT, RvaToOffsetCache,
};

#[cfg(test)]
mod tests;

/// Size of `pe::RelocHeader`: `rva_hi` and `size`.
const RELOC_HEADER_SIZE: usize = 8;

/// Reads the `rva_hi` field of a `pe::RelocHeader` at `pos`.
fn read_reloc_rva_hi(image: &ConstBufferView<'_>, pos: usize) -> Option<RvaT> {
    if !image.can_access::<u32>(pos) {
        return None;
    }
    Some(image.read::<u32>(pos))
}

/// Reads the `size` field of a `pe::RelocHeader` at `pos`.
fn read_reloc_size(image: &ConstBufferView<'_>, pos: usize) -> Option<u32> {
    let field_pos = pos.checked_add(4)?;
    if !image.can_access::<u32>(field_pos) {
        return None;
    }
    Some(image.read::<u32>(field_pos))
}

/// One unit of a reloc block: a type, the location of its entry in the image,
/// and the RVA of its target. The C++ `RelocUnitWin32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelocUnitWin32 {
    pub r#type: u8,
    pub location: OffsetT,
    pub target_rva: RvaT,
}

impl RelocUnitWin32 {
    /// `RelocUnitWin32(type, location, target_rva)`.
    pub fn new(r#type: u8, location: OffsetT, target_rva: RvaT) -> Self {
        RelocUnitWin32 {
            r#type,
            location,
            target_rva,
        }
    }
}

/// Reads the units of a base relocation table, in order. The C++
/// `RelocRvaReaderWin32`.
pub struct RelocRvaReaderWin32<'a> {
    image: ConstBufferView<'a>,
    /// The end of the range that the reader may read, `end_it_` of the C++.
    end: usize,
    /// The cursor of the current reloc block, `cur_reloc_units_` of the C++.
    cur_pos: usize,
    cur_end: usize,
    /// High-order bits (12-31) for all relocs of the current reloc block.
    rva_hi_bits: RvaT,
}

impl<'a> RelocRvaReaderWin32<'a> {
    /// The size of one reloc unit, `kRelocUnitSize`.
    pub const RELOC_UNIT_SIZE: usize = 2;

    /// `FindRelocBlocks(image, reloc_region, reloc_block_offsets)`: parses the
    /// reloc data of `image` at `reloc_region`, and writes the offset of each
    /// reloc block to `reloc_block_offsets`. Returns true on success. On failure
    /// `reloc_block_offsets` is left in an undetermined state.
    ///
    /// The C++ `CHECK_LT(reloc_region.size, kOffsetBound)` is a `false` result
    /// here, as is a region that is not covered by `image`.
    pub fn find_reloc_blocks(
        image: ConstBufferView<'_>,
        reloc_region: BufferRegion,
        reloc_block_offsets: &mut Vec<OffsetT>,
    ) -> bool {
        if reloc_region.size >= OFFSET_BOUND as usize || !image.covers(&reloc_region) {
            return false;
        }
        reloc_block_offsets.clear();
        let mut pos = reloc_region.offset;
        let mut remaining = reloc_region.size;
        while remaining >= RELOC_HEADER_SIZE {
            let Ok(block_offset) = OffsetT::try_from(pos) else {
                return false;
            };
            reloc_block_offsets.push(block_offset);
            let Some(size) = read_reloc_size(&image, pos) else {
                return false;
            };
            let size = size as usize;
            // `size` must be aligned to 4 bytes.
            if size < RELOC_HEADER_SIZE || !size.is_multiple_of(4) || size > remaining {
                return false;
            }
            pos += size;
            remaining -= size;
        }
        remaining == 0 // Fail if trailing data exist.
    }

    /// `RelocRvaReaderWin32(image, reloc_region, reloc_block_offsets, lo, hi)`.
    /// `reloc_block_offsets` should be precomputed from
    /// [`Self::find_reloc_blocks`].
    ///
    /// # Panics
    ///
    /// Panics if `lo` is after `hi`.
    pub fn new(
        image: ConstBufferView<'a>,
        reloc_region: BufferRegion,
        reloc_block_offsets: &[OffsetT],
        lo: OffsetT,
        hi: OffsetT,
    ) -> Self {
        assert!(lo <= hi, "lo is after hi");
        let lo = reloc_region.inclusive_clamp(lo as usize);
        let hi = reloc_region.inclusive_clamp(hi as usize).min(image.size());
        let end = hi;
        let mut reader = RelocRvaReaderWin32 {
            image,
            end,
            // By default, GetNext() produces empty output.
            cur_pos: end,
            cur_end: end,
            rva_hi_bits: 0,
        };
        if reloc_block_offsets.is_empty() {
            return reader;
        }

        // Find the block that contains `lo`.
        let block_index = reloc_block_offsets.partition_point(|&o| o as usize <= lo);
        if block_index == 0 {
            // The C++ DCHECKs that `lo` is in a block.
            debug_assert!(false, "lo is before the first reloc block");
            return reader;
        }
        let block_begin = reloc_block_offsets[block_index - 1] as usize;

        // Initialize `cur_reloc_units_` and `rva_hi_bits_`.
        if !reader.load_reloc_block(block_begin) {
            return reader; // Nothing left.
        }

        // Skip `cur_reloc_units_` to `lo`, truncating up.
        if lo > reader.cur_pos {
            let delta = align_ceil(lo - reader.cur_pos, Self::RELOC_UNIT_SIZE);
            // Okay if this empties `cur_reloc_units_`.
            reader.skip_units(delta);
        }
        reader
    }

    /// Successively visits and returns the data of each reloc unit, or `None`
    /// when all reloc units are found.
    pub fn get_next(&mut self) -> Option<RelocUnitWin32> {
        // "Outer loop" to find non-empty reloc block.
        while self.cur_end.saturating_sub(self.cur_pos) < Self::RELOC_UNIT_SIZE {
            if !self.load_reloc_block(self.cur_end) {
                return None;
            }
        }
        if self.end.saturating_sub(self.cur_pos) < Self::RELOC_UNIT_SIZE {
            return None;
        }

        // "Inner loop" to extract single reloc unit.
        let location = self.cur_pos;
        if !self.image.can_access::<u16>(location) {
            return None;
        }
        let entry = self.image.read::<u16>(location);
        let r#type = (entry >> 12) as u8;
        let rva = self.rva_hi_bits.wrapping_add(u32::from(entry & 0xFFF));
        if !self.skip_units(Self::RELOC_UNIT_SIZE) {
            return None;
        }
        Some(RelocUnitWin32::new(
            r#type,
            OffsetT::try_from(location).ok()?,
            rva,
        ))
    }

    /// Advances the unit cursor by `n` bytes. As the C++ `BufferSource::Skip`,
    /// moves the cursor to the end and returns false if fewer bytes remain.
    fn skip_units(&mut self, n: usize) -> bool {
        if n > self.cur_end.saturating_sub(self.cur_pos) {
            self.cur_pos = self.cur_end;
            return false;
        }
        self.cur_pos += n;
        true
    }

    /// Assuming that `block_begin` is the beginning of a reloc block, loads
    /// `rva_hi_bits` and assigns the cursor to the units of the block,
    /// truncated by `end`. Returns true if reloc data are available for read.
    fn load_reloc_block(&mut self, block_begin: usize) -> bool {
        // Need enough data for `pe::RelocHeader` and at least one reloc unit.
        let Some(remaining) = self.end.checked_sub(block_begin) else {
            return false;
        };
        if remaining < RELOC_HEADER_SIZE + Self::RELOC_UNIT_SIZE {
            return false;
        }
        let Some(rva_hi) = read_reloc_rva_hi(&self.image, block_begin) else {
            return false;
        };
        self.rva_hi_bits = rva_hi;
        let Some(block_size) = read_reloc_size(&self.image, block_begin) else {
            return false;
        };
        let block_size = block_size as usize;
        if block_size < RELOC_HEADER_SIZE {
            return false;
        }
        if !(block_size - RELOC_HEADER_SIZE).is_multiple_of(Self::RELOC_UNIT_SIZE) {
            return false;
        }
        // The C++ view has `block_size` bytes; here it stops at the image end.
        self.cur_pos = block_begin;
        self.cur_end = block_begin
            .saturating_add(block_size)
            .min(self.image.size());
        self.skip_units(RELOC_HEADER_SIZE); // Always succeeds.
        true
    }
}

/// Reads the reloc units of a base relocation table, and emits the references
/// of one reloc type. The C++ `RelocReaderWin32`.
pub struct RelocReaderWin32<'a> {
    reloc_rva_reader: RelocRvaReaderWin32<'a>,
    /// `uint16_t` to simplify shifting (<< 12).
    reloc_type: u16,
    /// The exclusive upper bound of reloc target offsets, taking account of the
    /// widths of targets (which are abs32 References).
    offset_bound: OffsetT,
    entry_rva_to_offset: RvaToOffsetCache<'a>,
}

impl<'a> RelocReaderWin32<'a> {
    /// `RelocReaderWin32(reloc_rva_reader, reloc_type, offset_bound,
    /// translator)`.
    pub fn new(
        reloc_rva_reader: RelocRvaReaderWin32<'a>,
        reloc_type: u16,
        offset_bound: OffsetT,
        translator: &'a AddressTranslator,
    ) -> Self {
        RelocReaderWin32 {
            reloc_rva_reader,
            reloc_type,
            offset_bound,
            entry_rva_to_offset: RvaToOffsetCache::new(translator),
        }
    }
}

impl ReferenceReader for RelocReaderWin32<'_> {
    /// `GetNext()`: the next reference, or `None` at the end.
    fn get_next(&mut self) -> Option<Reference> {
        while let Some(unit) = self.reloc_rva_reader.get_next() {
            if u16::from(unit.r#type) != self.reloc_type {
                continue;
            }
            let target = self.entry_rva_to_offset.convert(unit.target_rva);
            if target == INVALID_OFFSET {
                continue;
            }
            // Ensure that `target` (abs32 reference) lies entirely within the
            // image.
            if target >= self.offset_bound {
                continue;
            }
            return Some(Reference {
                location: unit.location,
                target,
            });
        }
        None
    }
}

/// Writes references to the reloc units of a base relocation table. The C++
/// `RelocWriterWin32`.
pub struct RelocWriterWin32<'a> {
    reloc_type: u16,
    image: MutableBufferView<'a>,
    reloc_region: BufferRegion,
    reloc_block_offsets: &'a [OffsetT],
    target_offset_to_rva: OffsetToRvaCache<'a>,
}

impl<'a> RelocWriterWin32<'a> {
    /// `RelocWriterWin32(reloc_type, image, reloc_region, reloc_block_offsets,
    /// translator)`.
    pub fn new(
        reloc_type: u16,
        image: MutableBufferView<'a>,
        reloc_region: BufferRegion,
        reloc_block_offsets: &'a [OffsetT],
        translator: &'a AddressTranslator,
    ) -> Self {
        RelocWriterWin32 {
            reloc_type,
            image,
            reloc_region,
            reloc_block_offsets,
            target_offset_to_rva: OffsetToRvaCache::new(translator),
        }
    }
}

impl ReferenceWriter for RelocWriterWin32<'_> {
    /// `PutNext(ref)`: writes the low 12 bits of the target RVA and the reloc
    /// type to the reloc unit at `ref.location`. If the target RVA is not in
    /// the block of the unit, nothing is written. The C++ logs an error there,
    /// which is not written here.
    fn put_next(&mut self, reference: Reference) {
        debug_assert!(reference.location as usize >= self.reloc_region.lo());
        debug_assert!((reference.location as usize) < self.reloc_region.hi());
        let location = reference.location as usize;
        let block_index = self
            .reloc_block_offsets
            .partition_point(|&o| o as usize <= location);
        if block_index == 0 {
            return;
        }
        let block_begin = self.reloc_block_offsets[block_index - 1] as usize;
        let Some(rva_hi_bits) = read_reloc_rva_hi(&self.image.as_const(), block_begin) else {
            return;
        };

        let target_rva = self.target_offset_to_rva.convert(reference.target);
        let rva_lo_bits = target_rva.wrapping_sub(rva_hi_bits) & 0xFFF;
        if target_rva != rva_hi_bits.wrapping_add(rva_lo_bits) {
            return; // The C++ logs "Invalid RVA".
        }
        if !self.image.can_access::<u16>(location) {
            return;
        }
        let entry = rva_lo_bits | (u32::from(self.reloc_type) << 12);
        self.image.write::<u16>(location, entry as u16);
    }
}
