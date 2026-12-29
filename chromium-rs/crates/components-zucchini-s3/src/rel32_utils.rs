// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/rel32_utils.{h,cc}`.
//!
//! Readers emit the [`Reference`]s of rel32 instructions, and writers write
//! them. The x86 and x64 readers and writers are [`Rel32ReaderX86`] and
//! [`Rel32WriterX86`]. The ARM ones are generic over the address traits of
//! [`crate::arm_utils`]: [`Rel32ReaderArm`], [`Rel32WriterArm`] and
//! [`Rel32MixerArm`], with [`arm_copy_disp`].
//!
//! ## Differences from the C++
//!
//! - The `LOG(ERROR)` in [`Rel32WriterArm::put_next`] and the `LOG(WARNING)`s
//!   of [`output_arm_copy_disp_failure`] are written to standard error with
//!   the same text, except that hexadecimal values use Rust's formatting. The
//!   C++ logging system is not ported.
//! - The C++ `DCHECK`s are `debug_assert!`s.

use std::collections::VecDeque;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicI32, Ordering};

use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{
    OffsetT, Reference, ReferenceMixer, ReferenceReader, ReferenceWriter, INVALID_OFFSET,
};
use components_zucchini_s1::address_translator::{
    AddressTranslator, OffsetToRvaCache, RvaT, RvaToOffsetCache, INVALID_RVA,
};

use crate::arm_utils::{ArmAddrTraits, ArmAddrType, ArmAlign, ArmCode};

/// `lower_bound` for the sorted `locations`: the index of the first element that
/// is not less than `offset`.
fn lower_bound(locations: &VecDeque<OffsetT>, offset: OffsetT) -> usize {
    locations.partition_point(|&loc| loc < offset)
}

/// Reader that emits x86 / x64 References (locations and target) from a list of
/// valid locations, constrained by a portion of an image.
#[derive(Debug)]
pub struct Rel32ReaderX86<'a> {
    image: ConstBufferView<'a>,
    target_rva_to_offset: RvaToOffsetCache<'a>,
    location_offset_to_rva: OffsetToRvaCache<'a>,
    hi: OffsetT,
    locations: &'a VecDeque<OffsetT>,
    current: usize,
}

impl<'a> Rel32ReaderX86<'a> {
    /// `image` is an image containing x86 / x64 code in `[lo, hi)`. `locations`
    /// is a sorted list of offsets of rel32 reference locations. `translator`
    /// (for `image`) must outlive the reader.
    pub fn new(
        image: ConstBufferView<'a>,
        lo: OffsetT,
        hi: OffsetT,
        locations: &'a VecDeque<OffsetT>,
        translator: &'a AddressTranslator,
    ) -> Self {
        debug_assert!(lo as usize <= image.size());
        debug_assert!(hi as usize <= image.size());
        Rel32ReaderX86 {
            image,
            target_rva_to_offset: RvaToOffsetCache::new(translator),
            location_offset_to_rva: OffsetToRvaCache::new(translator),
            hi,
            locations,
            current: lower_bound(locations, lo),
        }
    }
}

impl ReferenceReader for Rel32ReaderX86<'_> {
    fn get_next(&mut self) -> Option<Reference> {
        if self.current < self.locations.len() {
            let loc_offset = *self.locations.get(self.current)?;
            if loc_offset < self.hi {
                self.current += 1;
                debug_assert!(loc_offset as usize + 4 <= self.image.size()); // Sanity check.
                let loc_rva: RvaT = self.location_offset_to_rva.convert(loc_offset);
                // The displacement is a signed 32-bit value; the sum wraps.
                let disp = self.image.read::<u32>(loc_offset as usize);
                let target_rva: RvaT = loc_rva.wrapping_add(4).wrapping_add(disp);
                let target_offset = self.target_rva_to_offset.convert(target_rva);
                // |locations| is valid by assumption (see class description).
                debug_assert_ne!(INVALID_OFFSET, target_offset);
                return Some(Reference {
                    location: loc_offset,
                    target: target_offset,
                });
            }
        }
        None
    }
}

/// Writer for x86 / x64 rel32 References.
#[derive(Debug)]
pub struct Rel32WriterX86<'a> {
    image: MutableBufferView<'a>,
    target_offset_to_rva: OffsetToRvaCache<'a>,
    location_offset_to_rva: OffsetToRvaCache<'a>,
}

