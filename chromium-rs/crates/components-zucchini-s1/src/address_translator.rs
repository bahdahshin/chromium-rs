// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/address_translator.{h,cc}`.
//!
//! `AddressTranslator` translates between offsets in an image and RVAs. The
//! `OffsetToRvaCache` and `RvaToOffsetCache` adaptors keep the last `Unit` that
//! was found, for clustered queries.
//!
//! `Initialize` sorts with stable sorts. Where the C++ uses `std::ranges::sort`,
//! the order of equal keys is not specified there. It matters only for `Unit`s
//! with an empty offset range that start at the same offset.

use std::cell::Cell;

use components_signin_s1::algorithm::{range_covers, range_is_bounded};
use components_signin_s1::image_utils::{OffsetT, INVALID_OFFSET, OFFSET_BOUND};

/// `rva_t`: a Virtual Address relative to some base address.
pub type RvaT = u32;

/// `kRvaBound`: the bound of a valid RVA. Equal to `kOffsetBound`.
pub const RVA_BOUND: RvaT = RvaT::MAX / 2;

/// `kInvalidRva`: an RVA that is never valid.
pub const INVALID_RVA: RvaT = RvaT::MAX - 1;

/// A basic unit for address translation, roughly maps to a section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Unit {
    pub offset_begin: OffsetT,
    pub offset_size: OffsetT,
    pub rva_begin: RvaT,
    pub rva_size: RvaT,
}

impl Unit {
    /// `offset_end()`. Wraps like the unsigned sum in C++.
    pub fn offset_end(&self) -> OffsetT {
        self.offset_begin.wrapping_add(self.offset_size)
    }

    /// `rva_end()`. Wraps like the unsigned sum in C++.
    pub fn rva_end(&self) -> RvaT {
        self.rva_begin.wrapping_add(self.rva_size)
    }

    /// `IsEmpty()`. `rva_size == 0` means the unit has been trimmed to nothing.
    pub fn is_empty(&self) -> bool {
        self.rva_size == 0
    }

    /// `CoversOffset()`.
    pub fn covers_offset(&self, offset: OffsetT) -> bool {
        range_covers(self.offset_begin, self.offset_size, offset)
    }

    /// `CoversRva()`.
    pub fn covers_rva(&self, rva: RvaT) -> bool {
        range_covers(self.rva_begin, self.rva_size, rva)
    }

    /// `CoversDanglingRva()`.
    pub fn covers_dangling_rva(&self, rva: RvaT) -> bool {
        self.covers_rva(rva) && rva.wrapping_sub(self.rva_begin) >= self.offset_size
    }

    /// `OffsetToRvaUnsafe()`. Assumes a valid `offset`, which cannot be a fake
    /// offset.
    pub fn offset_to_rva_unsafe(&self, offset: OffsetT) -> RvaT {
        offset
            .wrapping_sub(self.offset_begin)
            .wrapping_add(self.rva_begin)
    }

    /// `RvaToOffsetUnsafe()`. Assumes a valid `rva`, which can be a dangling
    /// RVA.
    pub fn rva_to_offset_unsafe(&self, rva: RvaT, fake_offset_begin: OffsetT) -> OffsetT {
        let delta = rva.wrapping_sub(self.rva_begin);
        if delta < self.offset_size {
            delta.wrapping_add(self.offset_begin)
        } else {
            fake_offset_begin.wrapping_add(rva)
        }
    }

    /// `HasDanglingRva()`.
    pub fn has_dangling_rva(&self) -> bool {
        self.rva_size > self.offset_size
    }
}

/// The result of `AddressTranslator::initialize()`. Named after the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Success,
    ErrorOverflow,
    ErrorBadOverlap,
    ErrorBadOverlapDanglingRva,
    ErrorFakeOffsetBeginTooLarge,
}

/// A utility to translate between offsets and RVAs in an image.
#[derive(Debug, Default)]
pub struct AddressTranslator {
    // Storage of Units. All offset ranges are non-empty and disjoint. Likewise
    // for all RVA ranges.
    units_sorted_by_offset: Vec<Unit>,
    units_sorted_by_rva: Vec<Unit>,
    // Conversion factor to translate between dangling RVAs and fake offsets.
    fake_offset_begin: OffsetT,
}

/// An adaptor for `AddressTranslator::offset_to_rva()` that caches the last
/// `Unit` found, to reduce the number of lookups for clustered queries.
#[derive(Debug)]
pub struct OffsetToRvaCache<'a> {
    translator: &'a AddressTranslator,
    cached_unit: Cell<Option<&'a Unit>>,
}

impl<'a> OffsetToRvaCache<'a> {
    /// Embeds `translator` for use.
    pub fn new(translator: &'a AddressTranslator) -> Self {
        OffsetToRvaCache {
            translator,
            cached_unit: Cell::new(None),
        }
    }

