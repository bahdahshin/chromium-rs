// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/h265_dpb.h` and `media/gpu/h265_dpb.cc`.
//!
//! `H265Picture` is shared by `Rc`, as `scoped_refptr` is in C++. The fields
//! that the DPB changes while the picture is shared are `Cell`s: the reference
//! type (`ref_`) and `outputted_`. The other fields are set by the decoder
//! before the picture is shared, and are plain fields.
//!
//! The C++ virtual methods `AsV4L2H265Picture`, `AsVaapiH265Picture` and
//! `AsD3D11H265Picture` are not ported. They return `nullptr` in the base
//! class, and their subclasses are in other slices.

use std::cell::Cell;
use std::rc::Rc;

use media_gpu_s1::codec_picture::CodecPicture;

/// `kMaxDpbSize` of `media/parsers/h265_parser.h` (A.4.2).
pub const K_MAX_DPB_SIZE: usize = 16;

/// A picture (a frame or a field) in the H.265 spec sense.
/// See spec at <http://www.itu.int/rec/T-REC-H.265>.
#[derive(Debug)]
pub struct H265Picture {
    /// The fields that every codec picture has.
    pub codec: CodecPicture,

    // Values calculated per H.265 specification or taken from slice header.
    // See the spec for more details on each (some names have been converted
    // from CamelCase in the spec to snake case).
    pub nal_unit_type: i32,
    pub no_rasl_output_flag: bool,
    pub no_output_of_prior_pics_flag: bool,
    pub pic_output_flag: bool,
    pub valid_for_prev_tid0_pic: bool,
    pub pic_latency_count: u32,
    pub slice_pic_order_cnt_lsb: i32,
    pub pic_order_cnt_msb: i32,
    pub pic_order_cnt_val: i32,

    // Our own state variables.
    pub irap_pic: bool,
    pub first_picture: bool,
    pub processed: bool,
    /// The reference type, changed by the DPB.
    ref_: Cell<H265PictureReferenceType>,
    /// Whether the picture has been output, changed by the decoder.
    pub outputted: Cell<bool>,
}

/// `H265Picture::ReferenceType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum H265PictureReferenceType {
    #[default]
    Unused = 0,
    ShortTermCurrBefore = 1,
    ShortTermCurrAfter = 2,
    ShortTermFoll = 3,
    LongTermCurr = 4,
    LongTermFoll = 5,
}

impl Default for H265Picture {
    /// `H265Picture::H265Picture()`: all values are zero or false, the
    /// reference type is `Unused`, and `irap_pic` and `first_picture` are
    /// false, as they are not initialized in the C++ either.
    fn default() -> Self {
        Self {
            codec: CodecPicture::default(),
            nal_unit_type: 0,
            no_rasl_output_flag: false,
            no_output_of_prior_pics_flag: false,
            pic_output_flag: false,
            valid_for_prev_tid0_pic: false,
            pic_latency_count: 0,
            slice_pic_order_cnt_lsb: 0,
            pic_order_cnt_msb: 0,
            pic_order_cnt_val: 0,
            irap_pic: false,
            first_picture: false,
            processed: false,
            ref_: Cell::new(H265PictureReferenceType::Unused),
            outputted: Cell::new(false),
        }
    }
}

impl H265Picture {
    /// The reference type of the picture, as set by the DPB.
    pub fn ref_type(&self) -> H265PictureReferenceType {
        self.ref_.get()
    }

    /// `GetReferenceName`: the name of a reference type, "Unused",
    /// "LongTerm" or "ShortTerm".
    pub fn get_reference_name(reference: H265PictureReferenceType) -> &'static str {
        if reference == H265PictureReferenceType::Unused {
            "Unused"
        } else if reference == H265PictureReferenceType::LongTermCurr
            || reference == H265PictureReferenceType::LongTermFoll
        {
            "LongTerm"
        } else {
            "ShortTerm"
        }
    }

    /// Whether the picture is a long-term reference picture.
    pub fn is_long_term_ref(&self) -> bool {
        let reference = self.ref_.get();
        reference == H265PictureReferenceType::LongTermCurr
            || reference == H265PictureReferenceType::LongTermFoll
    }

    /// Whether the picture is a short-term reference picture.
    pub fn is_short_term_ref(&self) -> bool {
        let reference = self.ref_.get();
        reference == H265PictureReferenceType::ShortTermCurrBefore
            || reference == H265PictureReferenceType::ShortTermCurrAfter
            || reference == H265PictureReferenceType::ShortTermFoll
    }

    /// Whether the picture is not used for reference.
    pub fn is_unused(&self) -> bool {
        self.ref_.get() == H265PictureReferenceType::Unused
    }

    /// Sets the reference type. The DPB uses this, and so does a test.
    fn set_ref_type(&self, reference: H265PictureReferenceType) {
        self.ref_.set(reference);
    }
}

/// `H265DPB`: the decoded picture buffer. It stores decoded pictures that will
/// be used for future display and/or reference.
#[derive(Debug, Default)]
pub struct H265DPB {
    pics: Vec<Rc<H265Picture>>,
    max_num_pics: usize,
}

