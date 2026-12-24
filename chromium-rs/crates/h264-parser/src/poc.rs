// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Picture order count computation (8.2.1).
//!
//! Ported from `media/parsers/h264_poc.{h,cc}`. Interlaced pictures are not
//! supported.
//!
//! The C++ does `int32_t` arithmetic that overflows on invalid input, which
//! is undefined behaviour. Here every step is checked, and overflow returns
//! `None` without changing the state.

use crate::types::{H264SliceHeader, H264Sps};

/// Computes picture order counts for successive slices of one stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct H264Poc {
    ref_pic_order_cnt_msb: i32,
    ref_pic_order_cnt_lsb: i32,
    prev_frame_num: i32,
    prev_frame_num_offset: i32,
    pending_mmco5: bool,
}

impl Default for H264Poc {
    fn default() -> Self {
        let mut poc = Self {
            ref_pic_order_cnt_msb: 0,
            ref_pic_order_cnt_lsb: 0,
            prev_frame_num: 0,
            prev_frame_num_offset: 0,
            pending_mmco5: false,
        };
        poc.reset();
        poc
    }
}

impl H264Poc {
    /// Creates a new computer with its state reset.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true if the last computed picture had MMCO5. Its POC was
    /// reported as 0 immediately, and the spec sets it to 0 only after
    /// decoding. This stays true until the next call to
    /// `compute_pic_order_cnt`.
    pub fn is_pending_mmco5(&self) -> bool {
        self.pending_mmco5
    }

    /// Resets the computation state. Call this after a seek, though it is not
    /// required.
    pub fn reset(&mut self) {
        // The C++ resets these too, which makes results reproducible for
        // broken streams.
        self.ref_pic_order_cnt_msb = 0;
        self.ref_pic_order_cnt_lsb = 0;
        self.prev_frame_num = 0;
        self.prev_frame_num_offset = 0;
        self.pending_mmco5 = false;
    }

    /// Returns the picture order count of the slice described by `hdr`, or
    /// `None` if the slice is interlaced or the parameters are invalid.
    ///
    /// The state is updated only on success.
    pub fn compute_pic_order_cnt(&mut self, sps: &H264Sps, hdr: &H264SliceHeader) -> Option<i32> {
        if hdr.field_pic_flag {
            return None;
        }
        let mmco5 = has_mmco5(hdr);
        match sps.pic_order_cnt_type {
            0 => {
                let max_pic_order_cnt_lsb = pow2_plus4(sps.log2_max_pic_order_cnt_lsb_minus4)?;
                self.poc_type0(hdr, mmco5, max_pic_order_cnt_lsb)
            }
            1 => {
                let max_frame_num = pow2_plus4(sps.log2_max_frame_num_minus4)?;
                self.poc_type1(sps, hdr, mmco5, max_frame_num)
            }
            2 => {
                let max_frame_num = pow2_plus4(sps.log2_max_frame_num_minus4)?;
                self.poc_type2(hdr, mmco5, max_frame_num)
            }
            _ => None,
        }
    }

    /// Computes the FrameNumOffset of 8-6 and 8-11.
    fn frame_num_offset(&self, hdr: &H264SliceHeader, max_frame_num: i32) -> Option<i32> {
        if hdr.idr_pic_flag {
            Some(0)
        } else if self.prev_frame_num > hdr.frame_num {
            self.prev_frame_num_offset.checked_add(max_frame_num)
        } else {
            Some(self.prev_frame_num_offset)
        }
    }

