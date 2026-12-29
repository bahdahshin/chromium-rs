// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `video_color_space.rs`, from
//! `media/base/video_color_space_unittest.cc`.
//!
//! The `TestWithParam` round-trip cases are a loop over a table, with the
//! same names in the assertion messages. The tests that only print
//! `ToString()` in a failure message do not check the text.

use super::*;
use ui_gfx_s3::color_space::{
    ColorSpace, MatrixID as GfxMatrixID, PrimaryID as GfxPrimaryID, RangeID,
    TransferID as GfxTransferID,
};

fn cs(
    primaries: PrimaryID,
    transfer: TransferID,
    matrix: MatrixID,
    range: RangeID,
) -> VideoColorSpace {
    VideoColorSpace::new(primaries, transfer, matrix, range)
}

#[test]
fn invalid_color_space() {
    let video_cs = VideoColorSpace::default();
    assert!(!video_cs.is_specified());
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(!gfx_cs.is_valid());
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(guessed_cs, ColorSpace::create_rec709());
}

#[test]
fn partially_valid() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Invalid,
    );
    assert!(!video_cs.is_specified());
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(!gfx_cs.is_valid());
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt709,
            GfxTransferID::Bt709,
            GfxMatrixID::Bt709,
            RangeID::Limited
        )
    );
}

#[test]
fn unknown_video() {
    // Invalid video spaces should be BT709.
    let invalid_video_color_space = cs(
        PrimaryID::Invalid,
        TransferID::Invalid,
        MatrixID::Invalid,
        RangeID::Limited,
    );
    let unknown = invalid_video_color_space.guess_gfx_color_space();
    assert_eq!(
        unknown,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt709,
            GfxTransferID::Bt709,
            GfxMatrixID::Bt709,
            RangeID::Limited
        )
    );
}

