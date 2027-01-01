// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/ext/cicp.{h,cc}`: the YUV colour space of the ITU-T H.273
//! matrix coefficients.
//!
//! The Skia enum `SkYUVColorSpace` is named here by its variants. Its numeric
//! values are not used by the C++ code of this file, so none are given.

/// `SkYUVColorSpace`, with the names of the C++ constants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkYUVColorSpace {
    /// `kIdentity_SkYUVColorSpace`: the identity matrix, used when the C++ has
    /// no match.
    #[default]
    Identity,
    /// `kJPEG_SkYUVColorSpace`.
    Jpeg,
    /// `kRec601_Limited_SkYUVColorSpace`.
    Rec601Limited,
    /// `kRec709_Full_SkYUVColorSpace`.
    Rec709Full,
    /// `kRec709_Limited_SkYUVColorSpace`.
    Rec709Limited,
    /// `kBT2020_8bit_Full_SkYUVColorSpace`.
    Bt2020_8bitFull,
    /// `kBT2020_8bit_Limited_SkYUVColorSpace`.
    Bt2020_8bitLimited,
    /// `kBT2020_10bit_Full_SkYUVColorSpace`.
    Bt2020_10bitFull,
    /// `kBT2020_10bit_Limited_SkYUVColorSpace`.
    Bt2020_10bitLimited,
    /// `kBT2020_12bit_Full_SkYUVColorSpace`.
    Bt2020_12bitFull,
    /// `kBT2020_12bit_Limited_SkYUVColorSpace`.
    Bt2020_12bitLimited,
    /// `kBT2020_16bit_Full_SkYUVColorSpace`.
    Bt2020_16bitFull,
    /// `kBT2020_16bit_Limited_SkYUVColorSpace`.
    Bt2020_16bitLimited,
}

/// The BT.2020 colour space for a bit depth, full or limited range.
fn bt2020(bits_per_color: u8, full_range: bool) -> Option<SkYUVColorSpace> {
    Some(match (bits_per_color, full_range) {
        (8, true) => SkYUVColorSpace::Bt2020_8bitFull,
        (8, false) => SkYUVColorSpace::Bt2020_8bitLimited,
        (10, true) => SkYUVColorSpace::Bt2020_10bitFull,
        (10, false) => SkYUVColorSpace::Bt2020_10bitLimited,
        (12, true) => SkYUVColorSpace::Bt2020_12bitFull,
        (12, false) => SkYUVColorSpace::Bt2020_12bitLimited,
        (16, true) => SkYUVColorSpace::Bt2020_16bitFull,
        (16, false) => SkYUVColorSpace::Bt2020_16bitLimited,
        _ => return None,
    })
}

/// `skia::CICPGetSkYUVColorSpace`. Returns whether the coefficients are known,
/// and the colour space. The colour space is the identity matrix when they are
/// not known, as in the C++ out parameter.
///
/// `full_range_flag` is true for any non-zero value, as in the C++ code.
pub fn cicp_get_sk_yuv_color_space(
    matrix_coefficients: u8,
    full_range_flag: u8,
    bits_per_color: u8,
) -> (bool, SkYUVColorSpace) {
    let full_range = full_range_flag != 0;
    let known = match matrix_coefficients {
        // The identity matrix.
        0 if full_range => Some(SkYUVColorSpace::Identity),
        // Rec. ITU-R BT.709-6.
        1 => Some(if full_range {
            SkYUVColorSpace::Rec709Full
        } else {
            SkYUVColorSpace::Rec709Limited
        }),
        // Rec. ITU-R BT.470-6 System B, G (historical), and Rec. ITU-R BT.601-7.
        5 | 6 => Some(if full_range {
            SkYUVColorSpace::Jpeg
        } else {
            SkYUVColorSpace::Rec601Limited
        }),
        // Rec. ITU-R BT.2020-2, non-constant and constant luminance.
        9 | 10 => bt2020(bits_per_color, full_range),
        // Unspecified, reserved, FCC, SMPTE ST 240, YCgCo, YDzDx, the
        // chromaticity-derived systems, ICTCP and the other reserved values.
        _ => None,
    };
    match known {
        Some(color_space) => (true, color_space),
        None => (false, SkYUVColorSpace::Identity),
    }
}