    /// Picture order count type 0 (8.2.1.1).
    fn poc_type0(&mut self, hdr: &H264SliceHeader, mmco5: bool, max_lsb: i32) -> Option<i32> {
        let (prev_msb, prev_lsb) = if hdr.idr_pic_flag {
            (0, 0)
        } else {
            (self.ref_pic_order_cnt_msb, self.ref_pic_order_cnt_lsb)
        };
        let lsb = hdr.pic_order_cnt_lsb;
        let half = max_lsb / 2;

        // 8-3. Detect wrapping when the LSB moves by at least half the range.
        let msb = if lsb < prev_lsb && prev_lsb.checked_sub(lsb)? >= half {
            prev_msb.checked_add(max_lsb)?
        } else if lsb > prev_lsb && lsb.checked_sub(prev_lsb)? > half {
            prev_msb.checked_sub(max_lsb)?
        } else {
            prev_msb
        };

        // 8-4, 8-5. Frames only, so top and bottom fields are both derived.
        let top_foc = msb.checked_add(lsb)?;
        let bottom_foc = top_foc.checked_add(hdr.delta_pic_order_cnt_bottom)?;

        // MMCO5 starts a new group, like an IDR. The POC is zero after
        // decoding, and it is reported as zero now.
        let poc = if mmco5 { 0 } else { top_foc.min(bottom_foc) };

        self.pending_mmco5 = mmco5;
        self.prev_frame_num = hdr.frame_num;
        if hdr.nal_ref_idc != 0 {
            if mmco5 {
                self.ref_pic_order_cnt_msb = 0;
                self.ref_pic_order_cnt_lsb = top_foc;
            } else {
                self.ref_pic_order_cnt_msb = msb;
                self.ref_pic_order_cnt_lsb = hdr.pic_order_cnt_lsb;
            }
        }
        Some(poc)
    }

    /// Picture order count type 1 (8.2.1.2).
    fn poc_type1(
        &mut self,
        sps: &H264Sps,
        hdr: &H264SliceHeader,
        mmco5: bool,
        max_frame_num: i32,
    ) -> Option<i32> {
        // 8-6. FrameNumOffset.
        let frame_num_offset = self.frame_num_offset(hdr, max_frame_num)?;

        // 8-7. AbsFrameNum.
        let mut abs_frame_num = if sps.num_ref_frames_in_pic_order_cnt_cycle != 0 {
            frame_num_offset.checked_add(hdr.frame_num)?
        } else {
            0
        };
        if hdr.nal_ref_idc == 0 && abs_frame_num > 0 {
            abs_frame_num -= 1;
        }

        // 8-9. expectedPicOrderCnt, from the cycle in the SPS.
        let mut expected_pic_order_cnt = 0i32;
        if abs_frame_num > 0 {
            let cycle_len = sps.num_ref_frames_in_pic_order_cnt_cycle;
            if cycle_len == 0 {
                return None;
            }
            // 8-8. The SPS parser keeps the cycle length below 255.
            let pic_order_cnt_cycle_cnt = (abs_frame_num - 1) / cycle_len;
            let frame_num_in_cycle = (abs_frame_num - 1) % cycle_len;
            expected_pic_order_cnt =
                pic_order_cnt_cycle_cnt.checked_mul(sps.expected_delta_per_pic_order_cnt_cycle)?;
            let last = usize::try_from(frame_num_in_cycle).ok()?;
            for i in 0..=last {
                let offset = *sps.offset_for_ref_frame.get(i)?;
                expected_pic_order_cnt = expected_pic_order_cnt.checked_add(offset)?;
            }
        }
        if hdr.nal_ref_idc == 0 {
            expected_pic_order_cnt =
                expected_pic_order_cnt.checked_add(sps.offset_for_non_ref_pic)?;
        }

        // 8-10. Top and bottom field order counts.
        let top_foc = expected_pic_order_cnt.checked_add(hdr.delta_pic_order_cnt0)?;
        let bottom_foc = top_foc
            .checked_add(sps.offset_for_top_to_bottom_field)?
            .checked_add(hdr.delta_pic_order_cnt1)?;

        let poc = if mmco5 { 0 } else { top_foc.min(bottom_foc) };

        self.pending_mmco5 = mmco5;
        self.prev_frame_num = hdr.frame_num;
        self.prev_frame_num_offset = if mmco5 { 0 } else { frame_num_offset };
        Some(poc)
    }