impl<'a> Rel32WriterX86<'a> {
    /// `image` wraps the raw bytes of a binary in which rel32 references will be
    /// written. `translator` (for `image`) must outlive the writer.
    pub fn new(image: MutableBufferView<'a>, translator: &'a AddressTranslator) -> Self {
        Rel32WriterX86 {
            image,
            target_offset_to_rva: OffsetToRvaCache::new(translator),
            location_offset_to_rva: OffsetToRvaCache::new(translator),
        }
    }
}

impl ReferenceWriter for Rel32WriterX86<'_> {
    fn put_next(&mut self, reference: Reference) {
        let target_rva = self.target_offset_to_rva.convert(reference.target);
        let loc_rva = self.location_offset_to_rva.convert(reference.location);
        // Subtraction underflow is okay.
        let code = target_rva.wrapping_sub(loc_rva.wrapping_add(4));
        self.image.write::<u32>(reference.location as usize, code);
    }
}

/// Reader that emits ARM rel32 References of a specific type, from a list of
/// valid locations, constrained by a portion of an image.
#[derive(Debug)]
pub struct Rel32ReaderArm<'a, A: ArmAddrTraits> {
    view: ConstBufferView<'a>,
    offset_to_rva: OffsetToRvaCache<'a>,
    rva_to_offset: RvaToOffsetCache<'a>,
    cur_it: usize,
    rel32_locations: &'a VecDeque<OffsetT>,
    hi: OffsetT,
    _traits: PhantomData<A>,
}

impl<'a, A: ArmAddrTraits> Rel32ReaderArm<'a, A> {
    /// The constructor. `translator` must outlive the reader.
    pub fn new(
        translator: &'a AddressTranslator,
        view: ConstBufferView<'a>,
        rel32_locations: &'a VecDeque<OffsetT>,
        lo: OffsetT,
        hi: OffsetT,
    ) -> Self {
        Rel32ReaderArm {
            view,
            offset_to_rva: OffsetToRvaCache::new(translator),
            rva_to_offset: RvaToOffsetCache::new(translator),
            cur_it: lower_bound(rel32_locations, lo),
            rel32_locations,
            hi,
            _traits: PhantomData,
        }
    }
}

impl<A: ArmAddrTraits> ReferenceReader for Rel32ReaderArm<'_, A> {
    fn get_next(&mut self) -> Option<Reference> {
        while self.cur_it < self.rel32_locations.len() {
            let location = *self.rel32_locations.get(self.cur_it)?;
            if location >= self.hi {
                break;
            }
            self.cur_it += 1;
            let code = A::fetch(self.view, location);
            let instr_rva = self.offset_to_rva.convert(location);
            let mut target_rva = INVALID_RVA;
            if A::read(instr_rva, code, &mut target_rva) {
                let target = self.rva_to_offset.convert(target_rva);
                if target != INVALID_OFFSET {
                    return Some(Reference { location, target });
                }
            }
        }
        None
    }
}

/// Writer for ARM rel32 References of a specific type.
#[derive(Debug)]
pub struct Rel32WriterArm<'a, A: ArmAddrTraits> {
    mutable_view: MutableBufferView<'a>,
    offset_to_rva: OffsetToRvaCache<'a>,
    _traits: PhantomData<A>,
}

impl<'a, A: ArmAddrTraits> Rel32WriterArm<'a, A> {
    /// The constructor. `translator` must outlive the writer.
    pub fn new(translator: &'a AddressTranslator, mutable_view: MutableBufferView<'a>) -> Self {
        Rel32WriterArm {
            mutable_view,
            offset_to_rva: OffsetToRvaCache::new(translator),
            _traits: PhantomData,
        }
    }
}

impl<A: ArmAddrTraits> ReferenceWriter for Rel32WriterArm<'_, A> {
    fn put_next(&mut self, reference: Reference) {
        let mut code = A::fetch(self.mutable_view.as_const(), reference.location);
        let instr_rva = self.offset_to_rva.convert(reference.location);
        let target_rva = self.offset_to_rva.convert(reference.target);
        if A::write(instr_rva, target_rva, &mut code) {
            A::store(&mut self.mutable_view, reference.location, code);
        } else {
            eprintln!(
                "Write error: {:08x}: {:0width$x} <= {:08x}.",
                reference.location,
                code.into(),
                target_rva,
                width = A::Code::WIDTH * 2,
            );
        }
    }
}