/// `H265Picture::Vector`.
pub type H265PictureVector = Vec<Rc<H265Picture>>;

impl H265DPB {
    /// Creates an empty DPB with a maximum of zero pictures.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the maximum number of pictures. Pictures beyond the new maximum are
    /// dropped from the end of the buffer.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `max_num_pics` is more than `K_MAX_DPB_SIZE`
    /// (the C++ `DCHECK_LE`).
    pub fn set_max_num_pics(&mut self, max_num_pics: usize) {
        debug_assert!(max_num_pics <= K_MAX_DPB_SIZE);
        self.max_num_pics = max_num_pics;
        self.pics.truncate(self.max_num_pics);
    }

    /// The maximum number of pictures.
    pub fn max_num_pics(&self) -> usize {
        self.max_num_pics
    }

    /// Removes all entries from the DPB.
    pub fn clear(&mut self) {
        self.pics.clear();
    }

    /// Stores `pic` in the DPB and marks it with `reference`.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the DPB is already full (the C++
    /// `DCHECK_LT`). The picture is stored in release builds as in C++.
    pub fn store_picture(&mut self, pic: Rc<H265Picture>, reference: H265PictureReferenceType) {
        debug_assert!(self.pics.len() < self.max_num_pics);
        pic.set_ref_type(reference);
        self.pics.push(pic);
    }

    /// Marks all pictures in the DPB as unused for reference.
    pub fn mark_all_unused_for_reference(&mut self) {
        for pic in &self.pics {
            pic.set_ref_type(H265PictureReferenceType::Unused);
        }
    }

    /// Removes pictures that are no longer needed for output (`pic_output_flag`
    /// is false, or they have already been output) and are marked unused for
    /// reference.
    pub fn delete_unused(&mut self) {
        self.pics.retain(|pic| {
            !((!pic.pic_output_flag || pic.outputted.get())
                && pic.ref_type() == H265PictureReferenceType::Unused)
        });
    }

    /// Returns the number of pictures in the DPB that are marked for reference.
    pub fn get_reference_pic_count(&self) -> usize {
        self.pics
            .iter()
            .filter(|pic| pic.ref_type() != H265PictureReferenceType::Unused)
            .count()
    }

    /// Returns a picture in the DPB which has a POC equal to `poc` and marks it
    /// with `reference`. If not found, returns `None`.
    pub fn get_pic_by_poc_and_mark(
        &self,
        poc: i32,
        reference: H265PictureReferenceType,
    ) -> Option<Rc<H265Picture>> {
        self.get_pic_by_poc_masked_and_mark(poc, 0, reference)
    }

    /// Returns a picture in the DPB which has a POC bitmasked by `mask` which
    /// equals `poc`, and marks it with `reference`. If not found, returns
    /// `None`. If `mask` is zero, then no bitmasking is done.
    pub fn get_pic_by_poc_masked_and_mark(
        &self,
        poc: i32,
        mask: i32,
        reference: H265PictureReferenceType,
    ) -> Option<Rc<H265Picture>> {
        for pic in &self.pics {
            if (mask != 0 && (pic.pic_order_cnt_val & mask) == poc)
                || (mask == 0 && pic.pic_order_cnt_val == poc)
            {
                pic.set_ref_type(reference);
                return Some(Rc::clone(pic));
            }
        }
        None
    }

    /// Appends to `out` all of the pictures in the DPB that are flagged for
    /// output but have not been output yet.
    pub fn append_pending_output_pics(&self, out: &mut H265PictureVector) {
        for pic in &self.pics {
            if pic.pic_output_flag && !pic.outputted.get() {
                out.push(Rc::clone(pic));
            }
        }
    }

    /// Appends to `out` all of the pictures in the DPB that are not marked as
    /// unused for reference.
    pub fn append_reference_pics(&self, out: &mut H265PictureVector) {
        for pic in &self.pics {
            if pic.ref_type() != H265PictureReferenceType::Unused {
                out.push(Rc::clone(pic));
            }
        }
    }

    /// The number of pictures in the DPB.
    pub fn size(&self) -> usize {
        self.pics.len()
    }