#[test]
fn is_hdr() {
    let video_cs = VideoColorSpace::rec709();
    assert!(!video_cs.is_hdr());

    let video_cs_smpte2084 = cs(
        PrimaryID::Bt2020,
        TransferID::Smpte2084,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    assert!(video_cs_smpte2084.is_hdr());

    let video_cs_arib_std_b67 = cs(
        PrimaryID::Bt2020,
        TransferID::AribStdB67,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    assert!(video_cs_arib_std_b67.is_hdr());

    // BT.2020 with SDR transfer functions is not HDR.
    let video_cs_bt2020_sdr = cs(
        PrimaryID::Bt2020,
        TransferID::Bt2020Ten,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    assert!(!video_cs_bt2020_sdr.is_hdr());
}

#[test]
fn guess_bt2020_from_primaries() {
    let video_cs = cs(
        PrimaryID::Bt2020,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt2020,
            GfxTransferID::Bt2020Ten,
            GfxMatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_bt2020_from_pq_transfer() {
    // PQ transfer function strongly indicates BT2020 (used in HDR10).
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Smpte2084,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt2020,
            GfxTransferID::Pq,
            GfxMatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_bt2020_from_hlg_transfer() {
    // HLG transfer function strongly indicates BT2020 (used in HLG HDR).
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::AribStdB67,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt2020,
            GfxTransferID::Hlg,
            GfxMatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_bt2020_from_bt2020_10_transfer() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Bt2020Ten,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt2020,
            GfxTransferID::Bt2020Ten,
            GfxMatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_bt2020_from_bt2020_12_transfer() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Bt2020Twelve,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt2020,
            GfxTransferID::Bt2020Twelve,
            GfxMatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_bt2020_from_matrix() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Unspecified,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt2020,
            GfxTransferID::Bt2020Ten,
            GfxMatrixID::Bt2020Ncl,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_bt709_from_partial_hints() {
    // When only BT.709 hints are present, should guess BT.709 (not BT.2020).
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    let guessed_cs = video_cs.guess_gfx_color_space();
    assert!(guessed_cs.is_valid());
    assert_eq!(
        guessed_cs,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt709,
            GfxTransferID::Bt709,
            GfxMatrixID::Bt709,
            RangeID::Limited
        )
    );
}

struct RoundTripTestCase {
    name: &'static str,
    primary: PrimaryID,
    transfer: TransferID,
    matrix: MatrixID,
    range: RangeID,
}

fn round_trip_cases() -> Vec<RoundTripTestCase> {
    let c = |name, primary, transfer, matrix, range| RoundTripTestCase {
        name,
        primary,
        transfer,
        matrix,
        range,
    };
    vec![
        c(
            "BT709_standard",
            PrimaryID::Bt709,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        c(
            "SMPTE170M_BT601",
            PrimaryID::Smpte170M,
            TransferID::Smpte170M,
            MatrixID::Smpte170M,
            RangeID::Limited,
        ),
        c(
            "BT2020_HDR10",
            PrimaryID::Bt2020,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        ),
        c(
            "BT2020_HLG",
            PrimaryID::Bt2020,
            TransferID::AribStdB67,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        ),
        c(
            "P3_HDR10",
            PrimaryID::SmpteEg4321,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        ),
        c(
            "JPEG",
            PrimaryID::Bt709,
            TransferID::Iec61966Part21,
            MatrixID::Smpte170M,
            RangeID::Full,
        ),
        c(
            "BT2020_10bit",
            PrimaryID::Bt2020,
            TransferID::Bt2020Ten,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        ),
        // BT2020_CL (MatrixID 10) is no longer supported. It maps to
        // INVALID, so it has no round-trip case.
        c(
            "DCI_cinema_HDR_full",
            PrimaryID::SmpteRp4312,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            RangeID::Full,
        ),
        c(
            "legacy_NTSC",
            PrimaryID::Bt470M,
            TransferID::Gamma22,
            MatrixID::Fcc,
            RangeID::Limited,
        ),
        c(
            "legacy_PAL",
            PrimaryID::Bt470BG,
            TransferID::Gamma28,
            MatrixID::Bt470BG,
            RangeID::Limited,
        ),
        c(
            "SMPTE240M_early_HDTV",
            PrimaryID::Smpte240M,
            TransferID::Smpte240M,
            MatrixID::Smpte240M,
            RangeID::Limited,
        ),
        c(
            "FILM_generic",
            PrimaryID::Film,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        c(
            "BT709_linear",
            PrimaryID::Bt709,
            TransferID::Linear,
            MatrixID::Bt709,
            RangeID::Full,
        ),
        c(
            "BT709_log",
            PrimaryID::Bt709,
            TransferID::Log,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        c(
            "BT709_log_sqrt",
            PrimaryID::Bt709,
            TransferID::LogSqrt,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        c(
            "IEC61966_2_4",
            PrimaryID::Bt709,
            TransferID::Iec61966Part24,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        c(
            "BT1361_ECG",
            PrimaryID::Bt709,
            TransferID::Bt1361Ecg,
            MatrixID::Bt709,
            RangeID::Limited,
        ),
        c(
            "YCOCG_PQ",
            PrimaryID::Bt2020,
            TransferID::Smpte2084,
            MatrixID::YCoCg,
            RangeID::Limited,
        ),
        c(
            "YDZDX_PQ",
            PrimaryID::Bt2020,
            TransferID::Smpte2084,
            MatrixID::YDzDx,
            RangeID::Limited,
        ),
    ]
}

#[test]
fn round_trip() {
    for tc in round_trip_cases() {
        let original = cs(tc.primary, tc.transfer, tc.matrix, tc.range);
        let gfx_cs = original.to_gfx_color_space();
        assert!(
            gfx_cs.is_valid(),
            "{}: ToGfxColorSpace() returned invalid for: {}",
            tc.name,
            original.to_string_form()
        );
        let result = VideoColorSpace::from_gfx_color_space(&gfx_cs);
        assert_eq!(
            original,
            result,
            "{}: Round-trip failed. Original: {} Result: {}",
            tc.name,
            original.to_string_form(),
            result.to_string_form()
        );
    }
}

#[test]
fn rgb_matrix_round_trips() {
    let original = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Rgb,
        RangeID::Full,
    );
    let gfx_cs = original.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_matrix_id(), GfxMatrixID::Gbr);
    let result = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(result.matrix(), MatrixID::Rgb);
}

#[test]
fn xyz_cinema_rgb_matrix_round_trips() {
    let original = cs(
        PrimaryID::SmpteSt4281,
        TransferID::SmpteSt4281,
        MatrixID::Rgb,
        RangeID::Full,
    );
    let gfx_cs = original.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_matrix_id(), GfxMatrixID::Gbr);
    let result = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(result.matrix(), MatrixID::Rgb);
}

#[test]
fn guess_only_bt2020_primary() {
    let video_cs = cs(
        PrimaryID::Bt2020,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Bt2020);
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Bt2020Ten);
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Bt2020Ncl);
    assert_eq!(guessed.get_range_id(), RangeID::Derived);
}

#[test]
fn guess_only_pq_transfer() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Smpte2084,
        MatrixID::Unspecified,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Pq);
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Bt2020);
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Bt2020Ncl);
}

#[test]
fn guess_only_hlg_transfer() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::AribStdB67,
        MatrixID::Unspecified,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Hlg);
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Bt2020);
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Bt2020Ncl);
}

