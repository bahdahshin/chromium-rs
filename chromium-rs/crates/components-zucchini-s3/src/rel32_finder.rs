// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/rel32_finder.{h,cc}`.
//!
//! [`Abs32GapFinder`] visits the parts of a region that lie outside abs32
//! references. The [`Rel32Finder`] trait scans a region for rel32 references
//! of one architecture: [`Rel32FinderX86`], [`Rel32FinderX64`],
//! [`Rel32FinderAArch32`] and [`Rel32FinderAArch64`] implement it. A caller
//! loops over the gaps, calls `set_region()`, then `find_next()`, and calls
//! `accept()` for each reference it keeps.
//!
//! ## Differences from the C++
//!
//! - A region is a [`BufferRegion`] (offset and size within the image), not a
//!   view. [`Abs32GapFinder::gap`] returns the gap in the same form.
//! - The C++ base class `Rel32Finder` with a virtual `Scan()` is the
//!   [`Rel32Finder`] trait. Its required method `scan()` is the virtual
//!   `Scan()`, and the other methods are provided.
//! - Positions are `usize` cursors. The C++ `DCHECK`s are `debug_assert!`s.
//!   Where the C++ compares a signed `end - cursor >= N`, this uses the
//!   equivalent `cursor + N <= end`, which cannot underflow.
//! - Byte reads from the image use a non-panicking helper, but every read is
//!   inside the region, so it never returns the fallback value.

use std::collections::VecDeque;

use components_signin_s1::algorithm::{increment_for_align_ceil2, increment_for_align_ceil4};
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView};
use components_signin_s1::image_utils::{OffsetT, INVALID_OFFSET};
use components_zucchini_s1::address_translator::{
    AddressTranslator, OffsetToRvaCache, RvaT, INVALID_RVA,
};

use crate::arm_utils::{
    get_thumb2_instruction_size, AArch32AddrType, AArch32Rel32Translator, AArch64AddrType,
    AArch64Rel32Translator, ArmAddrType,
};

/// Converts a position in the image to an `OffsetT`. A position that does not
/// fit is `INVALID_OFFSET`.
fn to_offset(pos: usize) -> OffsetT {
    OffsetT::try_from(pos).unwrap_or(INVALID_OFFSET)
}

/// Alternatives for where to continue the next scan when a rel32 reference is
/// found. `None` means that no rel32 references remain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextIterators {
    /// The next position if the caller does not call `accept()`.
    pub reject: Option<usize>,
    /// The next position if the caller calls `accept()`.
    pub accept: Option<usize>,
}

impl NextIterators {
    /// The result of a scan that finds nothing.
    pub const NONE: NextIterators = NextIterators {
        reject: None,
        accept: None,
    };
}

/// A class to visit non-empty contiguous gaps in a region that lie outside of
/// abs32 locations, each with a body that spans `abs32_width` bytes.
///
/// For example, given `region = [4, 26)`, `abs32_locations = {2, 6, 15, 20,
/// 27}` and `abs32_width = 4`, the gaps are `[10, 15)`, `[19, 20)` and `[24,
/// 26)`.
#[derive(Clone, Copy)]
pub struct Abs32GapFinder<'a> {
    image: ConstBufferView<'a>,
    region_end: usize,
    cur_lo: usize,
    abs32_locations: &'a VecDeque<OffsetT>,
    abs32_cur: usize,
    abs32_width: usize,
    gap: BufferRegion,
}

impl<'a> Abs32GapFinder<'a> {
    /// `abs32_locations` is a sorted list of non-overlapping abs32 locations in
    /// `image`, each spanning `abs32_width` bytes. Gaps are searched in
    /// `region`, which must be inside `image`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `abs32_width` is zero, or if `region` is not
    /// inside `image`.
    pub fn new(
        image: ConstBufferView<'a>,
        region: BufferRegion,
        abs32_locations: &'a VecDeque<OffsetT>,
        abs32_width: usize,
    ) -> Self {
        debug_assert!(abs32_width > 0);
        debug_assert!(region.fits_in(image.size()));
        // Find the first |abs32_cur| with |abs32_cur >= region.lo()|.
        let abs32_cur =
            abs32_locations.partition_point(|&location| (location as usize) < region.lo());
        // Find lower boundary, accounting for the possibility that the previous
        // abs32 location may straddle across |region.lo()|.
        let mut cur_lo = region.lo();
        if let Some(&prev) = abs32_cur
            .checked_sub(1)
            .and_then(|index| abs32_locations.get(index))
        {
            cur_lo = cur_lo.max(prev as usize + abs32_width);
        }
        Abs32GapFinder {
            image,
            region_end: region.hi(),
            cur_lo,
            abs32_locations,
            abs32_cur,
            abs32_width,
            gap: BufferRegion::default(),
        }
    }