    /// Whether the DPB has no room for another picture.
    pub fn is_full(&self) -> bool {
        self.pics.len() >= self.max_num_pics
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic_with_poc(poc: i32) -> Rc<H265Picture> {
        Rc::new(H265Picture {
            pic_order_cnt_val: poc,
            pic_output_flag: true,
            ..Default::default()
        })
    }

    #[test]
    fn reference_names() {
        assert_eq!(
            H265Picture::get_reference_name(H265PictureReferenceType::Unused),
            "Unused"
        );
        assert_eq!(
            H265Picture::get_reference_name(H265PictureReferenceType::LongTermCurr),
            "LongTerm"
        );
        assert_eq!(
            H265Picture::get_reference_name(H265PictureReferenceType::LongTermFoll),
            "LongTerm"
        );
        assert_eq!(
            H265Picture::get_reference_name(H265PictureReferenceType::ShortTermFoll),
            "ShortTerm"
        );
    }

    #[test]
    fn reference_predicates() {
        let pic = H265Picture::default();
        assert!(pic.is_unused());
        assert!(!pic.is_short_term_ref());
        assert!(!pic.is_long_term_ref());

        pic.set_ref_type(H265PictureReferenceType::ShortTermCurrAfter);
        assert!(pic.is_short_term_ref());
        assert!(!pic.is_long_term_ref());

        pic.set_ref_type(H265PictureReferenceType::LongTermFoll);
        assert!(!pic.is_short_term_ref());
        assert!(pic.is_long_term_ref());
    }

    #[test]
    fn store_and_count_references() {
        let mut dpb = H265DPB::new();
        dpb.set_max_num_pics(3);
        assert!(!dpb.is_full());
        dpb.store_picture(
            pic_with_poc(1),
            H265PictureReferenceType::ShortTermCurrBefore,
        );
        dpb.store_picture(pic_with_poc(2), H265PictureReferenceType::Unused);
        assert_eq!(dpb.size(), 2);
        assert_eq!(dpb.get_reference_pic_count(), 1);

        let mut refs = Vec::new();
        dpb.append_reference_pics(&mut refs);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].pic_order_cnt_val, 1);

        dpb.mark_all_unused_for_reference();
        assert_eq!(dpb.get_reference_pic_count(), 0);
    }

    #[test]
    fn is_full_at_max() {
        let mut dpb = H265DPB::new();
        dpb.set_max_num_pics(1);
        dpb.store_picture(pic_with_poc(0), H265PictureReferenceType::Unused);
        assert!(dpb.is_full());
    }

    #[test]
    fn set_max_num_pics_drops_extra_pictures() {
        let mut dpb = H265DPB::new();
        dpb.set_max_num_pics(3);
        dpb.store_picture(pic_with_poc(0), H265PictureReferenceType::Unused);
        dpb.store_picture(pic_with_poc(1), H265PictureReferenceType::Unused);
        dpb.store_picture(pic_with_poc(2), H265PictureReferenceType::Unused);
        dpb.set_max_num_pics(2);
        assert_eq!(dpb.size(), 2);
        assert_eq!(dpb.max_num_pics(), 2);
    }

    #[test]
    fn delete_unused_keeps_pending_and_referenced() {
        let mut dpb = H265DPB::new();
        dpb.set_max_num_pics(4);

        let done = pic_with_poc(1);
        done.outputted.set(true);
        let referenced = pic_with_poc(2);
        let pending = pic_with_poc(3);
        let not_output = pic_with_poc(4);
        not_output.outputted.set(false);

        dpb.store_picture(done, H265PictureReferenceType::Unused);
        dpb.store_picture(referenced, H265PictureReferenceType::ShortTermFoll);
        dpb.store_picture(pending, H265PictureReferenceType::Unused);
        dpb.store_picture(not_output, H265PictureReferenceType::Unused);

        dpb.delete_unused();
        // Output and unused: deleted. Referenced: kept. Pending output: kept.
        assert_eq!(dpb.size(), 3);
    }

    #[test]
    fn get_pic_by_poc_exact_and_masked() {
        let mut dpb = H265DPB::new();
        dpb.set_max_num_pics(3);
        dpb.store_picture(pic_with_poc(0x13), H265PictureReferenceType::Unused);
        dpb.store_picture(pic_with_poc(0x21), H265PictureReferenceType::Unused);

        let exact = dpb.get_pic_by_poc_and_mark(0x21, H265PictureReferenceType::LongTermCurr);
        assert!(exact.is_some_and(|p| p.pic_order_cnt_val == 0x21));

        // 0x13 & 0xf == 0x3.
        let masked =
            dpb.get_pic_by_poc_masked_and_mark(0x3, 0xf, H265PictureReferenceType::ShortTermFoll);
        assert!(masked.is_some_and(|p| p.pic_order_cnt_val == 0x13));
        assert_eq!(dpb.get_reference_pic_count(), 2);

        assert!(dpb
            .get_pic_by_poc_and_mark(0x99, H265PictureReferenceType::ShortTermFoll)
            .is_none());
    }

    #[test]
    fn append_pending_output_pics_skips_outputted() {
        let mut dpb = H265DPB::new();
        dpb.set_max_num_pics(2);
        let first = pic_with_poc(1);
        first.outputted.set(true);
        dpb.store_picture(first, H265PictureReferenceType::Unused);
        dpb.store_picture(pic_with_poc(2), H265PictureReferenceType::Unused);

        let mut pending = Vec::new();
        dpb.append_pending_output_pics(&mut pending);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].pic_order_cnt_val, 2);
    }

    #[test]
    fn clear_empties_the_dpb() {
        let mut dpb = H265DPB::new();
        dpb.set_max_num_pics(2);
        dpb.store_picture(pic_with_poc(1), H265PictureReferenceType::Unused);
        dpb.clear();
        assert_eq!(dpb.size(), 0);
    }
}
