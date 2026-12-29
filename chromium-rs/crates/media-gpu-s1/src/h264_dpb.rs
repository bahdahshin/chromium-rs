// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/h264_dpb.h`: H.264 pictures and the decoded picture buffer.
//!
//! C++ `scoped_refptr<H264Picture>` is [`H264PictureRef`], an `Rc` to a
//! `RefCell`, because the decoder changes the reference marking of pictures
//! that the buffer also holds.

use std::cell::RefCell;
use std::ops::Deref;
use std::ops::DerefMut;
use std::rc::Rc;

use h264_parser::types::H264DecRefPicMarking;
use net_url_request_s2::video_encode_accelerator::H264Metadata;

use crate::codec_picture::CodecPicture;

/// `H264SliceHeader::kRefListSize`.
pub const REF_LIST_SIZE: usize = 32;

/// The slice types of `H264SliceHeader::Type`. h264-parser does not define
/// this enum, so it is defined here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum H264SliceHeaderType {
    #[default]
    PSlice,
    BSlice,
    ISlice,
    SPSlice,
    SISlice,
}

/// `H264Picture::Field`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum H264PictureField {
    #[default]
    FieldNone,
    FieldTop,
    FieldBottom,
}

/// A shared H.264 picture, the Rust form of `scoped_refptr<H264Picture>`.
pub type H264PictureRef = Rc<RefCell<H264Picture>>;

/// The Rust form of `H264Picture::Vector`.
pub type H264PictureVector = Vec<H264PictureRef>;

/// `H264Picture`. Derefs to the `CodecPicture` it extends.
#[derive(Debug, Default)]
pub struct H264Picture {
    base: CodecPicture,

    // Values calculated per H.264 specification or taken from slice header.
    // See spec for more details on each (some names have been converted from
    // CamelCase in spec to Chromium-style names).
    pub pic_order_cnt_type: i32,
    pub top_field_order_cnt: i32,
    pub bottom_field_order_cnt: i32,
    pub pic_order_cnt: i32,
    pub pic_order_cnt_msb: i32,
    pub pic_order_cnt_lsb: i32,
    pub delta_pic_order_cnt_bottom: i32,
    pub delta_pic_order_cnt0: i32,
    pub delta_pic_order_cnt1: i32,
    pub pic_num: i32,
    pub long_term_pic_num: i32,
    /// From the slice header.
    pub frame_num: i32,
    pub frame_num_offset: i32,
    pub frame_num_wrap: i32,
    pub long_term_frame_idx: i32,
    pub r#type: H264SliceHeaderType,
    pub nal_ref_idc: i32,
    /// IDR picture?
    pub idr: bool,
    /// Valid only if `idr` is true.
    pub idr_pic_id: i32,
    /// Reference picture?
    pub r#ref: bool,
    pub ref_pic_list_modification_flag_l0: i32,
    pub abs_diff_pic_num_minus1: i32,
    /// Long term reference picture?
    pub long_term: bool,
    pub outputted: bool,
    /// Does memory management op 5 need to be executed after this picture has
    /// finished decoding?
    pub mem_mgmt_5: bool,
    /// Created by the decoding process for gaps in `frame_num`. Not for decode
    /// or output.
    pub nonexisting: bool,
    pub field: H264PictureField,

    // Values from slice_hdr to be used during reference marking and memory
    // management after finishing this picture.
    pub long_term_reference_flag: bool,
    pub adaptive_ref_pic_marking_mode_flag: bool,
    pub ref_pic_marking: [H264DecRefPicMarking; REF_LIST_SIZE],

    /// Position in the DPB, that is, the index in the DPB.
    pub dpb_position: i32,
    pub metadata_for_encoding: Option<H264Metadata>,
}

impl Deref for H264Picture {
    type Target = CodecPicture;

    fn deref(&self) -> &CodecPicture {
        &self.base
    }
}

impl DerefMut for H264Picture {
    fn deref_mut(&mut self) -> &mut CodecPicture {
        &mut self.base
    }
}

/// `H264DPB`: the pictures the decoder keeps for reference and output.
#[derive(Debug, Default)]
pub struct H264DPB {
    pics: H264PictureVector,
    max_num_pics: usize,
}

impl H264DPB {
    /// Per H.264 spec, this is 32 if interlaced video is supported.
    pub const K_DPB_MAX_SIZE: usize = 16;

    pub fn max_num_pics(&self) -> usize {
        self.max_num_pics
    }

    pub fn set_max_num_pics(&mut self, max_num_pics: usize) {
        debug_assert!(max_num_pics <= Self::K_DPB_MAX_SIZE);
        self.max_num_pics = max_num_pics;
        if self.pics.len() > self.max_num_pics {
            self.pics.truncate(self.max_num_pics);
        }
    }

    fn update_pic_positions(&mut self) {
        for (i, pic) in self.pics.iter().enumerate() {
            pic.borrow_mut().dpb_position = i as i32;
        }
    }