    /// Searches for the next available gap, and returns successfulness.
    ///
    /// # Panics
    ///
    /// Panics if two abs32 locations overlap (`CHECK` in C++), since the gap
    /// between them would then have a negative size.
    pub fn find_next(&mut self) -> bool {
        // Iterate over the abs32 locations from |abs32_cur| and emit gaps.
        while let Some(&location) = self.abs32_locations.get(self.abs32_cur) {
            let hi = location as usize;
            if hi >= self.region_end {
                break;
            }
            // The C++ builds the gap with `FromRange(cur_lo, hi)`, which CHECKs
            // that `cur_lo <= hi`. That fails only if the locations overlap.
            assert!(self.cur_lo <= hi, "abs32 locations overlap");
            self.gap = BufferRegion {
                offset: self.cur_lo,
                size: hi - self.cur_lo,
            };
            self.cur_lo = hi + self.abs32_width;
            self.abs32_cur += 1;
            if self.gap.size != 0 {
                return true;
            }
        }
        // Emit final gap.
        if self.cur_lo < self.region_end {
            self.gap = BufferRegion {
                offset: self.cur_lo,
                size: self.region_end - self.cur_lo,
            };
            self.cur_lo = self.region_end;
            return true;
        }
        false
    }

    /// Returns the cached gap from the last successful `find_next()`, as an
    /// offset and size within the image.
    pub fn gap(&self) -> BufferRegion {
        self.gap
    }

    /// The image that the gaps are in.
    pub fn image(&self) -> ConstBufferView<'a> {
        self.image
    }
}

/// The state that all rel32 finders share (`Rel32Finder` in C++).
pub struct Rel32FinderBase<'a> {
    image: ConstBufferView<'a>,
    offset_to_rva: OffsetToRvaCache<'a>,
    region_lo: usize,
    region_hi: usize,
    accept_it: Option<usize>,
}

impl<'a> Rel32FinderBase<'a> {
    fn new(image: ConstBufferView<'a>, translator: &'a AddressTranslator) -> Self {
        Rel32FinderBase {
            image,
            offset_to_rva: OffsetToRvaCache::new(translator),
            region_lo: 0,
            region_hi: 0,
            accept_it: None,
        }
    }

    fn region(&self) -> BufferRegion {
        BufferRegion {
            offset: self.region_lo,
            size: self.region_hi.saturating_sub(self.region_lo),
        }
    }

    /// The byte at `pos`, or zero if `pos` is outside the image. Callers only
    /// read inside the region, so the zero is never used.
    fn byte(&self, pos: usize) -> u8 {
        self.image.as_span().get(pos).copied().unwrap_or(0)
    }
}