#[test]
fn guess_only_bt2020_ncl_matrix() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Unspecified,
        MatrixID::Bt2020Ncl,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Bt2020Ncl);
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Bt2020);
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Bt2020Ten);
    assert_eq!(guessed.get_range_id(), RangeID::Derived);
}

#[test]
fn guess_only_full_range() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Full,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Bt709);
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Bt709);
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Bt709);
    assert_eq!(guessed.get_range_id(), RangeID::Full);
}

#[test]
fn guess_bt2020_primary_and_pq_transfer() {
    let video_cs = cs(
        PrimaryID::Bt2020,
        TransferID::Smpte2084,
        MatrixID::Unspecified,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Bt2020);
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Pq);
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Bt2020Ncl);
    assert_eq!(guessed.get_range_id(), RangeID::Derived);
}

#[test]
fn guess_transfer_and_matrix_smpte170m() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Smpte170M,
        MatrixID::Smpte170M,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Smpte170M);
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Smpte170M);
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Smpte170M);
    assert_eq!(guessed.get_range_id(), RangeID::Derived);
}

#[test]
fn guess_missing_primary() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert_eq!(
        guessed,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt709,
            GfxTransferID::Bt709,
            GfxMatrixID::Bt709,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_missing_transfer() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Unspecified,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert_eq!(
        guessed,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt709,
            GfxTransferID::Bt709,
            GfxMatrixID::Bt709,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_missing_matrix() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert_eq!(
        guessed,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt709,
            GfxTransferID::Bt709,
            GfxMatrixID::Bt709,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_missing_range() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert_eq!(
        guessed,
        ColorSpace::from_ids(
            GfxPrimaryID::Bt709,
            GfxTransferID::Bt709,
            GfxMatrixID::Bt709,
            RangeID::Limited
        )
    );
}

#[test]
fn guess_conflicting_bits_higher_wins() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Unspecified,
        MatrixID::Bt470BG,
        RangeID::Invalid,
    );
    let guessed = video_cs.guess_gfx_color_space();
    assert!(guessed.is_valid());
    assert_eq!(guessed.get_primary_id(), GfxPrimaryID::Bt709);
    assert_eq!(guessed.get_transfer_id(), GfxTransferID::Bt709);
    assert_eq!(guessed.get_matrix_id(), GfxMatrixID::Bt470BG);
}

#[test]
fn widegamut_sdr_bt2020_primary_bt709_transfer() {
    let video_cs = cs(
        PrimaryID::Bt2020,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_primary_id(), GfxPrimaryID::Bt2020);
    assert_eq!(gfx_cs.get_transfer_id(), GfxTransferID::Bt709);
    assert_eq!(gfx_cs.get_matrix_id(), GfxMatrixID::Bt709);
}

#[test]
fn rgb_matrix_limited_range() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Rgb,
        RangeID::Limited,
    );
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_matrix_id(), GfxMatrixID::Gbr);
    assert_eq!(gfx_cs.get_range_id(), RangeID::Limited);
}

#[test]
fn dci_primaries_with_gamma22() {
    let video_cs = cs(
        PrimaryID::SmpteRp4312,
        TransferID::Gamma22,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_primary_id(), GfxPrimaryID::SmpteRp4312);
    assert_eq!(gfx_cs.get_transfer_id(), GfxTransferID::Gamma22);
}

#[test]
fn hlg_full_range() {
    let video_cs = cs(
        PrimaryID::Bt2020,
        TransferID::AribStdB67,
        MatrixID::Bt2020Ncl,
        RangeID::Full,
    );
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_transfer_id(), GfxTransferID::Hlg);
    assert_eq!(gfx_cs.get_range_id(), RangeID::Full);
}