    /// `Convert()`: the (possibly dangling) RVA of `offset`, or `INVALID_RVA`.
    pub fn convert(&self, offset: OffsetT) -> RvaT {
        if offset >= self.translator.fake_offset_begin {
            // Rely on the translator to handle this special case.
            return self.translator.offset_to_rva(offset);
        }
        if let Some(unit) = self.cached_unit.get() {
            if unit.covers_offset(offset) {
                return unit.offset_to_rva_unsafe(offset);
            }
        }
        match self.translator.offset_to_unit(offset) {
            None => INVALID_RVA,
            Some(unit) => {
                self.cached_unit.set(Some(unit));
                unit.offset_to_rva_unsafe(offset)
            }
        }
    }
}

/// An adaptor for `AddressTranslator::rva_to_offset()` that caches the last
/// `Unit` found, to reduce the number of lookups for clustered queries.
#[derive(Debug)]
pub struct RvaToOffsetCache<'a> {
    translator: &'a AddressTranslator,
    cached_unit: Cell<Option<&'a Unit>>,
}

impl<'a> RvaToOffsetCache<'a> {
    /// Embeds `translator` for use.
    pub fn new(translator: &'a AddressTranslator) -> Self {
        RvaToOffsetCache {
            translator,
            cached_unit: Cell::new(None),
        }
    }

    /// `IsValid()`: whether `rva` maps to some offset, possibly a fake one.
    pub fn is_valid(&self, rva: RvaT) -> bool {
        if rva == INVALID_RVA {
            return false;
        }
        if let Some(unit) = self.cached_unit.get() {
            if unit.covers_rva(rva) {
                return true;
            }
        }
        match self.translator.rva_to_unit(rva) {
            None => false,
            Some(unit) => {
                self.cached_unit.set(Some(unit));
                true
            }
        }
    }

    /// `Convert()`: the (possibly fake) offset of `rva`, or `INVALID_OFFSET`.
    pub fn convert(&self, rva: RvaT) -> OffsetT {
        let unit = match self.cached_unit.get() {
            Some(unit) if unit.covers_rva(rva) => unit,
            _ => match self.translator.rva_to_unit(rva) {
                None => return INVALID_OFFSET,
                Some(unit) => {
                    self.cached_unit.set(Some(unit));
                    unit
                }
            },
        };
        unit.rva_to_offset_unsafe(rva, self.translator.fake_offset_begin)
    }
}

impl AddressTranslator {
    /// Creates a translator with no units.
    pub fn new() -> Self {
        Self::default()
    }

    /// Consumes `units` to populate this translator. Performs consistency checks
    /// and merges overlapping `Unit`s. Returns the status of the operation.
    pub fn initialize(&mut self, mut units: Vec<Unit>) -> Status {
        for unit in &mut units {
            // Check for overflows and fail if found.
            if !range_is_bounded(unit.offset_begin, unit.offset_size, OFFSET_BOUND as usize)
                || !range_is_bounded(unit.rva_begin, unit.rva_size, RVA_BOUND as usize)
            {
                return Status::ErrorOverflow;
            }
            // If `rva_size < offset_size`: Just shrink `offset_size` to accommodate.
            unit.offset_size = unit.offset_size.min(unit.rva_size);
            // Now `rva_size >= offset_size`. Note that `rva_size > offset_size` is
            // allowed; these lead to dangling RVA.
        }

        // Remove all empty units.
        units.retain(|unit| !unit.is_empty());

        // Sort `units` by RVA, then uniquefy.
        units.sort_by_key(|unit| (unit.rva_begin, unit.rva_size));
        units.dedup();

        // Scan for RVA range overlaps, validate, and merge wherever possible.
        if units.len() > 1 {
            // `slow` stays behind and holds the Unit that absorbs all overlapping
            // (or tangent if suitable) Units. `fast` explores new Units as
            // candidates for consistency checks and potential merge into `slow`.
            let mut slow = 0usize;
            for fast in 1..units.len() {
                let fast_unit = units[fast];
                let slow_unit = units[slow];
                debug_assert!(fast_unit.rva_begin >= slow_unit.rva_begin);
                if slow_unit.rva_end() < fast_unit.rva_begin {
                    // Disjoint: Can advance `slow`.
                    slow += 1;
                    units[slow] = fast_unit;
                    continue;
                }

                // Tangent: Merge is optional.
                // Overlap: Merge is required.
                let merge_is_optional = slow_unit.rva_end() == fast_unit.rva_begin;

                // Check whether `fast` and `slow` have identical RVA -> offset shift.
                // If not, then merge cannot be resolved.
                if fast_unit.offset_begin < slow_unit.offset_begin
                    || fast_unit.offset_begin.wrapping_sub(slow_unit.offset_begin)
                        != fast_unit.rva_begin.wrapping_sub(slow_unit.rva_begin)
                {
                    if merge_is_optional {
                        slow += 1;
                        units[slow] = fast_unit;
                        continue;
                    }
                    return Status::ErrorBadOverlap;
                }

                // Check whether dangling RVAs (if they exist) are consistent.
                if (fast_unit.has_dangling_rva() && fast_unit.offset_end() < slow_unit.offset_end())
                    || (slow_unit.has_dangling_rva()
                        && slow_unit.offset_end() < fast_unit.offset_end())
                {
                    if merge_is_optional {
                        slow += 1;
                        units[slow] = fast_unit;
                        continue;
                    }
                    return Status::ErrorBadOverlapDanglingRva;
                }

                // Merge `fast` into `slow`.
                let mut merged = slow_unit;
                merged.rva_size = slow_unit
                    .rva_size
                    .max(fast_unit.rva_end().wrapping_sub(slow_unit.rva_begin));
                merged.offset_size = slow_unit
                    .offset_size
                    .max(fast_unit.offset_end().wrapping_sub(slow_unit.offset_begin));
                units[slow] = merged;
            }
            units.truncate(slow + 1);
        }

        // After resolving RVA overlaps, any offset overlap would imply error.
        units.sort_by_key(|unit| unit.offset_begin);
        for pair in units.windows(2) {
            if let [previous, current] = pair {
                if previous.offset_end() > current.offset_begin {
                    return Status::ErrorBadOverlap;
                }
            }
        }

        // For fake offset heuristics: Compute exclusive upper bounds for offsets
        // and RVAs.
        let mut offset_bound: OffsetT = 0;
        let mut rva_bound: RvaT = 0;
        for unit in &units {
            offset_bound = offset_bound.max(unit.offset_end());
            rva_bound = rva_bound.max(unit.rva_end());
        }

        // Compute pessimistic range and see if it still fits within space of valid
        // offsets.
        if !range_is_bounded(offset_bound, rva_bound, OFFSET_BOUND as usize) {
            return Status::ErrorFakeOffsetBeginTooLarge;
        }

        // Success. Store results. `units` is currently sorted by offset.
        self.units_sorted_by_offset = units.clone();
        units.sort_by_key(|unit| unit.rva_begin);
        self.units_sorted_by_rva = units;
        self.fake_offset_begin = offset_bound;
        Status::Success
    }