    /// Picture order count type 2 (8.2.1.3).
    fn poc_type2(&mut self, hdr: &H264SliceHeader, mmco5: bool, max_frame_num: i32) -> Option<i32> {
        // 8-11. FrameNumOffset.
        let frame_num_offset = self.frame_num_offset(hdr, max_frame_num)?;

        // 8-12, 8-13. tempPicOrderCnt.
        let temp_pic_order_cnt = if hdr.idr_pic_flag {
            0
        } else {
            let doubled = frame_num_offset
                .checked_add(hdr.frame_num)?
                .checked_mul(2)?;
            if hdr.nal_ref_idc == 0 {
                doubled.checked_sub(1)?
            } else {
                doubled
            }
        };

        let poc = if mmco5 { 0 } else { temp_pic_order_cnt };

        self.pending_mmco5 = mmco5;
        self.prev_frame_num = hdr.frame_num;
        self.prev_frame_num_offset = if mmco5 { 0 } else { frame_num_offset };
        Some(poc)
    }
}

/// Returns `1 << (log2_minus4 + 4)` as an `i32`, or `None` if it is out of
/// range.
fn pow2_plus4(log2_minus4: i32) -> Option<i32> {
    let shift = u32::try_from(log2_minus4.checked_add(4)?).ok()?;
    1i32.checked_shl(shift).filter(|&value| value > 0)
}