    /// Removes the picture from the DPB and frees it. The picture must be in
    /// the DPB, as the C++ NOTREACHED requires; otherwise nothing is removed.
    pub fn delete(&mut self, pic: &H264PictureRef) {
        if let Some(index) = self.pics.iter().position(|p| Rc::ptr_eq(p, pic)) {
            self.pics.remove(index);
            self.update_pic_positions();
            return;
        }
        debug_assert!(
            false,
            "Missing pic with POC: {}",
            pic.borrow().pic_order_cnt
        );
    }

    /// Removes the pictures that are not used for reference and are already
    /// output, and frees them.
    pub fn delete_unused(&mut self) {
        self.pics.retain(|pic| {
            let pic = pic.borrow();
            !(pic.outputted && !pic.r#ref)
        });
        self.update_pic_positions();
    }

    /// Stores a picture in the DPB. The DPB takes ownership of its resources.
    pub fn store_pic(&mut self, pic: H264PictureRef) {
        debug_assert!(self.pics.len() < self.max_num_pics);
        {
            let mut p = pic.borrow_mut();
            p.dpb_position = self.pics.len() as i32;
        }
        self.pics.push(pic);
    }

    /// Removes all pictures from the DPB.
    pub fn clear(&mut self) {
        self.pics.clear();
    }

    /// The number of reference pictures in the DPB.
    pub fn count_ref_pics(&self) -> i32 {
        let mut ret = 0;
        for pic in &self.pics {
            if pic.borrow().r#ref {
                ret += 1;
            }
        }
        ret
    }

    /// Marks all pictures in the DPB as unused for reference.
    pub fn mark_all_unused_for_ref(&mut self) {
        for pic in &self.pics {
            pic.borrow_mut().r#ref = false;
        }
    }

    /// The short-term reference picture with `pic_num`, if there is one.
    pub fn get_short_ref_pic_by_pic_num(&self, pic_num: i32) -> Option<H264PictureRef> {
        self.pics
            .iter()
            .find(|pic| {
                let pic = pic.borrow();
                pic.r#ref && !pic.long_term && pic.pic_num == pic_num
            })
            .cloned()
    }

    /// The long-term reference picture with `long_term_pic_num`, if there is
    /// one.
    pub fn get_long_ref_pic_by_long_term_pic_num(&self, pic_num: i32) -> Option<H264PictureRef> {
        self.pics
            .iter()
            .find(|pic| {
                let pic = pic.borrow();
                pic.r#ref && pic.long_term && pic.long_term_pic_num == pic_num
            })
            .cloned()
    }

    /// The long-term reference picture with long term reference index `idx`,
    /// if there is one.
    pub fn get_long_ref_pic_by_long_term_idx(&self, idx: i32) -> Option<H264PictureRef> {
        self.pics
            .iter()
            .find(|pic| {
                let pic = pic.borrow();
                pic.r#ref && pic.long_term && pic.long_term_frame_idx == idx
            })
            .cloned()
    }

    /// The short-term reference picture with the lowest `frame_num_wrap`. Used
    /// for sliding window memory management. The first one wins a tie.
    pub fn get_lowest_frame_num_wrap_short_ref_pic(&self) -> Option<H264PictureRef> {
        let mut ret: Option<H264PictureRef> = None;
        for pic in &self.pics {
            let candidate = pic.borrow();
            if !(candidate.r#ref && !candidate.long_term) {
                continue;
            }
            let replace = match &ret {
                None => true,
                Some(current) => candidate.frame_num_wrap < current.borrow().frame_num_wrap,
            };
            if replace {
                drop(candidate);
                ret = Some(Rc::clone(pic));
            }
        }
        ret
    }

    /// Appends the pictures that are not output yet to `out`. The C++ comment
    /// says they are sorted by POC, but the C++ code does not sort them, and
    /// neither does this.
    pub fn get_not_outputted_pics_appending(&self, out: &mut H264PictureVector) {
        for pic in &self.pics {
            if !pic.borrow().outputted {
                out.push(Rc::clone(pic));
            }
        }
    }

    /// Appends all short-term reference pictures to `out`.
    pub fn get_short_term_ref_pics_appending(&self, out: &mut H264PictureVector) {
        for pic in &self.pics {
            let p = pic.borrow();
            if p.r#ref && !p.long_term {
                out.push(Rc::clone(pic));
            }
        }
    }

    /// Appends all long-term reference pictures to `out`.
    pub fn get_long_term_ref_pics_appending(&self, out: &mut H264PictureVector) {
        for pic in &self.pics {
            let p = pic.borrow();
            if p.r#ref && p.long_term {
                out.push(Rc::clone(pic));
            }
        }
    }

    /// Direct access to the DPB contents, in storage order. The C++
    /// `begin()`/`end()` and `rbegin()`/`rend()` are `iter()` and `.rev()` on
    /// it. The iterators are invalidated by the removal functions.
    pub fn iter(&self) -> std::slice::Iter<'_, H264PictureRef> {
        self.pics.iter()
    }

    /// The mutable form of [`H264DPB::iter`].
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, H264PictureRef> {
        self.pics.iter_mut()
    }

    pub fn size(&self) -> usize {
        self.pics.len()
    }

    pub fn is_full(&self) -> bool {
        self.pics.len() == self.max_num_pics
    }
}