/// A scanner of one architecture for rel32 references.
///
/// Implementors provide the state, the architecture-specific `scan()` and the
/// cached result. The other methods are the same for every architecture.
pub trait Rel32Finder<'a> {
    /// The result of the last successful `find_next()`.
    type Rel32: Clone;

    /// The shared state.
    fn base(&self) -> &Rel32FinderBase<'a>;

    /// The shared state, mutably.
    fn base_mut(&mut self) -> &mut Rel32FinderBase<'a>;

    /// Detects and extracts an architecture-specific rel32 reference in
    /// `region`. For each one found, the implementation caches the result
    /// (see `get_rel32()`). Returns where to continue the scan. Returns
    /// `NextIterators::NONE` if no rel32 reference is found.
    fn scan(&mut self, region: BufferRegion) -> NextIterators;

    /// Returns the cached result from the last successful `find_next()`.
    fn get_rel32(&self) -> &Self::Rel32;

    /// Assigns the scan `region` for rel32 references to enable `find_next()`.
    fn set_region(&mut self, region: BufferRegion) {
        let base = self.base_mut();
        base.region_lo = region.lo();
        base.region_hi = region.hi();
        base.accept_it = Some(region.lo());
    }

    /// The part of the region that has not been scanned yet.
    fn region(&self) -> BufferRegion {
        self.base().region()
    }

    /// Where the next `accept()` continues.
    fn accept_it(&self) -> Option<usize> {
        self.base().accept_it
    }

    /// Scans for the next rel32 reference, and returns whether any is found.
    /// The result is then available from `get_rel32()`.
    fn find_next(&mut self) -> bool {
        let region = self.region();
        let next_iters = self.scan(region);
        match next_iters.reject {
            None => {
                // Nothing remains: move to the end of the region.
                let base = self.base_mut();
                base.region_lo = base.region_hi;
                false
            }
            Some(reject) => {
                let base = self.base_mut();
                base.region_lo = reject;
                base.accept_it = next_iters.accept;
                true
            }
        }
    }

    /// Keeps the reference found by the last `find_next()`, so the next call
    /// skips it.
    fn accept(&mut self) {
        if let Some(accept_it) = self.base().accept_it {
            self.base_mut().region_lo = accept_it;
        }
    }
}

/// The result of an Intel (X86 or X64) rel32 scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rel32IntelResult {
    pub location: OffsetT,
    pub target_rva: RvaT,
    /// Some references must have their target in the same section as their
    /// location. This relaxes that constraint, which is used to reject rel32
    /// reference candidates heuristically.
    pub can_point_outside_section: bool,
}

/// Parsing for X86 or X64: a naive scan for opcodes that have rel32 as an
/// argument, which disregards instruction alignment.
pub struct Rel32FinderIntel<'a> {
    base: Rel32FinderBase<'a>,
    rel32: Rel32IntelResult,
}

impl<'a> Rel32FinderIntel<'a> {
    fn new(image: ConstBufferView<'a>, translator: &'a AddressTranslator) -> Self {
        Rel32FinderIntel {
            base: Rel32FinderBase::new(image, translator),
            rel32: Rel32IntelResult {
                location: INVALID_OFFSET,
                target_rva: INVALID_RVA,
                can_point_outside_section: false,
            },
        }
    }

    /// Helper for scans that also assigns `rel32`.
    fn set_result(
        &mut self,
        cursor: usize,
        opcode_size: usize,
        can_point_outside_section: bool,
    ) -> NextIterators {
        let location_pos = cursor + opcode_size;
        let location = to_offset(location_pos);
        let location_rva = self.base.offset_to_rva.convert(location);
        debug_assert_ne!(location_rva, INVALID_RVA);
        let disp = self.base.image.read::<u32>(location_pos);
        let target_rva = location_rva.wrapping_add(4).wrapping_add(disp);
        self.rel32 = Rel32IntelResult {
            location,
            target_rva,
            can_point_outside_section,
        };
        NextIterators {
            reject: Some(cursor + 1),
            accept: Some(cursor + opcode_size + 4),
        }
    }

    fn scan_x86(&mut self, region: BufferRegion) -> NextIterators {
        let end = region.hi();
        let mut cursor = region.lo();
        while cursor < end {
            // Heuristic rel32 detection by looking for opcodes that use them.
            if cursor + 5 <= end {
                let b0 = self.base.byte(cursor);
                if b0 == 0xE8 || b0 == 0xE9 {
                    // JMP rel32; CALL rel32
                    return self.set_result(cursor, 1, false);
                }
            }
            if cursor + 6 <= end
                && self.base.byte(cursor) == 0x0F
                && (self.base.byte(cursor + 1) & 0xF0) == 0x80
            {
                // Jcc long form
                return self.set_result(cursor, 2, false);
            }
            cursor += 1;
        }
        NextIterators::NONE
    }

