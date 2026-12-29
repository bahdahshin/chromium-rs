// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/abs32_utils.{h,cc}`.
//!
//! An abs32 reference is an absolute address (32-bit or 64-bit) in an image.
//! [`AbsoluteAddress`] translates such an address to and from an RVA.
//! [`Abs32RvaExtractorWin32`], [`Abs32ReaderWin32`] and [`Abs32WriterWin32`]
//! read and write the references at a list of locations.
//!
//! ## Differences from the C++
//!
//! - [`RemoveUntranslatableAbs32`] reads a copy of the locations while it
//!   removes the untranslatable ones from the original. The C++ reads and writes
//!   the same `std::deque`. The copy holds the same values that the C++ reads,
//!   since each write goes to an index that has already been read.
//! - The `CHECK`s of the constructors are `assert!`s, with a `# Panics` note.

use std::collections::VecDeque;

use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView, Pod};
use components_signin_s1::image_utils::{
    width_of, Bitness, OffsetT, Reference, ReferenceReader, ReferenceWriter, INVALID_OFFSET,
};
use components_zucchini_s1::address_translator::{
    AddressTranslator, OffsetToRvaCache, RvaT, RvaToOffsetCache, INVALID_RVA, RVA_BOUND,
};

/// A class to represent an abs32 address (32-bit or 64-bit). Functions are
/// provided to translate from and to RVA, and to read and write the represented
/// abs32 address from and to an image.
#[derive(Clone, Debug)]
pub struct AbsoluteAddress {
    bitness: Bitness,
    // Accommodates 32-bit and 64-bit.
    image_base: u64,
    // Accommodates 32-bit and 64-bit.
    value: u64,
}

impl AbsoluteAddress {
    /// The constructor.
    ///
    /// # Panics
    ///
    /// Panics if `bitness` is 32-bit and `image_base` does not fit in 32 bits
    /// (`CHECK` in C++).
    pub fn new(bitness: Bitness, image_base: u64) -> Self {
        assert!(bitness == Bitness::Bit64 || image_base < 0x1_0000_0000);
        AbsoluteAddress {
            bitness,
            image_base,
            value: image_base,
        }
    }

    /// Attempts to translate `rva` to an abs32 address. On success, assigns
    /// `value` to the result and returns true. On failure (invalid `rva` or
    /// overflow), returns false.
    pub fn from_rva(&mut self, rva: RvaT) -> bool {
        if rva >= RVA_BOUND {
            return false;
        }
        let value = self.image_base.wrapping_add(u64::from(rva));
        // Check overflow, which manifests as `value` "wrapping around", resulting
        // in `value` less than `image_base` (preprocessing needed for 32-bit).
        let checked = if self.bitness == Bitness::Bit32 {
            value & 0xFFFF_FFFF
        } else {
            value
        };
        if checked < self.image_base {
            return false;
        }
        self.value = value;
        true
    }

    /// Returns the RVA for `value`, or `INVALID_RVA` if the represented value
    /// address does not correspond to a valid RVA.
    pub fn to_rva(&self) -> RvaT {
        if self.value < self.image_base {
            return INVALID_RVA;
        }
        let raw_rva = self.value - self.image_base;
        if raw_rva >= u64::from(RVA_BOUND) {
            return INVALID_RVA;
        }
        raw_rva as RvaT
    }

    /// Attempts to read the abs32 address at `image[offset]` into `value`. On
    /// success, updates `value` and returns true. On failure (invalid `offset`),
    /// returns false.
    pub fn read(&mut self, offset: OffsetT, image: &ConstBufferView<'_>) -> bool {
        // Read raw data; |value| is not guaranteed to represent a valid RVA.
        if self.bitness == Bitness::Bit32 {
            return read_abs::<u32>(*image, offset, &mut self.value);
        }
        read_abs::<u64>(*image, offset, &mut self.value)
    }

    /// Attempts to write `value` to `image[offset]`. On success, performs the
    /// write and returns true. On failure (invalid `offset`), returns false.
    pub fn write(&self, offset: OffsetT, image: &mut MutableBufferView<'_>) -> bool {
        if self.bitness == Bitness::Bit32 {
            // The C++ stores the low 32 bits of `value`.
            return write_abs::<u32>(offset, self.value as u32, image);
        }
        write_abs::<u64>(offset, self.value, image)
    }