/// The values of `SkNamedTransferFn::CicpId` that [`cicp_get_sk_color_space`]
/// compares with. Skia's headers are not in the source tree, so the caller
/// gives the values of its Skia build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkNamedTransferFnIds {
    /// `SkNamedTransferFn::CicpId::kRec709`.
    pub rec709: u8,
    /// `SkNamedTransferFn::CicpId::kRec601`.
    pub rec601: u8,
    /// `SkNamedTransferFn::CicpId::kIEC61966_2_4`.
    pub iec61966_2_4: u8,
    /// `SkNamedTransferFn::CicpId::kSRGB`.
    pub srgb: u8,
}

/// `SkColorSpace::MakeCICP`: the Skia colour space for the primaries and the
/// transfer function, given as their CICP values. Skia's colour space type is
/// not in the source tree, so it is the associated type.
pub trait SkColorSpaceMakeCicp {
    /// `sk_sp<SkColorSpace>`. `None` is the null pointer.
    type ColorSpace;

    /// `SkColorSpace::MakeCICP(primaries, transfer)`.
    fn make_cicp(&self, primaries: u8, transfer: u8) -> Option<Self::ColorSpace>;
}

/// `CICPGetSkColorSpace`: the colour space for the CICP values, or `None` when
/// the values are not supported. Only the identity matrix with full range is
/// handled, as in the C++ code. With `prefer_srgb_trfn`, the transfer functions
/// Rec. 709, Rec. 601 and IEC 61966-2-4 are replaced by sRGB.
pub fn cicp_get_sk_color_space<F: SkColorSpaceMakeCicp>(
    factory: &F,
    transfer_ids: &SkNamedTransferFnIds,
    color_primaries: u8,
    transfer_characteristics: u8,
    matrix_coefficients: u8,
    full_range_flag: u8,
    prefer_srgb_trfn: bool,
) -> Option<F::ColorSpace> {
    if matrix_coefficients != 0 {
        return None;
    }
    // Only full range is handled, as in the C++ code.
    if full_range_flag != 1 {
        return None;
    }
    let mut transfer_id = transfer_characteristics;
    if prefer_srgb_trfn
        && (transfer_id == transfer_ids.rec709
            || transfer_id == transfer_ids.rec601
            || transfer_id == transfer_ids.iec61966_2_4)
    {
        transfer_id = transfer_ids.srgb;
    }
    factory.make_cicp(color_primaries, transfer_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_matrix_needs_full_range() {
        assert_eq!(
            cicp_get_sk_yuv_color_space(0, 1, 8),
            (true, SkYUVColorSpace::Identity)
        );
        assert_eq!(
            cicp_get_sk_yuv_color_space(0, 0, 8),
            (false, SkYUVColorSpace::Identity)
        );
    }

    #[test]
    fn rec709_and_rec601() {
        assert_eq!(
            cicp_get_sk_yuv_color_space(1, 1, 8),
            (true, SkYUVColorSpace::Rec709Full)
        );
        assert_eq!(
            cicp_get_sk_yuv_color_space(1, 0, 8),
            (true, SkYUVColorSpace::Rec709Limited)
        );
        assert_eq!(
            cicp_get_sk_yuv_color_space(5, 1, 8),
            (true, SkYUVColorSpace::Jpeg)
        );
        assert_eq!(
            cicp_get_sk_yuv_color_space(6, 0, 8),
            (true, SkYUVColorSpace::Rec601Limited)
        );
    }

    #[test]
    fn bt2020_depends_on_bits_and_range() {
        for (bits, full, expected) in [
            (8, true, SkYUVColorSpace::Bt2020_8bitFull),
            (8, false, SkYUVColorSpace::Bt2020_8bitLimited),
            (10, true, SkYUVColorSpace::Bt2020_10bitFull),
            (10, false, SkYUVColorSpace::Bt2020_10bitLimited),
            (12, true, SkYUVColorSpace::Bt2020_12bitFull),
            (12, false, SkYUVColorSpace::Bt2020_12bitLimited),
            (16, true, SkYUVColorSpace::Bt2020_16bitFull),
            (16, false, SkYUVColorSpace::Bt2020_16bitLimited),
        ] {
            assert_eq!(
                cicp_get_sk_yuv_color_space(9, u8::from(full), bits),
                (true, expected)
            );
            assert_eq!(
                cicp_get_sk_yuv_color_space(10, u8::from(full), bits),
                (true, expected)
            );
        }
    }

    #[test]
    fn bt2020_with_other_bit_depth_is_unknown() {
        assert_eq!(
            cicp_get_sk_yuv_color_space(9, 1, 9),
            (false, SkYUVColorSpace::Identity)
        );
    }

    #[test]
    fn reserved_coefficients_are_unknown() {
        for matrix in [2, 3, 4, 7, 8, 11, 12, 13, 14, 15, 255] {
            assert_eq!(
                cicp_get_sk_yuv_color_space(matrix, 1, 8),
                (false, SkYUVColorSpace::Identity)
            );
        }
    }
}

#[cfg(test)]
mod color_space_tests {
    use super::*;
    use std::cell::RefCell;

    /// Test values for the CicpId constants; they are not Skia's values.
    const IDS: SkNamedTransferFnIds = SkNamedTransferFnIds {
        rec709: 101,
        rec601: 106,
        iec61966_2_4: 111,
        srgb: 113,
    };

    /// Records the calls and returns the pair as the colour space.
    #[derive(Default)]
    struct FakeFactory {
        calls: RefCell<Vec<(u8, u8)>>,
        reject: bool,
    }

    impl SkColorSpaceMakeCicp for FakeFactory {
        type ColorSpace = (u8, u8);

        fn make_cicp(&self, primaries: u8, transfer: u8) -> Option<(u8, u8)> {
            self.calls.borrow_mut().push((primaries, transfer));
            (!self.reject).then_some((primaries, transfer))
        }
    }

    #[test]
    fn non_identity_matrix_gives_none_without_calling_skia() {
        let factory = FakeFactory::default();
        assert_eq!(
            cicp_get_sk_color_space(&factory, &IDS, 1, 13, 1, 1, false),
            None
        );
        assert!(factory.calls.borrow().is_empty());
    }

    #[test]
    fn limited_range_gives_none_without_calling_skia() {
        let factory = FakeFactory::default();
        assert_eq!(
            cicp_get_sk_color_space(&factory, &IDS, 1, 13, 0, 0, false),
            None
        );
        assert!(factory.calls.borrow().is_empty());
    }

    #[test]
    fn values_are_passed_through_without_preference() {
        let factory = FakeFactory::default();
        assert_eq!(
            cicp_get_sk_color_space(&factory, &IDS, 9, 16, 0, 1, false),
            Some((9, 16))
        );
        assert_eq!(*factory.calls.borrow(), vec![(9, 16)]);
    }

    #[test]
    fn srgb_preference_replaces_rec709_rec601_and_iec_transfer() {
        for transfer in [IDS.rec709, IDS.rec601, IDS.iec61966_2_4] {
            let factory = FakeFactory::default();
            assert_eq!(
                cicp_get_sk_color_space(&factory, &IDS, 1, transfer, 0, 1, true),
                Some((1, IDS.srgb))
            );
        }
    }

    #[test]
    fn srgb_preference_keeps_other_transfer_functions() {
        let factory = FakeFactory::default();
        assert_eq!(
            cicp_get_sk_color_space(&factory, &IDS, 1, 200, 0, 1, true),
            Some((1, 200))
        );
    }

    #[test]
    fn rejected_by_skia_gives_none() {
        let factory = FakeFactory {
            reject: true,
            ..FakeFactory::default()
        };
        assert_eq!(
            cicp_get_sk_color_space(&factory, &IDS, 1, 1, 0, 1, false),
            None
        );
        assert_eq!(factory.calls.borrow().len(), 1);
    }
}