    fn scan_x64(&mut self, region: BufferRegion) -> NextIterators {
        let end = region.hi();
        let mut cursor = region.lo();
        while cursor < end {
            // Heuristic rel32 detection by looking for opcodes that use them.
            if cursor + 5 <= end {
                let b0 = self.base.byte(cursor);
                if b0 == 0xE8 || b0 == 0xE9 {
                    // JMP rel32; CALL rel32
                    return self.set_result(cursor, 1, false);
                }
            }
            if cursor + 6 <= end {
                let b0 = self.base.byte(cursor);
                let b1 = self.base.byte(cursor + 1);
                if b0 == 0x0F && (b1 & 0xF0) == 0x80 {
                    // Jcc long form
                    return self.set_result(cursor, 2, false);
                } else if (b0 == 0xFF && (b1 == 0x15 || b1 == 0x25))
                    || ((b0 == 0x89 || b0 == 0x8B || b0 == 0x8D) && (b1 & 0xC7) == 0x05)
                {
                    // 6-byte instructions:
                    // [2-byte opcode] [disp32]:
                    //  Opcode
                    //   FF 15: CALL QWORD PTR [rip+disp32]
                    //   FF 25: JMP  QWORD PTR [rip+disp32]
                    //
                    // [1-byte opcode] [ModR/M] [disp32]:
                    //  Opcode
                    //   89: MOV DWORD PTR [rip+disp32],reg
                    //   8B: MOV reg,DWORD PTR [rip+disp32]
                    //   8D: LEA reg,[rip+disp32]
                    //  ModR/M : MMRRRMMM
                    //   MM = 00 & MMM = 101 => rip+disp32
                    //   RRR: selects reg operand from [eax|ecx|...|edi]
                    return self.set_result(cursor, 2, true);
                }
            }
            cursor += 1;
        }
        NextIterators::NONE
    }
}

/// X86 instructions.
pub struct Rel32FinderX86<'a>(Rel32FinderIntel<'a>);

impl<'a> Rel32FinderX86<'a> {
    /// The constructor. `translator` must outlive the finder.
    pub fn new(image: ConstBufferView<'a>, translator: &'a AddressTranslator) -> Self {
        Rel32FinderX86(Rel32FinderIntel::new(image, translator))
    }
}

impl<'a> Rel32Finder<'a> for Rel32FinderX86<'a> {
    type Rel32 = Rel32IntelResult;

    fn base(&self) -> &Rel32FinderBase<'a> {
        &self.0.base
    }

    fn base_mut(&mut self) -> &mut Rel32FinderBase<'a> {
        &mut self.0.base
    }

    fn scan(&mut self, region: BufferRegion) -> NextIterators {
        self.0.scan_x86(region)
    }

    fn get_rel32(&self) -> &Rel32IntelResult {
        &self.0.rel32
    }
}

/// X64 instructions.
pub struct Rel32FinderX64<'a>(Rel32FinderIntel<'a>);

impl<'a> Rel32FinderX64<'a> {
    /// The constructor. `translator` must outlive the finder.
    pub fn new(image: ConstBufferView<'a>, translator: &'a AddressTranslator) -> Self {
        Rel32FinderX64(Rel32FinderIntel::new(image, translator))
    }
}

impl<'a> Rel32Finder<'a> for Rel32FinderX64<'a> {
    type Rel32 = Rel32IntelResult;

    fn base(&self) -> &Rel32FinderBase<'a> {
        &self.0.base
    }

    fn base_mut(&mut self) -> &mut Rel32FinderBase<'a> {
        &mut self.0.base
    }

    fn scan(&mut self, region: BufferRegion) -> NextIterators {
        self.0.scan_x64(region)
    }

    fn get_rel32(&self) -> &Rel32IntelResult {
        &self.0.rel32
    }
}

/// The result of an ARM (AArch32 or AArch64) rel32 scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rel32ArmResult<T> {
    pub location: OffsetT,
    pub target_rva: RvaT,
    pub type_: T,
}

/// Base class for ARM (AArch32 and AArch64) instructions.
pub struct Rel32FinderArm<'a, T: ArmAddrType> {
    base: Rel32FinderBase<'a>,
    rel32: Rel32ArmResult<T>,
}

