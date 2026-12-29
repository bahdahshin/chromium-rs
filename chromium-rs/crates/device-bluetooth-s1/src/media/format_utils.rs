// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/windows/format_utils.cc`, only the function that does not use
//! `DXGI_FORMAT`. The other functions of the file, and the header
//! `format_utils.h`, need the `DXGI_FORMAT` values of `dxgi.h`, which are not
//! in the source tree.

use ui_gfx_s3::color_space::{ColorSpace, MatrixID, PrimaryID};

/// `media::GetEncoderOutputColorSpaceFromInputColorSpace`. An RGB input gets
/// a YUV matrix that matches its primaries, and keeps its range.
pub fn get_encoder_output_color_space_from_input_color_space(
    input_color_space: &ColorSpace,
) -> ColorSpace {
    let mut output_color_space = *input_color_space;
    if input_color_space.get_matrix_id() == MatrixID::Rgb {
        if input_color_space.get_primary_id() == PrimaryID::Smpte170M {
            output_color_space = input_color_space
                .get_with_matrix_and_range(MatrixID::Smpte170M, input_color_space.get_range_id());
        } else if input_color_space.get_primary_id() == PrimaryID::Bt2020 {
            output_color_space = input_color_space
                .get_with_matrix_and_range(MatrixID::Bt2020Ncl, input_color_space.get_range_id());
        } else {
            output_color_space = input_color_space
                .get_with_matrix_and_range(MatrixID::Bt709, input_color_space.get_range_id());
        }
    }
    output_color_space
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_input_gets_the_matrix_of_its_primaries_and_keeps_its_range() {
        let smpte = ColorSpace::from_ids(
            PrimaryID::Smpte170M,
            ui_gfx_s3::color_space::TransferID::Bt709,
            MatrixID::Rgb,
            ui_gfx_s3::color_space::RangeID::Limited,
        );
        let out = get_encoder_output_color_space_from_input_color_space(&smpte);
        assert_eq!(out.get_matrix_id(), MatrixID::Smpte170M);
        assert_eq!(out.get_primary_id(), PrimaryID::Smpte170M);
        assert_eq!(out.get_range_id(), ui_gfx_s3::color_space::RangeID::Limited);

        let bt2020 = ColorSpace::from_ids(
            PrimaryID::Bt2020,
            ui_gfx_s3::color_space::TransferID::Bt709,
            MatrixID::Rgb,
            ui_gfx_s3::color_space::RangeID::Full,
        );
        let out = get_encoder_output_color_space_from_input_color_space(&bt2020);
        assert_eq!(out.get_matrix_id(), MatrixID::Bt2020Ncl);
        assert_eq!(out.get_range_id(), ui_gfx_s3::color_space::RangeID::Full);

        let srgb = ColorSpace::create_srgb();
        let out = get_encoder_output_color_space_from_input_color_space(&srgb);
        assert_eq!(out.get_matrix_id(), MatrixID::Bt709);
        assert_eq!(out.get_primary_id(), PrimaryID::Bt709);
    }

    #[test]
    fn yuv_input_is_returned_unchanged() {
        let yuv = ColorSpace::from_ids(
            PrimaryID::Bt2020,
            ui_gfx_s3::color_space::TransferID::Bt709,
            MatrixID::Smpte170M,
            ui_gfx_s3::color_space::RangeID::Limited,
        );
        let out = get_encoder_output_color_space_from_input_color_space(&yuv);
        assert_eq!(out.get_matrix_id(), MatrixID::Smpte170M);
        assert_eq!(out.get_primary_id(), PrimaryID::Bt2020);
        assert_eq!(out.get_range_id(), ui_gfx_s3::color_space::RangeID::Limited);
    }
}
