// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/parsers/h265_poc.h` and `media/parsers/h265_poc.cc`.
//!
//! [`H265Poc`] computes the picture order count of H.265 slices. It keeps the
//! state of the previous reference picture between calls.

use media_parsers_s1::h265_nalu_parser::H265Nalu;
use media_parsers_s2::{H265SliceHeader, H265PPS, H265SPS};

/// `H265POC`: the picture order count of each slice of a stream.
#[derive(Debug)]
pub struct H265Poc {
    ref_pic_order_cnt_msb: i32,
    ref_pic_order_cnt_lsb: i32,
    /// Indicates whether or not this is the first picture processed.
    first_picture: bool,
}

impl Default for H265Poc {
    fn default() -> Self {
        Self::new()
    }
}

impl H265Poc {
    /// `H265POC::H265POC`.
    pub fn new() -> Self {
        let mut poc = Self {
            ref_pic_order_cnt_msb: 0,
            ref_pic_order_cnt_lsb: 0,
            first_picture: true,
        };
        poc.reset();
        poc
    }

    /// `H265POC::Reset`: clears the computation state.
    pub fn reset(&mut self) {
        self.ref_pic_order_cnt_msb = 0;
        self.ref_pic_order_cnt_lsb = 0;
        self.first_picture = true;
    }

    /// `H265POC::ComputePicOrderCnt`: returns the picture order count for a
    /// slice, and updates the state of the previous reference picture.
    ///
    /// The shift `1 << (log2_max_pic_order_cnt_lsb_minus4 + 4)` and the sums of
    /// the computation wrap around instead of overflowing. The parser keeps
    /// `log2_max_pic_order_cnt_lsb_minus4` in 0 to 12, where no wrapping happens.
    pub fn compute_pic_order_cnt(
        &mut self,
        sps: &H265SPS,
        _pps: &H265PPS,
        slice_hdr: &H265SliceHeader<'_>,
    ) -> i32 {
        let max_pic_order_cnt_lsb =
            1_i32.wrapping_shl((sps.log2_max_pic_order_cnt_lsb_minus4.wrapping_add(4)) as u32);

        // 8.1.3
        let no_rasl_output_flag = if slice_hdr.irap_pic {
            (slice_hdr.nal_unit_type >= H265Nalu::BLA_W_LP
                && slice_hdr.nal_unit_type <= H265Nalu::IDR_N_LP)
                || self.first_picture
        } else {
            false
        };

        let pic_order_cnt_msb = if !slice_hdr.irap_pic || !no_rasl_output_flag {
            let prev_pic_order_cnt_lsb = self.ref_pic_order_cnt_lsb;
            let prev_pic_order_cnt_msb = self.ref_pic_order_cnt_msb;
            let half = max_pic_order_cnt_lsb / 2;
            if slice_hdr.slice_pic_order_cnt_lsb < prev_pic_order_cnt_lsb
                && prev_pic_order_cnt_lsb.wrapping_sub(slice_hdr.slice_pic_order_cnt_lsb) >= half
            {
                prev_pic_order_cnt_msb.wrapping_add(max_pic_order_cnt_lsb)
            } else if slice_hdr.slice_pic_order_cnt_lsb > prev_pic_order_cnt_lsb
                && slice_hdr
                    .slice_pic_order_cnt_lsb
                    .wrapping_sub(prev_pic_order_cnt_lsb)
                    > half
            {
                prev_pic_order_cnt_msb.wrapping_sub(max_pic_order_cnt_lsb)
            } else {
                prev_pic_order_cnt_msb
            }
        } else {
            0
        };

        // 8.3.1 Decoding process for picture order count.
        if slice_hdr.temporal_id == 0
            && (slice_hdr.nal_unit_type < H265Nalu::RADL_N
                || slice_hdr.nal_unit_type > H265Nalu::RSV_VCL_N14)
        {
            self.ref_pic_order_cnt_lsb = slice_hdr.slice_pic_order_cnt_lsb;
            self.ref_pic_order_cnt_msb = pic_order_cnt_msb;
        }

        let pic_order_cnt = pic_order_cnt_msb.wrapping_add(slice_hdr.slice_pic_order_cnt_lsb);
        self.first_picture = false;
        pic_order_cnt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the slices of one stream. Each slice is the NAL unit type, whether
    /// it is an IRAP picture, and its POC LSB, with the expected POC.
    fn run(log2_max_pic_order_cnt_lsb_minus4: i32, slices: &[(i32, bool, i32, i32)]) {
        let sps = H265SPS {
            log2_max_pic_order_cnt_lsb_minus4,
            ..H265SPS::default()
        };
        let pps = H265PPS::default();
        let mut poc = H265Poc::new();
        for &(nal_unit_type, irap_pic, lsb, expected) in slices {
            let slice_hdr = H265SliceHeader {
                nal_unit_type,
                temporal_id: 0,
                irap_pic,
                slice_pic_order_cnt_lsb: lsb,
                ..H265SliceHeader::default()
            };
            assert_eq!(poc.compute_pic_order_cnt(&sps, &pps, &slice_hdr), expected);
        }
    }

    #[test]
    fn pic_order_cnt() {
        let idr = H265Nalu::IDR_N_LP;
        let trail = H265Nalu::TRAIL_R;
        let tsa = H265Nalu::TSA_N;
        run(
            7,
            &[
                // Initial I frame with POC 0.
                (idr, true, 0, 0),
                // P frame with POC lsb 4.
                (trail, false, 4, 4),
                // B frame with POC lsb 2.
                (trail, false, 2, 2),
                // B frame with POC lsb 1.
                (tsa, false, 1, 1),
                // B frame with POC lsb 3.
                (tsa, false, 3, 3),
                // P frame with POC lsb 8.
                (trail, false, 8, 8),
                // B Ref frame with POC lsb 6.
                (trail, false, 6, 6),
                // B frame with POC lsb 5.
                (tsa, false, 5, 5),
                // B frame with POC lsb 7.
                (tsa, false, 7, 7),
                // P frame with POC lsb 12.
                (trail, false, 12, 12),
                // B frame with POC lsb 10.
                (trail, false, 10, 10),
                // B frame with POC lsb 9.
                (tsa, false, 9, 9),
                // B frame with POC lsb 11.
                (tsa, false, 11, 11),
                // P frame with POC lsb 16.
                (trail, false, 16, 16),
                // B frame with POC lsb 14.
                (trail, false, 14, 14),
                // B frame with POC lsb 13.
                (tsa, false, 13, 13),
                // B frame with POC lsb 15.
                (tsa, false, 15, 15),
            ],
        );
    }

    #[test]
    fn pic_order_cnt_in_order() {
        let idr = H265Nalu::IDR_W_RADL;
        let trail = H265Nalu::TRAIL_R;
        let mut slices = vec![(idr, true, 0, 0)];
        // P frames with POC lsb 1 to 29.
        slices.extend((1..=29).map(|lsb| (trail, false, lsb, lsb)));
        // I frame with POC 0, then P frames with POC lsb 1 and 2.
        slices.push((idr, true, 0, 0));
        slices.push((trail, false, 1, 1));
        slices.push((trail, false, 2, 2));
        run(12, &slices);
    }
}