impl<'a, T: ArmAddrType> Rel32FinderArm<'a, T> {
    fn new(image: ConstBufferView<'a>, translator: &'a AddressTranslator) -> Self {
        Rel32FinderArm {
            base: Rel32FinderBase::new(image, translator),
            rel32: Rel32ArmResult {
                location: INVALID_OFFSET,
                target_rva: INVALID_OFFSET,
                type_: T::NONE,
            },
        }
    }

    /// Helper for `scan*()` that also assigns `rel32`.
    fn set_result(
        &mut self,
        result: Rel32ArmResult<T>,
        cursor: usize,
        instr_size: usize,
    ) -> NextIterators {
        self.rel32 = result;
        let next = cursor + instr_size;
        NextIterators {
            reject: Some(next),
            accept: Some(next),
        }
    }

    /// `set_result()` for the end of a scan.
    fn set_empty_result(&mut self) -> NextIterators {
        self.rel32 = Rel32ArmResult {
            location: INVALID_OFFSET,
            target_rva: INVALID_OFFSET,
            type_: T::NONE,
        };
        NextIterators::NONE
    }
}

/// AArch32 instructions.
pub struct Rel32FinderAArch32<'a> {
    arm: Rel32FinderArm<'a, AArch32AddrType>,
    /// Whether the segment is in THUMB2 mode or ARM mode. In general this can
    /// change throughout a section. However, currently this is assumed
    /// constant for an entire section.
    is_thumb2: bool,
}

impl<'a> Rel32FinderAArch32<'a> {
    /// The constructor. `translator` must outlive the finder.
    pub fn new(
        image: ConstBufferView<'a>,
        translator: &'a AddressTranslator,
        is_thumb2: bool,
    ) -> Self {
        Rel32FinderAArch32 {
            arm: Rel32FinderArm::new(image, translator),
            is_thumb2,
        }
    }

    /// Rel32 extraction, assuming the segment is in ARM mode.
    fn scan_a32(&mut self, region: BufferRegion) -> NextIterators {
        // Guard against alignment potentially causing |cursor > region.end()|.
        if region.size < 4 {
            return self.arm.set_empty_result();
        }
        let end = region.hi();
        let mut cursor = region.lo();
        cursor += increment_for_align_ceil4(cursor) as usize;
        while cursor + 4 <= end {
            let offset = to_offset(cursor);
            let image = self.arm.base.image;
            let instr_rva = self.arm.base.offset_to_rva.convert(offset);
            let code32 = AArch32Rel32Translator::fetch_arm_code32(image, offset);
            let mut target_rva = INVALID_RVA;
            if AArch32Rel32Translator::read_a24(instr_rva, code32, &mut target_rva) {
                return self.arm.set_result(
                    Rel32ArmResult {
                        location: offset,
                        target_rva,
                        type_: AArch32AddrType::A24,
                    },
                    cursor,
                    4,
                );
            }
            cursor += 4;
        }
        self.arm.set_empty_result()
    }

    /// Rel32 extraction, assuming the segment is in THUMB2 mode.
    fn scan_t32(&mut self, region: BufferRegion) -> NextIterators {
        // Guard against alignment potentially causing |cursor > region.end()|.
        if region.size < 2 {
            return self.arm.set_empty_result();
        }
        let end = region.hi();
        let mut cursor = region.lo();
        cursor += increment_for_align_ceil2(cursor) as usize;
        while cursor + 2 <= end {
            let offset = to_offset(cursor);
            let image = self.arm.base.image;
            let instr_rva = self.arm.base.offset_to_rva.convert(offset);
            let code16 = AArch32Rel32Translator::fetch_thumb2_code16(image, offset);
            let instr_size = get_thumb2_instruction_size(code16);
            let mut target_rva = INVALID_RVA;
            let mut addr_type = AArch32AddrType::NONE;
            if instr_size == 2 {
                // 16-bit THUMB2 instruction.
                if AArch32Rel32Translator::read_t8(instr_rva, code16, &mut target_rva) {
                    addr_type = AArch32AddrType::T8;
                } else if AArch32Rel32Translator::read_t11(instr_rva, code16, &mut target_rva) {
                    addr_type = AArch32AddrType::T11;
                }
            } else if cursor + 4 <= end {
                // 32-bit THUMB2 instruction.
                let code32 = AArch32Rel32Translator::fetch_thumb2_code32(image, offset);
                if AArch32Rel32Translator::read_t20(instr_rva, code32, &mut target_rva) {
                    addr_type = AArch32AddrType::T20;
                } else if AArch32Rel32Translator::read_t24(instr_rva, code32, &mut target_rva) {
                    addr_type = AArch32AddrType::T24;
                }
            }
            if addr_type != AArch32AddrType::NONE {
                return self.arm.set_result(
                    Rel32ArmResult {
                        location: offset,
                        target_rva,
                        type_: addr_type,
                    },
                    cursor,
                    instr_size,
                );
            }
            cursor += instr_size;
        }
        self.arm.set_empty_result()
    }
}