#[test]
fn bt601_primary_bt2020_matrix() {
    let video_cs = cs(
        PrimaryID::Smpte170M,
        TransferID::Smpte170M,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_primary_id(), GfxPrimaryID::Smpte170M);
    assert_eq!(gfx_cs.get_matrix_id(), GfxMatrixID::Bt2020Ncl);
}

#[test]
fn log_transfer_wide_gamut() {
    let video_cs = cs(
        PrimaryID::Bt2020,
        TransferID::Log,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(gfx_cs.get_transfer_id(), GfxTransferID::Log);
    assert_eq!(gfx_cs.get_primary_id(), GfxPrimaryID::Bt2020);
}

#[test]
fn ebu3213e_primary_maps_to_valid() {
    let video_cs = cs(
        PrimaryID::Ebu3213E,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    let gfx_cs = video_cs.to_gfx_color_space();
    assert!(gfx_cs.is_valid());
    assert_eq!(GfxPrimaryID::Ebu3213E, gfx_cs.get_primary_id());
}

#[test]
fn all_primary_id_values_do_not_crash() {
    let max = PrimaryID::MAX_VALUE as i32;
    for i in 1..=max {
        let pid = VideoColorSpace::get_primary_id(i);
        if pid == PrimaryID::Invalid || pid == PrimaryID::Unspecified {
            continue;
        }
        let video_cs = cs(pid, TransferID::Bt709, MatrixID::Bt709, RangeID::Limited);
        let _ = video_cs.to_gfx_color_space();
        let _ = video_cs.guess_gfx_color_space();
    }
}

#[test]
fn all_transfer_id_values_produce_valid_color_space() {
    let max = TransferID::MAX_VALUE as i32;
    for i in 1..=max {
        let tid = VideoColorSpace::get_transfer_id(i);
        if tid == TransferID::Invalid || tid == TransferID::Unspecified {
            continue;
        }
        let video_cs = cs(PrimaryID::Bt709, tid, MatrixID::Bt709, RangeID::Limited);
        let gfx_cs = video_cs.to_gfx_color_space();
        assert!(gfx_cs.is_valid(), "TransferID {} produced invalid", i);
        let _ = video_cs.guess_gfx_color_space();
    }
}

#[test]
fn all_matrix_id_values_produce_valid_color_space() {
    for i in 0..=11 {
        let mid = VideoColorSpace::get_matrix_id(i);
        if mid == MatrixID::Invalid || mid == MatrixID::Unspecified {
            continue;
        }
        let video_cs = cs(PrimaryID::Bt709, TransferID::Bt709, mid, RangeID::Limited);
        let gfx_cs = video_cs.to_gfx_color_space();
        assert!(gfx_cs.is_valid(), "MatrixID {} produced invalid", i);
        let _ = video_cs.guess_gfx_color_space();
    }
}

#[test]
fn both_range_id_values_round_trip() {
    for range in [RangeID::Limited, RangeID::Full] {
        let video_cs = cs(PrimaryID::Bt709, TransferID::Bt709, MatrixID::Bt709, range);
        let gfx_cs = video_cs.to_gfx_color_space();
        assert!(gfx_cs.is_valid());
        assert_eq!(gfx_cs.get_range_id(), range);
        let result = VideoColorSpace::from_gfx_color_space(&gfx_cs);
        assert_eq!(result.range(), range);
    }
}

#[test]
fn get_primary_id_rejects_invalid_values() {
    assert_eq!(VideoColorSpace::get_primary_id(0), PrimaryID::Invalid);
    assert_eq!(VideoColorSpace::get_primary_id(3), PrimaryID::Invalid);
    assert_eq!(VideoColorSpace::get_primary_id(13), PrimaryID::Invalid);
    assert_eq!(VideoColorSpace::get_primary_id(21), PrimaryID::Invalid);
    assert_eq!(VideoColorSpace::get_primary_id(23), PrimaryID::Invalid);
    assert_eq!(VideoColorSpace::get_primary_id(-1), PrimaryID::Invalid);
}

#[test]
fn get_transfer_id_rejects_invalid_values() {
    assert_eq!(VideoColorSpace::get_transfer_id(0), TransferID::Invalid);
    assert_eq!(VideoColorSpace::get_transfer_id(3), TransferID::Invalid);
    assert_eq!(VideoColorSpace::get_transfer_id(19), TransferID::Invalid);
    assert_eq!(VideoColorSpace::get_transfer_id(-1), TransferID::Invalid);
}

#[test]
fn get_matrix_id_rejects_invalid_values() {
    assert_eq!(VideoColorSpace::get_matrix_id(3), MatrixID::Invalid);
    assert_eq!(VideoColorSpace::get_matrix_id(12), MatrixID::Invalid);
    assert_eq!(VideoColorSpace::get_matrix_id(-1), MatrixID::Invalid);
}

#[test]
fn from_gfx_create_srgb() {
    let vcs = VideoColorSpace::from_gfx_color_space(&ColorSpace::create_srgb());
    assert_eq!(vcs.primaries(), PrimaryID::Bt709);
    assert_eq!(vcs.transfer(), TransferID::Iec61966Part21);
    assert_eq!(vcs.matrix(), MatrixID::Rgb);
    assert_eq!(vcs.range(), RangeID::Full);
}

#[test]
fn from_gfx_create_hdr10() {
    let vcs = VideoColorSpace::from_gfx_color_space(&ColorSpace::create_hdr10());
    assert_eq!(vcs.primaries(), PrimaryID::Bt2020);
    assert_eq!(vcs.transfer(), TransferID::Smpte2084);
    assert_eq!(vcs.matrix(), MatrixID::Rgb);
    assert_eq!(vcs.range(), RangeID::Full);
}

#[test]
fn from_gfx_create_hlg() {
    let vcs = VideoColorSpace::from_gfx_color_space(&ColorSpace::create_hlg());
    assert_eq!(vcs.primaries(), PrimaryID::Bt2020);
    assert_eq!(vcs.transfer(), TransferID::AribStdB67);
    assert_eq!(vcs.matrix(), MatrixID::Rgb);
    assert_eq!(vcs.range(), RangeID::Full);
}

#[test]
fn from_gfx_gbr_matrix_maps_to_rgb() {
    let gfx_cs = ColorSpace::from_ids(
        GfxPrimaryID::Bt709,
        GfxTransferID::Bt709,
        GfxMatrixID::Gbr,
        RangeID::Full,
    );
    let vcs = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(vcs.matrix(), MatrixID::Rgb);
}

#[test]
fn from_gfx_adobe_rgb_primary_returns_invalid() {
    let gfx_cs = ColorSpace::from_ids(
        GfxPrimaryID::AdobeRgb,
        GfxTransferID::Srgb,
        GfxMatrixID::Bt709,
        RangeID::Full,
    );
    let vcs = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(vcs.primaries(), PrimaryID::Invalid);
    assert_eq!(vcs.transfer(), TransferID::Iec61966Part21);
    assert_eq!(vcs.matrix(), MatrixID::Bt709);
}

#[test]
fn from_gfx_xyz_d50_primary_returns_invalid() {
    let gfx_cs = ColorSpace::from_ids(
        GfxPrimaryID::XyzD50,
        GfxTransferID::Srgb,
        GfxMatrixID::Bt709,
        RangeID::Full,
    );
    let vcs = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(vcs.primaries(), PrimaryID::Invalid);
    assert!(vcs.is_specified());
}

#[test]
fn from_gfx_srgb_hdr_transfer_returns_invalid() {
    let gfx_cs = ColorSpace::from_ids(
        GfxPrimaryID::Bt709,
        GfxTransferID::SrgbHdr,
        GfxMatrixID::Bt709,
        RangeID::Full,
    );
    let vcs = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(vcs.transfer(), TransferID::Invalid);
}

#[test]
fn from_gfx_scrgb_linear80_nits_returns_invalid() {
    let gfx_cs = ColorSpace::from_ids(
        GfxPrimaryID::Bt709,
        GfxTransferID::ScrgbLinear80Nits,
        GfxMatrixID::Bt709,
        RangeID::Full,
    );
    let vcs = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(vcs.transfer(), TransferID::Invalid);
}

#[test]
fn from_gfx_linear_hdr_transfer_returns_invalid() {
    let gfx_cs = ColorSpace::from_ids(
        GfxPrimaryID::Bt709,
        GfxTransferID::LinearHdr,
        GfxMatrixID::Bt709,
        RangeID::Full,
    );
    let vcs = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(vcs.transfer(), TransferID::Invalid);
}

#[test]
fn from_gfx_bt709_apple_transfer_maps_to_bt709() {
    let gfx_cs = ColorSpace::from_ids(
        GfxPrimaryID::Bt709,
        GfxTransferID::Bt709Apple,
        GfxMatrixID::Bt709,
        RangeID::Limited,
    );
    let vcs = VideoColorSpace::from_gfx_color_space(&gfx_cs);
    assert_eq!(vcs.transfer(), TransferID::Bt709);
}

#[test]
fn from_gfx_default_constructed_returns_all_invalid() {
    let default_gfx = ColorSpace::default();
    let vcs = VideoColorSpace::from_gfx_color_space(&default_gfx);
    assert_eq!(vcs.primaries(), PrimaryID::Invalid);
    assert_eq!(vcs.transfer(), TransferID::Invalid);
    assert_eq!(vcs.matrix(), MatrixID::Invalid);
    assert!(!vcs.is_specified());
}

#[test]
fn rec709_to_gfx_matches_create_rec709() {
    assert_eq!(
        VideoColorSpace::rec709().to_gfx_color_space(),
        ColorSpace::create_rec709()
    );
}

#[test]
fn rec601_to_gfx_matches_create_rec601() {
    assert_eq!(
        VideoColorSpace::rec601().to_gfx_color_space(),
        ColorSpace::create_rec601()
    );
}

#[test]
fn jpeg_to_gfx_matches_create_jpeg() {
    assert_eq!(
        VideoColorSpace::jpeg().to_gfx_color_space(),
        ColorSpace::create_jpeg()
    );
}

#[test]
fn enum_and_int_constructors_produce_same_result() {
    let from_enum = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    let from_int = VideoColorSpace::from_ints(1, 1, 1, RangeID::Limited);
    assert_eq!(from_enum, from_int);
}

#[test]
fn enum_and_int_constructors_equal_bt2020_pq() {
    let from_enum = cs(
        PrimaryID::Bt2020,
        TransferID::Smpte2084,
        MatrixID::Bt2020Ncl,
        RangeID::Limited,
    );
    let from_int = VideoColorSpace::from_ints(9, 16, 9, RangeID::Limited);
    assert_eq!(from_enum, from_int);
}

#[test]
fn rec709_round_trip_equality() {
    let original = VideoColorSpace::rec709();
    let round_tripped = VideoColorSpace::from_gfx_color_space(&original.to_gfx_color_space());
    assert_eq!(original, round_tripped);
}

#[test]
fn different_color_spaces_not_equal() {
    assert_ne!(VideoColorSpace::rec709(), VideoColorSpace::rec601());
    assert_ne!(VideoColorSpace::rec709(), VideoColorSpace::jpeg());
    assert_ne!(VideoColorSpace::rec601(), VideoColorSpace::jpeg());
}

#[test]
fn is_specified_all_valid() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(video_cs.is_specified());
}

#[test]
fn is_specified_invalid_primary() {
    let video_cs = cs(
        PrimaryID::Invalid,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_invalid_transfer() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Invalid,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_invalid_matrix_returns_false() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Invalid,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_invalid_range_returns_false() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Invalid,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_unspecified_primary() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_unspecified_transfer() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Unspecified,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_unspecified_matrix_returns_false() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Unspecified,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_derived_range() {
    let video_cs = cs(
        PrimaryID::Bt709,
        TransferID::Bt709,
        MatrixID::Bt709,
        RangeID::Derived,
    );
    assert!(video_cs.is_specified());
}

#[test]
fn is_specified_both_primary_and_transfer_invalid() {
    let video_cs = cs(
        PrimaryID::Invalid,
        TransferID::Invalid,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_default_constructed() {
    let video_cs = VideoColorSpace::default();
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_all_unspecified() {
    let video_cs = cs(
        PrimaryID::Unspecified,
        TransferID::Unspecified,
        MatrixID::Unspecified,
        RangeID::Invalid,
    );
    assert!(!video_cs.is_specified());
}

#[test]
fn is_specified_mixed_invalid_and_unspecified() {
    let video_cs = cs(
        PrimaryID::Invalid,
        TransferID::Unspecified,
        MatrixID::Bt709,
        RangeID::Limited,
    );
    assert!(!video_cs.is_specified());
}