/// Copier that makes `dst[dst_idx]` similar to `src[src_idx]` (both assumed to
/// point to rel32 instructions of type `A`) by copying the displacement (that
/// is, the payload bits) from the source to the destination. If successful,
/// updates the destination and returns true. Otherwise returns false. Note that
/// alignment is not an issue since the displacement is not translated to a
/// target RVA.
pub fn arm_copy_disp<A: ArmAddrTraits>(
    src_view: ConstBufferView<'_>,
    src_idx: OffsetT,
    dst_view: &mut MutableBufferView<'_>,
    dst_idx: OffsetT,
) -> bool {
    let src_code = A::fetch(src_view, src_idx);
    let mut disp = 0;
    if A::decode(src_code, &mut disp) != ArmAlign::Fail {
        let mut dst_code = A::fetch(dst_view.as_const(), dst_idx);
        if A::encode(disp, &mut dst_code) {
            A::store(dst_view, dst_idx, dst_code);
            return true;
        }
    }
    false
}

/// Outputs an error message, throttled, on an `arm_copy_disp` failure.
pub fn output_arm_copy_disp_failure(addr_type: u32) {
    // Failed to mix old payload bits with new operation bits. The main cause of
    // this rare failure is when BL (encoding T1) with payload bits representing
    // disp % 4 == 2 transforms into BLX (encoding T2). Error arises because BLX
    // requires payload bits to have disp == 0 (mod 4). Mixing failures are not
    // fatal to patching; we simply fall back to direct copy and forgo benefits
    // from mixing for these cases.
    static OUTPUT_QUOTA: AtomicI32 = AtomicI32::new(10);
    if OUTPUT_QUOTA.load(Ordering::Relaxed) > 0 {
        eprintln!("Reference byte mix failed with type = {addr_type}.");
        let previous = OUTPUT_QUOTA.fetch_sub(1, Ordering::Relaxed);
        if previous == 1 {
            eprintln!("(Additional output suppressed)");
        }
    }
}

/// Mixer for ARM rel32 References of a specific type.
#[derive(Debug)]
pub struct Rel32MixerArm<'a, A: ArmAddrTraits> {
    src_image: ConstBufferView<'a>,
    dst_image: ConstBufferView<'a>,
    out_buffer: [u8; 4],
    _traits: PhantomData<A>,
}

impl<'a, A: ArmAddrTraits> Rel32MixerArm<'a, A> {
    /// The constructor.
    pub fn new(src_image: ConstBufferView<'a>, dst_image: ConstBufferView<'a>) -> Self {
        Rel32MixerArm {
            src_image,
            dst_image,
            out_buffer: [0; 4],
            _traits: PhantomData,
        }
    }
}

impl<A: ArmAddrTraits> ReferenceMixer for Rel32MixerArm<'_, A> {
    /// `Mix`. The code at `dst_offset` in the destination image is copied, and
    /// its displacement is replaced by the one at `src_offset` in the source
    /// image, if that is possible. Otherwise the code is copied as it is.
    ///
    /// # Panics
    ///
    /// Panics if the code at `dst_offset` is not inside the destination image.
    fn mix(&mut self, src_offset: OffsetT, dst_offset: OffsetT) -> ConstBufferView<'_> {
        let width = A::Code::WIDTH;
        let start = dst_offset as usize;
        let new_bytes: Vec<u8> = self.dst_image.as_span()[start..start + width].to_vec();
        self.out_buffer[..width].copy_from_slice(&new_bytes);
        let copied = {
            let mut out_buffer_view = MutableBufferView::new(&mut self.out_buffer[..width]);
            arm_copy_disp::<A>(self.src_image, src_offset, &mut out_buffer_view, 0)
        };
        if !copied {
            output_arm_copy_disp_failure(A::ADDR_TYPE.to_u32());
            // Fall back to direct copy.
            self.out_buffer[..width].copy_from_slice(&new_bytes);
        }
        ConstBufferView::new(&self.out_buffer[..width])
    }
}

#[cfg(test)]
mod tests;