impl<'a> Rel32Finder<'a> for Rel32FinderAArch32<'a> {
    type Rel32 = Rel32ArmResult<AArch32AddrType>;

    fn base(&self) -> &Rel32FinderBase<'a> {
        &self.arm.base
    }

    fn base_mut(&mut self) -> &mut Rel32FinderBase<'a> {
        &mut self.arm.base
    }

    fn scan(&mut self, region: BufferRegion) -> NextIterators {
        if self.is_thumb2 {
            self.scan_t32(region)
        } else {
            self.scan_a32(region)
        }
    }

    fn get_rel32(&self) -> &Rel32ArmResult<AArch32AddrType> {
        &self.arm.rel32
    }
}

/// AArch64 instructions.
pub struct Rel32FinderAArch64<'a> {
    arm: Rel32FinderArm<'a, AArch64AddrType>,
}

impl<'a> Rel32FinderAArch64<'a> {
    /// The constructor. `translator` must outlive the finder.
    pub fn new(image: ConstBufferView<'a>, translator: &'a AddressTranslator) -> Self {
        Rel32FinderAArch64 {
            arm: Rel32FinderArm::new(image, translator),
        }
    }
}

impl<'a> Rel32Finder<'a> for Rel32FinderAArch64<'a> {
    type Rel32 = Rel32ArmResult<AArch64AddrType>;

    fn base(&self) -> &Rel32FinderBase<'a> {
        &self.arm.base
    }

    fn base_mut(&mut self) -> &mut Rel32FinderBase<'a> {
        &mut self.arm.base
    }

    fn scan(&mut self, region: BufferRegion) -> NextIterators {
        // Guard against alignment potentially causing |cursor > region.end()|.
        if region.size < 4 {
            return self.arm.set_empty_result();
        }
        let end = region.hi();
        let mut cursor = region.lo();
        cursor += increment_for_align_ceil4(cursor) as usize;
        while cursor + 4 <= end {
            let offset = to_offset(cursor);
            let image = self.arm.base.image;
            // For simplicity we assume RVA fits within 32-bits.
            let instr_rva = self.arm.base.offset_to_rva.convert(offset);
            let code32 = AArch64Rel32Translator::fetch_code32(image, offset);
            let mut target_rva = INVALID_RVA;
            let type_ = if AArch64Rel32Translator::read_immd14(instr_rva, code32, &mut target_rva) {
                AArch64AddrType::Immd14
            } else if AArch64Rel32Translator::read_immd19(instr_rva, code32, &mut target_rva) {
                AArch64AddrType::Immd19
            } else if AArch64Rel32Translator::read_immd26(instr_rva, code32, &mut target_rva) {
                AArch64AddrType::Immd26
            } else {
                AArch64AddrType::NoAddr
            };
            if type_ != AArch64AddrType::NoAddr {
                return self.arm.set_result(
                    Rel32ArmResult {
                        location: offset,
                        target_rva,
                        type_,
                    },
                    cursor,
                    4,
                );
            }
            cursor += 4;
        }
        self.arm.set_empty_result()
    }

    fn get_rel32(&self) -> &Rel32ArmResult<AArch64AddrType> {
        &self.arm.rel32
    }
}

#[cfg(test)]
mod tests;