/// Returns true if the slice has memory management control operation 5.
fn has_mmco5(hdr: &H264SliceHeader) -> bool {
    // MMCO is only present for reference, non-IDR slices with adaptive
    // marking.
    if hdr.nal_ref_idc == 0 || hdr.idr_pic_flag || !hdr.adaptive_ref_pic_marking_mode_flag {
        return false;
    }
    for marking in &hdr.ref_pic_marking {
        match marking.memory_mgmnt_control_operation {
            5 => return true,
            // The list is terminated by operation 0.
            0 => return false,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // Port of media/parsers/h264_poc_unittest.cc.

    struct Fixture {
        sps: H264Sps,
        slice_hdr: H264SliceHeader,
        h264_poc: H264Poc,
        poc: Option<i32>,
    }

    impl Fixture {
        fn new() -> Self {
            let slice_hdr = H264SliceHeader {
                // Default every frame to be a reference frame.
                nal_ref_idc: 1,
                ..Default::default()
            };
            Self {
                sps: H264Sps::default(),
                slice_hdr,
                h264_poc: H264Poc::new(),
                poc: None,
            }
        }

        fn compute_poc(&mut self) {
            self.poc = self
                .h264_poc
                .compute_pic_order_cnt(&self.sps, &self.slice_hdr);
            // Clear MMCO5.
            self.slice_hdr.adaptive_ref_pic_marking_mode_flag = false;
            for marking in self.slice_hdr.ref_pic_marking.iter_mut().take(3) {
                marking.memory_mgmnt_control_operation = 0;
            }
        }

        // Also sets as a reference frame and unsets IDR, which is required for
        // memory management control operations to be parsed.
        fn set_mmco5(&mut self) {
            self.slice_hdr.nal_ref_idc = 1;
            self.slice_hdr.idr_pic_flag = false;
            self.slice_hdr.adaptive_ref_pic_marking_mode_flag = true;
            self.slice_hdr.ref_pic_marking[0].memory_mgmnt_control_operation = 6;
            self.slice_hdr.ref_pic_marking[1].memory_mgmnt_control_operation = 5;
            self.slice_hdr.ref_pic_marking[2].memory_mgmnt_control_operation = 0;
        }

        fn expect_poc(&mut self, expected: i32) {
            self.compute_poc();
            assert_eq!(self.poc, Some(expected));
        }
    }

    #[test]
    fn pic_order_cnt_type0() {
        let mut f = Fixture::new();
        f.sps.pic_order_cnt_type = 0;
        f.sps.log2_max_pic_order_cnt_lsb_minus4 = 0; // 16

        // Initial IDR with POC 0.
        f.slice_hdr.idr_pic_flag = true;
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame with POC lsb 8.
        f.slice_hdr.idr_pic_flag = false;
        f.slice_hdr.frame_num = 1;
        f.slice_hdr.pic_order_cnt_lsb = 8;
        f.expect_poc(8);

        // Ref frame with POC lsb 0. This should be detected as wrapping, as
        // the (negative) gap is at least half the maximum.
        f.slice_hdr.pic_order_cnt_lsb = 0;
        f.slice_hdr.frame_num = 2;
        f.expect_poc(16);

        // Ref frame with POC lsb 9. This should be detected as negative
        // wrapping, as the (positive) gap is more than half the maximum.
        f.slice_hdr.pic_order_cnt_lsb = 9;
        f.slice_hdr.frame_num = 3;
        f.expect_poc(9);
    }

    #[test]
    fn pic_order_cnt_type0_with_mmco5() {
        let mut f = Fixture::new();
        f.sps.pic_order_cnt_type = 0;
        f.sps.log2_max_pic_order_cnt_lsb_minus4 = 0; // 16

        // Initial IDR with POC 0.
        f.slice_hdr.idr_pic_flag = true;
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Skip ahead.
        f.slice_hdr.idr_pic_flag = false;
        f.slice_hdr.frame_num = 1;
        f.slice_hdr.pic_order_cnt_lsb = 8;
        f.expect_poc(8);

        f.slice_hdr.frame_num = 2;
        f.slice_hdr.pic_order_cnt_lsb = 0;
        f.expect_poc(16);

        f.slice_hdr.frame_num = 3;
        f.slice_hdr.pic_order_cnt_lsb = 8;
        f.expect_poc(24);

        // MMCO5 resets to 0.
        f.slice_hdr.frame_num = 4;
        f.slice_hdr.pic_order_cnt_lsb = 0;
        f.set_mmco5();
        f.expect_poc(0);

        // Still detected as positive wrapping.
        f.slice_hdr.frame_num = 5;
        f.slice_hdr.pic_order_cnt_lsb = 8;
        f.expect_poc(24);
    }

    #[test]
    fn pic_order_cnt_type1() {
        let mut f = Fixture::new();
        f.sps.pic_order_cnt_type = 1;
        f.sps.log2_max_frame_num_minus4 = 0; // 16
        f.sps.num_ref_frames_in_pic_order_cnt_cycle = 2;
        f.sps.expected_delta_per_pic_order_cnt_cycle = 3;
        f.sps.offset_for_ref_frame[0] = 1;
        f.sps.offset_for_ref_frame[1] = 2;

        // Initial IDR with POC 0.
        f.slice_hdr.idr_pic_flag = true;
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame.
        f.slice_hdr.idr_pic_flag = false;
        f.slice_hdr.frame_num = 1;
        f.expect_poc(1);

        // Ref frame.
        f.slice_hdr.frame_num = 2;
        f.expect_poc(3);

        // Ref frame.
        f.slice_hdr.frame_num = 3;
        f.expect_poc(4);

        // Ref frame.
        f.slice_hdr.frame_num = 4;
        f.expect_poc(6);

        // Ref frame, detected as wrapping (ie, this is frame 16).
        f.slice_hdr.frame_num = 0;
        f.expect_poc(24);
    }

    #[test]
    fn pic_order_cnt_type1_with_mmco5() {
        let mut f = Fixture::new();
        f.sps.pic_order_cnt_type = 1;
        f.sps.log2_max_frame_num_minus4 = 0; // 16
        f.sps.num_ref_frames_in_pic_order_cnt_cycle = 2;
        f.sps.expected_delta_per_pic_order_cnt_cycle = 3;
        f.sps.offset_for_ref_frame[0] = 1;
        f.sps.offset_for_ref_frame[1] = 2;

        // Initial IDR with POC 0.
        f.slice_hdr.idr_pic_flag = true;
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame.
        f.slice_hdr.idr_pic_flag = false;
        f.slice_hdr.frame_num = 1;
        f.expect_poc(1);

        // Ref frame, detected as wrapping.
        f.set_mmco5();
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame, wrapping from before has been cleared.
        f.slice_hdr.frame_num = 1;
        f.expect_poc(1);
    }

    // |frame_num| values may be duplicated by non-reference frames.
    #[test]
    fn pic_order_cnt_type1_dup_frame_num() {
        let mut f = Fixture::new();
        f.sps.pic_order_cnt_type = 1;
        f.sps.log2_max_frame_num_minus4 = 0; // 16
        f.sps.num_ref_frames_in_pic_order_cnt_cycle = 2;
        f.sps.expected_delta_per_pic_order_cnt_cycle = 3;
        f.sps.offset_for_ref_frame[0] = 1;
        f.sps.offset_for_ref_frame[1] = 2;

        // Initial IDR with POC 0.
        f.slice_hdr.idr_pic_flag = true;
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame.
        f.slice_hdr.idr_pic_flag = false;
        f.slice_hdr.frame_num = 1;
        f.expect_poc(1);

        // Duplicate |frame_num| frame.
        f.slice_hdr.nal_ref_idc = 0;
        f.slice_hdr.frame_num = 1;
        f.slice_hdr.delta_pic_order_cnt0 = 2;
        f.expect_poc(2);
    }

    #[test]
    fn pic_order_cnt_type2() {
        let mut f = Fixture::new();
        f.sps.pic_order_cnt_type = 2;

        // Initial IDR with POC 0.
        f.slice_hdr.idr_pic_flag = true;
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame.
        f.slice_hdr.idr_pic_flag = false;
        f.slice_hdr.frame_num = 1;
        f.expect_poc(2);

        // Ref frame.
        f.slice_hdr.frame_num = 2;
        f.expect_poc(4);

        // Ref frame.
        f.slice_hdr.frame_num = 3;
        f.expect_poc(6);

        // Ref frame.
        f.slice_hdr.frame_num = 4;
        f.expect_poc(8);

        // Ref frame, detected as wrapping (ie, this is frame 16).
        f.slice_hdr.frame_num = 0;
        f.expect_poc(32);
    }

    #[test]
    fn pic_order_cnt_type2_with_mmco5() {
        let mut f = Fixture::new();
        f.sps.pic_order_cnt_type = 2;

        // Initial IDR with POC 0.
        f.slice_hdr.idr_pic_flag = true;
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame.
        f.slice_hdr.idr_pic_flag = false;
        f.slice_hdr.frame_num = 1;
        f.expect_poc(2);

        // Ref frame, detected as wrapping.
        f.set_mmco5();
        f.slice_hdr.frame_num = 0;
        f.expect_poc(0);

        // Ref frame, wrapping from before has been cleared.
        f.slice_hdr.frame_num = 1;
        f.expect_poc(2);
    }

    #[test]
    fn interlaced_and_invalid_inputs_are_rejected() {
        let mut poc = H264Poc::new();
        let sps = H264Sps::default();
        let field = H264SliceHeader {
            field_pic_flag: true,
            ..Default::default()
        };
        assert_eq!(poc.compute_pic_order_cnt(&sps, &field), None);

        // pic_order_cnt_type 3 is not defined.
        let bad_type = H264Sps {
            pic_order_cnt_type: 3,
            ..Default::default()
        };
        assert_eq!(
            poc.compute_pic_order_cnt(&bad_type, &H264SliceHeader::default()),
            None
        );

        // Type 1 with an empty cycle. AbsFrameNum is then always 0, so the
        // cycle is never used and the POC is 0.
        let type1 = H264Sps {
            pic_order_cnt_type: 1,
            ..Default::default()
        };
        let hdr = H264SliceHeader {
            nal_ref_idc: 1,
            frame_num: 1,
            ..Default::default()
        };
        assert_eq!(poc.compute_pic_order_cnt(&type1, &hdr), Some(0));

        // An out-of-range log2 value is rejected rather than shifted.
        let huge_log2 = H264Sps {
            log2_max_pic_order_cnt_lsb_minus4: 40,
            ..Default::default()
        };
        assert_eq!(
            poc.compute_pic_order_cnt(&huge_log2, &H264SliceHeader::default()),
            None
        );
    }
}