    /// Returns the (possibly dangling) RVA corresponding to `offset`, or
    /// `INVALID_RVA` if not found.
    pub fn offset_to_rva(&self, offset: OffsetT) -> RvaT {
        if offset >= self.fake_offset_begin {
            // Handle dangling RVA: First shift it to regular RVA space.
            let rva = offset - self.fake_offset_begin;
            // If the result is indeed a dangling RVA, return it; else `INVALID_RVA`.
            return match self.rva_to_unit(rva) {
                Some(unit) if unit.has_dangling_rva() && unit.covers_dangling_rva(rva) => rva,
                _ => INVALID_RVA,
            };
        }
        match self.offset_to_unit(offset) {
            Some(unit) => unit.offset_to_rva_unsafe(offset),
            None => INVALID_RVA,
        }
    }

    /// Returns the (possibly fake) offset corresponding to `rva`, or
    /// `INVALID_OFFSET` if not found (i.e., `rva` is non-existent).
    pub fn rva_to_offset(&self, rva: RvaT) -> OffsetT {
        // This also handles dangling RVA.
        match self.rva_to_unit(rva) {
            Some(unit) => unit.rva_to_offset_unsafe(rva, self.fake_offset_begin),
            None => INVALID_OFFSET,
        }
    }

    /// `fake_offset_begin()`. For testing.
    pub fn fake_offset_begin(&self) -> OffsetT {
        self.fake_offset_begin
    }

    /// `units_sorted_by_offset()`.
    pub fn units_sorted_by_offset(&self) -> &[Unit] {
        &self.units_sorted_by_offset
    }

    /// `units_sorted_by_rva()`.
    pub fn units_sorted_by_rva(&self) -> &[Unit] {
        &self.units_sorted_by_rva
    }

    // Finds the Unit that contains `offset`. Returns `None` if not found.
    fn offset_to_unit(&self, offset: OffsetT) -> Option<&Unit> {
        // Finds the first Unit with `offset_begin > offset`, then steps back by one
        // to find the last Unit with `offset_begin <= offset`, if it exists.
        let count = self
            .units_sorted_by_offset
            .partition_point(|unit| unit.offset_begin <= offset);
        let unit = self.units_sorted_by_offset.get(count.checked_sub(1)?)?;
        unit.covers_offset(offset).then_some(unit)
    }

    // Finds the Unit that contains `rva`. Returns `None` if not found.
    fn rva_to_unit(&self, rva: RvaT) -> Option<&Unit> {
        let count = self
            .units_sorted_by_rva
            .partition_point(|unit| unit.rva_begin <= rva);
        let unit = self.units_sorted_by_rva.get(count.checked_sub(1)?)?;
        unit.covers_rva(rva).then_some(unit)
    }
}

#[cfg(test)]
mod tests;