    /// The width of an abs32 address in bytes.
    pub fn width(&self) -> u32 {
        width_of(self.bitness)
    }

    /// Exposing `value` for testing.
    pub fn mutable_value(&mut self) -> &mut u64 {
        &mut self.value
    }
}

/// Helper for `AbsoluteAddress::read()`.
fn read_abs<T: Pod + Into<u64>>(
    image: ConstBufferView<'_>,
    offset: OffsetT,
    value: &mut u64,
) -> bool {
    let pos = offset as usize;
    if !image.can_access::<T>(pos) {
        return false;
    }
    *value = image.read::<T>(pos).into();
    true
}

/// Helper for `AbsoluteAddress::write()`.
fn write_abs<T: Pod>(offset: OffsetT, value: T, image: &mut MutableBufferView<'_>) -> bool {
    let pos = offset as usize;
    if !image.can_access::<T>(pos) {
        return false;
    }
    image.write::<T>(pos, value);
    true
}

/// `std::deque::lower_bound` for the sorted `locations`: the index of the first
/// element that is not less than `offset`.
fn lower_bound(locations: &VecDeque<OffsetT>, offset: OffsetT) -> usize {
    locations.partition_point(|&loc| loc < offset)
}

/// A class to extract Win32 abs32 references from `abs32_locations` within
/// `image` bounded by `[lo, hi)`. `get_next()` returns the data as `Unit`s,
/// which are locations and (potentially out-of-bound) RVAs. The `addr`
/// determines the bitness of abs32 values stored, and mediates all reads.
#[derive(Debug)]
pub struct Abs32RvaExtractorWin32<'a> {
    image: ConstBufferView<'a>,
    addr: AbsoluteAddress,
    abs32_locations: &'a VecDeque<OffsetT>,
    cur_abs32: usize,
    end_abs32: usize,
}

/// A location and the RVA that its abs32 address holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    /// The location of the abs32 reference.
    pub location: OffsetT,
    /// The target RVA, which may be outside the image.
    pub target_rva: RvaT,
}

impl<'a> Abs32RvaExtractorWin32<'a> {
    /// Requires `lo` <= `hi`, and they must not straddle a reference body (with
    /// length `addr.width()`) in `abs32_locations`.
    ///
    /// # Panics
    ///
    /// Panics if `lo` > `hi`, or if `lo` or `hi` lies inside a reference body
    /// (`CHECK` in C++).
    pub fn new(
        image: ConstBufferView<'a>,
        addr: AbsoluteAddress,
        abs32_locations: &'a VecDeque<OffsetT>,
        lo: OffsetT,
        hi: OffsetT,
    ) -> Self {
        assert!(lo <= hi);
        let find_and_check = |offset: OffsetT| -> usize {
            let it = lower_bound(abs32_locations, offset);
            // Ensure that |offset| does not straddle a reference body.
            assert!(
                it == 0
                    || offset.wrapping_sub(abs32_locations.get(it - 1).copied().unwrap_or(0))
                        >= addr.width()
            );
            it
        };
        let cur_abs32 = find_and_check(lo);
        let end_abs32 = find_and_check(hi);
        Abs32RvaExtractorWin32 {
            image,
            addr,
            abs32_locations,
            cur_abs32,
            end_abs32,
        }
    }

    /// Visits the given abs32 locations, rejects invalid locations and
    /// non-existent RVAs, and returns the reference as a `Unit`, or `None` on
    /// completion.
    pub fn get_next(&mut self) -> Option<Unit> {
        while self.cur_abs32 < self.end_abs32 {
            let location = self.abs32_locations.get(self.cur_abs32).copied()?;
            self.cur_abs32 += 1;
            if !self.addr.read(location, &self.image) {
                continue;
            }
            let target_rva = self.addr.to_rva();
            if target_rva == INVALID_RVA {
                continue;
            }
            return Some(Unit {
                location,
                target_rva,
            });
        }
        None
    }
}

/// A reader for Win32 abs32 references that filters and translates the results
/// of an [`Abs32RvaExtractorWin32`].
#[derive(Debug)]
pub struct Abs32ReaderWin32<'a> {
    abs32_rva_extractor: Abs32RvaExtractorWin32<'a>,
    target_rva_to_offset: RvaToOffsetCache<'a>,
}

