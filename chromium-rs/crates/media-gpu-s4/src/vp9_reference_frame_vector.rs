// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/vp9_reference_frame_vector.h` and
//! `media/gpu/vp9_reference_frame_vector.cc`.
//!
//! The C++ class is thread affine (a sequence checker). The Rust type holds
//! `Rc` pictures, which are not `Send`, so it cannot leave its thread.
//! The C++ `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are therefore not needed.

use std::rc::Rc;

use vp9_parser::NUM_REF_FRAMES;

use crate::vp9_picture::Vp9Picture;

/// The VP9 reference frame slots (`kVp9NumRefFrames`, 8).
const VP9_NUM_REF_FRAMES: usize = NUM_REF_FRAMES;

/// Encapsulates VP9-specific reference frame management.
#[derive(Debug)]
pub struct Vp9ReferenceFrameVector {
    reference_frames: [Option<Rc<Vp9Picture>>; VP9_NUM_REF_FRAMES],
}

impl Default for Vp9ReferenceFrameVector {
    fn default() -> Self {
        Self {
            reference_frames: std::array::from_fn(|_| None),
        }
    }
}

impl Vp9ReferenceFrameVector {
    /// Creates a vector with every slot empty.
    pub fn new() -> Self {
        Self::default()
    }

    /// Refreshes the `reference_frames` slots with the current `pic`'s frame
    /// header: each slot whose bit is set in `refresh_frame_flags` gets `pic`.
    pub fn refresh(&mut self, pic: Rc<Vp9Picture>) {
        let refresh_frame_flags = pic.frame_hdr.refresh_frame_flags;
        for (i, slot) in self.reference_frames.iter_mut().enumerate() {
            // `std::bitset<kVp9NumRefFrames>` with the flags: bit i of the
            // flags. The flags are 8 bits, so every bit is in range.
            if (u32::from(refresh_frame_flags) >> i) & 1 == 1 {
                *slot = Some(Rc::clone(&pic));
            }
        }
    }

    /// Empties every slot.
    pub fn clear(&mut self) {
        self.reference_frames = std::array::from_fn(|_| None);
    }

    /// Returns the picture in slot `index`, or `None` if the slot is empty.
    /// An `index` past the last slot also returns `None`.
    pub fn get_frame(&self, index: usize) -> Option<Rc<Vp9Picture>> {
        self.reference_frames.get(index).and_then(Clone::clone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture_with_flags(flags: u8) -> Rc<Vp9Picture> {
        let mut pic = Vp9Picture::default();
        pic.frame_hdr.refresh_frame_flags = flags;
        Rc::new(pic)
    }

    #[test]
    fn new_vector_is_empty() {
        let vector = Vp9ReferenceFrameVector::new();
        for i in 0..VP9_NUM_REF_FRAMES {
            assert!(vector.get_frame(i).is_none());
        }
    }

    #[test]
    fn refresh_fills_slots_whose_bit_is_set() {
        let mut vector = Vp9ReferenceFrameVector::new();
        let pic = picture_with_flags(0b0000_0101);
        vector.refresh(Rc::clone(&pic));
        assert!(vector.get_frame(0).is_some_and(|p| Rc::ptr_eq(&p, &pic)));
        assert!(vector.get_frame(1).is_none());
        assert!(vector.get_frame(2).is_some_and(|p| Rc::ptr_eq(&p, &pic)));
        for i in 3..VP9_NUM_REF_FRAMES {
            assert!(vector.get_frame(i).is_none());
        }
    }

    #[test]
    fn refresh_replaces_older_pictures() {
        let mut vector = Vp9ReferenceFrameVector::new();
        let first = picture_with_flags(0xff);
        let second = picture_with_flags(0x01);
        vector.refresh(Rc::clone(&first));
        vector.refresh(Rc::clone(&second));
        assert!(vector.get_frame(0).is_some_and(|p| Rc::ptr_eq(&p, &second)));
        assert!(vector.get_frame(1).is_some_and(|p| Rc::ptr_eq(&p, &first)));
    }

    #[test]
    fn clear_empties_every_slot() {
        let mut vector = Vp9ReferenceFrameVector::new();
        vector.refresh(picture_with_flags(0xff));
        vector.clear();
        for i in 0..VP9_NUM_REF_FRAMES {
            assert!(vector.get_frame(i).is_none());
        }
    }

    #[test]
    fn get_frame_past_the_end_returns_none() {
        let vector = Vp9ReferenceFrameVector::new();
        assert!(vector.get_frame(VP9_NUM_REF_FRAMES).is_none());
    }
}