impl<'a> Abs32ReaderWin32<'a> {
    /// The constructor. `translator` must outlive the reader.
    pub fn new(
        abs32_rva_extractor: Abs32RvaExtractorWin32<'a>,
        translator: &'a AddressTranslator,
    ) -> Self {
        Abs32ReaderWin32 {
            abs32_rva_extractor,
            target_rva_to_offset: RvaToOffsetCache::new(translator),
        }
    }
}

impl ReferenceReader for Abs32ReaderWin32<'_> {
    fn get_next(&mut self) -> Option<Reference> {
        while let Some(unit) = self.abs32_rva_extractor.get_next() {
            let location = unit.location;
            let unsafe_target = self.target_rva_to_offset.convert(unit.target_rva);
            if unsafe_target != INVALID_OFFSET {
                return Some(Reference {
                    location,
                    target: unsafe_target,
                });
            }
        }
        None
    }
}

/// A writer for Win32 abs32 references. `addr` determines the bitness of the
/// abs32 values stored, and mediates all writes.
#[derive(Debug)]
pub struct Abs32WriterWin32<'a> {
    image: MutableBufferView<'a>,
    addr: AbsoluteAddress,
    target_offset_to_rva: OffsetToRvaCache<'a>,
}

impl<'a> Abs32WriterWin32<'a> {
    /// The constructor. `translator` must outlive the writer.
    pub fn new(
        image: MutableBufferView<'a>,
        addr: AbsoluteAddress,
        translator: &'a AddressTranslator,
    ) -> Self {
        Abs32WriterWin32 {
            image,
            addr,
            target_offset_to_rva: OffsetToRvaCache::new(translator),
        }
    }
}

impl ReferenceWriter for Abs32WriterWin32<'_> {
    fn put_next(&mut self, reference: Reference) {
        let target_rva = self.target_offset_to_rva.convert(reference.target);
        if target_rva != INVALID_RVA {
            self.addr.from_rva(target_rva);
            self.addr.write(reference.location, &mut self.image);
        }
    }
}

/// Given a list of abs32 `locations`, removes all elements whose targets cannot
/// be translated. Returns the number of elements removed.
pub fn remove_untranslatable_abs32(
    image: ConstBufferView<'_>,
    addr: AbsoluteAddress,
    translator: &AddressTranslator,
    locations: &mut VecDeque<OffsetT>,
) -> usize {
    // The reader reads the locations while the writes below replace them. A
    // write goes to an index that the reader has already read, so reading a
    // copy gives the same values.
    let snapshot = locations.clone();
    let hi = OffsetT::try_from(image.size()).unwrap_or(OffsetT::MAX);
    let extractor = Abs32RvaExtractorWin32::new(image, addr, &snapshot, 0, hi);
    let mut reader = Abs32ReaderWin32::new(extractor, translator);
    let mut write_idx = 0usize;
    while let Some(reference) = reader.get_next() {
        if let Some(slot) = locations.get_mut(write_idx) {
            *slot = reference.location;
        }
        write_idx += 1;
    }
    let num_removed = locations.len().saturating_sub(write_idx);
    locations.truncate(write_idx);
    num_removed
}

/// Given a sorted list of abs32 `locations`, removes all elements whose body
/// (with `width` given) overlaps with the body of a previous element. Returns
/// the number of elements removed.
pub fn remove_overlapping_abs32_locations(width: u32, locations: &mut VecDeque<OffsetT>) -> usize {
    let len = locations.len();
    if len <= 1 {
        return 0;
    }

    let mut slow = 0usize;
    let mut fast = 1usize;
    loop {
        // Find next good location. The indices are below |len|.
        while fast < len && locations[fast].wrapping_sub(locations[slow]) < width {
            fast += 1;
        }
        // Advance |slow|. For the last iteration this becomes the new sentinel.
        slow += 1;
        if fast == len {
            break;
        }
        // Compactify good locations (potentially overwrite bad locations).
        if slow != fast {
            locations[slow] = locations[fast];
        }
        fast += 1;
    }
    let num_removed = len - slow;
    locations.truncate(slow);
    num_removed
}

#[cfg(test)]
mod tests;
