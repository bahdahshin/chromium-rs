// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/color_space_mojom_traits.h` and `.cc`: the conversions between
//! `gfx::ColorSpace` and its mojom form.
//!
//! The enum conversions, the four ID getters, the two array getters and `Read`
//! are all here. The array getters and `Read` are generic over
//! [`ColorSpaceFields`], because `ui-gfx-s3` keeps the custom primary matrix and
//! the transfer parameters of `gfx::ColorSpace` private. See `PORTED.tsv` and
//! `lib.rs`.

use chromium_mojom::ui::gfx::mojom::color_space as mojom;
use ui_gfx_s3::color_space::{ColorSpace, MatrixID, PrimaryID, RangeID, TransferID};

/// The fields of `gfx::ColorSpace` that `StructTraits::Read` writes in place,
/// and that the array getters read.
///
/// The C++ code writes `out->primaries_` and the other fields directly. Rust has
/// no access to the private fields of `ui_gfx_s3::color_space::ColorSpace`, so
/// this trait takes their place. The impl for `ColorSpace` needs public accessors
/// for the two arrays (read and write) and setters for the four IDs in
/// `ui-gfx-s3`.
pub trait ColorSpaceFields {
    /// Sets `primaries_`.
    fn set_primary_id(&mut self, primaries: PrimaryID);
    /// Sets `transfer_`.
    fn set_transfer_id(&mut self, transfer: TransferID);
    /// Sets `matrix_`.
    fn set_matrix_id(&mut self, matrix: MatrixID);
    /// Sets `range_`.
    fn set_range_id(&mut self, range: RangeID);
    /// `custom_primary_matrix_`, by rows.
    fn primary_matrix_values(&self) -> &[f32; 9];
    /// `custom_primary_matrix_`, by rows, for writing.
    fn primary_matrix_values_mut(&mut self) -> &mut [f32; 9];
    /// `transfer_params_`.
    fn transfer_param_values(&self) -> &[f32; 7];
    /// `transfer_params_`, for writing.
    fn transfer_param_values_mut(&mut self) -> &mut [f32; 7];
}

/// `EnumTraits<ColorSpacePrimaryID, PrimaryID>::ToMojom`.
pub fn primary_id_to_mojom(input: PrimaryID) -> mojom::ColorSpacePrimaryID {
    match input {
        PrimaryID::Invalid => mojom::ColorSpacePrimaryID::INVALID,
        PrimaryID::Bt709 => mojom::ColorSpacePrimaryID::BT709,
        PrimaryID::Bt470M => mojom::ColorSpacePrimaryID::BT470M,
        PrimaryID::Bt470BG => mojom::ColorSpacePrimaryID::BT470BG,
        PrimaryID::Smpte170M => mojom::ColorSpacePrimaryID::SMPTE170M,
        PrimaryID::Smpte240M => mojom::ColorSpacePrimaryID::SMPTE240M,
        PrimaryID::Film => mojom::ColorSpacePrimaryID::FILM,
        PrimaryID::Bt2020 => mojom::ColorSpacePrimaryID::BT2020,
        PrimaryID::SmpteSt4281 => mojom::ColorSpacePrimaryID::SMPTEST428_1,
        PrimaryID::SmpteRp4312 => mojom::ColorSpacePrimaryID::SMPTEST431_2,
        PrimaryID::P3 => mojom::ColorSpacePrimaryID::P3,
        PrimaryID::XyzD50 => mojom::ColorSpacePrimaryID::XYZ_D50,
        PrimaryID::AdobeRgb => mojom::ColorSpacePrimaryID::ADOBE_RGB,
        PrimaryID::AppleGenericRgb => mojom::ColorSpacePrimaryID::APPLE_GENERIC_RGB,
        PrimaryID::WideGamutColorSpin => mojom::ColorSpacePrimaryID::WIDE_GAMUT_COLOR_SPIN,
        PrimaryID::Custom => mojom::ColorSpacePrimaryID::CUSTOM,
        PrimaryID::Ebu3213E => mojom::ColorSpacePrimaryID::EBU_3213_E,
    }
}

/// `EnumTraits<ColorSpacePrimaryID, PrimaryID>::FromMojom`.
pub fn primary_id_from_mojom(input: mojom::ColorSpacePrimaryID) -> PrimaryID {
    match input {
        mojom::ColorSpacePrimaryID::INVALID => PrimaryID::Invalid,
        mojom::ColorSpacePrimaryID::BT709 => PrimaryID::Bt709,
        mojom::ColorSpacePrimaryID::BT470M => PrimaryID::Bt470M,
        mojom::ColorSpacePrimaryID::BT470BG => PrimaryID::Bt470BG,
        mojom::ColorSpacePrimaryID::SMPTE170M => PrimaryID::Smpte170M,
        mojom::ColorSpacePrimaryID::SMPTE240M => PrimaryID::Smpte240M,
        mojom::ColorSpacePrimaryID::FILM => PrimaryID::Film,
        mojom::ColorSpacePrimaryID::BT2020 => PrimaryID::Bt2020,
        mojom::ColorSpacePrimaryID::SMPTEST428_1 => PrimaryID::SmpteSt4281,
        mojom::ColorSpacePrimaryID::SMPTEST431_2 => PrimaryID::SmpteRp4312,
        mojom::ColorSpacePrimaryID::P3 => PrimaryID::P3,
        mojom::ColorSpacePrimaryID::XYZ_D50 => PrimaryID::XyzD50,
        mojom::ColorSpacePrimaryID::ADOBE_RGB => PrimaryID::AdobeRgb,
        mojom::ColorSpacePrimaryID::APPLE_GENERIC_RGB => PrimaryID::AppleGenericRgb,
        mojom::ColorSpacePrimaryID::WIDE_GAMUT_COLOR_SPIN => PrimaryID::WideGamutColorSpin,
        mojom::ColorSpacePrimaryID::CUSTOM => PrimaryID::Custom,
        mojom::ColorSpacePrimaryID::EBU_3213_E => PrimaryID::Ebu3213E,
    }
}

/// `EnumTraits<ColorSpaceTransferID, TransferID>::ToMojom`.
pub fn transfer_id_to_mojom(input: TransferID) -> mojom::ColorSpaceTransferID {
    match input {
        TransferID::Invalid => mojom::ColorSpaceTransferID::INVALID,
        TransferID::Bt709 => mojom::ColorSpaceTransferID::BT709,
        TransferID::Bt709Apple => mojom::ColorSpaceTransferID::BT709_APPLE,
        TransferID::Gamma18 => mojom::ColorSpaceTransferID::GAMMA18,
        TransferID::Gamma22 => mojom::ColorSpaceTransferID::GAMMA22,
        TransferID::Gamma24 => mojom::ColorSpaceTransferID::GAMMA24,
        TransferID::Gamma28 => mojom::ColorSpaceTransferID::GAMMA28,
        TransferID::Smpte170M => mojom::ColorSpaceTransferID::SMPTE170M,
        TransferID::Smpte240M => mojom::ColorSpaceTransferID::SMPTE240M,
        TransferID::Linear => mojom::ColorSpaceTransferID::LINEAR,
        TransferID::Log => mojom::ColorSpaceTransferID::LOG,
        TransferID::LogSqrt => mojom::ColorSpaceTransferID::LOG_SQRT,
        TransferID::Iec61966Part24 => mojom::ColorSpaceTransferID::IEC61966_2_4,
        TransferID::Bt1361Ecg => mojom::ColorSpaceTransferID::BT1361_ECG,
        TransferID::Srgb => mojom::ColorSpaceTransferID::SRGB,
        TransferID::Bt2020Ten => mojom::ColorSpaceTransferID::BT2020_10,
        TransferID::Bt2020Twelve => mojom::ColorSpaceTransferID::BT2020_12,
        TransferID::Pq => mojom::ColorSpaceTransferID::PQ,
        TransferID::SmpteSt4281 => mojom::ColorSpaceTransferID::SMPTEST428_1,
        TransferID::Hlg => mojom::ColorSpaceTransferID::HLG,
        TransferID::SrgbHdr => mojom::ColorSpaceTransferID::SRGB_HDR,
        TransferID::LinearHdr => mojom::ColorSpaceTransferID::LINEAR_HDR,
        TransferID::Custom => mojom::ColorSpaceTransferID::CUSTOM,
        TransferID::CustomHdr => mojom::ColorSpaceTransferID::CUSTOM_HDR,
        TransferID::ScrgbLinear80Nits => mojom::ColorSpaceTransferID::SCRGB_LINEAR_80_NITS,
    }
}

/// `EnumTraits<ColorSpaceTransferID, TransferID>::FromMojom`.
pub fn transfer_id_from_mojom(input: mojom::ColorSpaceTransferID) -> TransferID {
    match input {
        mojom::ColorSpaceTransferID::INVALID => TransferID::Invalid,
        mojom::ColorSpaceTransferID::BT709 => TransferID::Bt709,
        mojom::ColorSpaceTransferID::BT709_APPLE => TransferID::Bt709Apple,
        mojom::ColorSpaceTransferID::GAMMA18 => TransferID::Gamma18,
        mojom::ColorSpaceTransferID::GAMMA22 => TransferID::Gamma22,
        mojom::ColorSpaceTransferID::GAMMA24 => TransferID::Gamma24,
        mojom::ColorSpaceTransferID::GAMMA28 => TransferID::Gamma28,
        mojom::ColorSpaceTransferID::SMPTE170M => TransferID::Smpte170M,
        mojom::ColorSpaceTransferID::SMPTE240M => TransferID::Smpte240M,
        mojom::ColorSpaceTransferID::LINEAR => TransferID::Linear,
        mojom::ColorSpaceTransferID::LOG => TransferID::Log,
        mojom::ColorSpaceTransferID::LOG_SQRT => TransferID::LogSqrt,
        mojom::ColorSpaceTransferID::IEC61966_2_4 => TransferID::Iec61966Part24,
        mojom::ColorSpaceTransferID::BT1361_ECG => TransferID::Bt1361Ecg,
        mojom::ColorSpaceTransferID::SRGB => TransferID::Srgb,
        mojom::ColorSpaceTransferID::BT2020_10 => TransferID::Bt2020Ten,
        mojom::ColorSpaceTransferID::BT2020_12 => TransferID::Bt2020Twelve,
        mojom::ColorSpaceTransferID::PQ => TransferID::Pq,
        mojom::ColorSpaceTransferID::SMPTEST428_1 => TransferID::SmpteSt4281,
        mojom::ColorSpaceTransferID::HLG => TransferID::Hlg,
        mojom::ColorSpaceTransferID::SRGB_HDR => TransferID::SrgbHdr,
        mojom::ColorSpaceTransferID::LINEAR_HDR => TransferID::LinearHdr,
        mojom::ColorSpaceTransferID::CUSTOM => TransferID::Custom,
        mojom::ColorSpaceTransferID::CUSTOM_HDR => TransferID::CustomHdr,
        mojom::ColorSpaceTransferID::SCRGB_LINEAR_80_NITS => TransferID::ScrgbLinear80Nits,
    }
}

/// `EnumTraits<ColorSpaceMatrixID, MatrixID>::ToMojom`.
pub fn matrix_id_to_mojom(input: MatrixID) -> mojom::ColorSpaceMatrixID {
    match input {
        MatrixID::Invalid => mojom::ColorSpaceMatrixID::INVALID,
        MatrixID::Rgb => mojom::ColorSpaceMatrixID::RGB,
        MatrixID::Bt709 => mojom::ColorSpaceMatrixID::BT709,
        MatrixID::Fcc => mojom::ColorSpaceMatrixID::FCC,
        MatrixID::Bt470BG => mojom::ColorSpaceMatrixID::BT470BG,
        MatrixID::Smpte170M => mojom::ColorSpaceMatrixID::SMPTE170M,
        MatrixID::Smpte240M => mojom::ColorSpaceMatrixID::SMPTE240M,
        MatrixID::YCoCg => mojom::ColorSpaceMatrixID::YCOCG,
        MatrixID::Bt2020Ncl => mojom::ColorSpaceMatrixID::BT2020_NCL,
        MatrixID::YDzDx => mojom::ColorSpaceMatrixID::YDZDX,
        MatrixID::Gbr => mojom::ColorSpaceMatrixID::GBR,
    }
}

/// `EnumTraits<ColorSpaceMatrixID, MatrixID>::FromMojom`.
pub fn matrix_id_from_mojom(input: mojom::ColorSpaceMatrixID) -> MatrixID {
    match input {
        mojom::ColorSpaceMatrixID::INVALID => MatrixID::Invalid,
        mojom::ColorSpaceMatrixID::RGB => MatrixID::Rgb,
        mojom::ColorSpaceMatrixID::BT709 => MatrixID::Bt709,
        mojom::ColorSpaceMatrixID::FCC => MatrixID::Fcc,
        mojom::ColorSpaceMatrixID::BT470BG => MatrixID::Bt470BG,
        mojom::ColorSpaceMatrixID::SMPTE170M => MatrixID::Smpte170M,
        mojom::ColorSpaceMatrixID::SMPTE240M => MatrixID::Smpte240M,
        mojom::ColorSpaceMatrixID::YCOCG => MatrixID::YCoCg,
        mojom::ColorSpaceMatrixID::BT2020_NCL => MatrixID::Bt2020Ncl,
        mojom::ColorSpaceMatrixID::YDZDX => MatrixID::YDzDx,
        mojom::ColorSpaceMatrixID::GBR => MatrixID::Gbr,
    }
}

/// `EnumTraits<ColorSpaceRangeID, RangeID>::ToMojom`.
pub fn range_id_to_mojom(input: RangeID) -> mojom::ColorSpaceRangeID {
    match input {
        RangeID::Invalid => mojom::ColorSpaceRangeID::INVALID,
        RangeID::Limited => mojom::ColorSpaceRangeID::LIMITED,
        RangeID::Full => mojom::ColorSpaceRangeID::FULL,
        RangeID::Derived => mojom::ColorSpaceRangeID::DERIVED,
    }
}

/// `EnumTraits<ColorSpaceRangeID, RangeID>::FromMojom`.
pub fn range_id_from_mojom(input: mojom::ColorSpaceRangeID) -> RangeID {
    match input {
        mojom::ColorSpaceRangeID::INVALID => RangeID::Invalid,
        mojom::ColorSpaceRangeID::LIMITED => RangeID::Limited,
        mojom::ColorSpaceRangeID::FULL => RangeID::Full,
        mojom::ColorSpaceRangeID::DERIVED => RangeID::Derived,
    }
}

/// `StructTraits<ColorSpaceDataView, ColorSpace>::primaries`.
pub fn primaries(input: &ColorSpace) -> PrimaryID {
    input.get_primary_id()
}

/// `StructTraits<ColorSpaceDataView, ColorSpace>::transfer`.
pub fn transfer(input: &ColorSpace) -> TransferID {
    input.get_transfer_id()
}

/// `StructTraits<ColorSpaceDataView, ColorSpace>::matrix`.
pub fn matrix(input: &ColorSpace) -> MatrixID {
    input.get_matrix_id()
}

/// `StructTraits<ColorSpaceDataView, ColorSpace>::range`.
pub fn range(input: &ColorSpace) -> RangeID {
    input.get_range_id()
}

/// `StructTraits<ColorSpaceDataView, ColorSpace>::custom_primary_matrix`.
pub fn custom_primary_matrix<C: ColorSpaceFields>(input: &C) -> &[f32] {
    input.primary_matrix_values()
}

/// `StructTraits<ColorSpaceDataView, ColorSpace>::transfer_params`.
pub fn transfer_params<C: ColorSpaceFields>(input: &C) -> &[f32] {
    input.transfer_param_values()
}

/// `StructTraits<ColorSpaceDataView, ColorSpace>::Read`.
///
/// Writes the fields into `out` in the order of the C++ code. Each value is
/// written before it is checked, so on `false` the fields that were read before
/// the failing one stay set, as in the C++ code. The check is that every float
/// of the two arrays is finite.
pub fn read<C: ColorSpaceFields>(data: &mojom::ColorSpace, out: &mut C) -> bool {
    out.set_primary_id(primary_id_from_mojom(data.primaries));
    out.set_transfer_id(transfer_id_from_mojom(data.transfer));
    out.set_matrix_id(matrix_id_from_mojom(data.matrix));
    out.set_range_id(range_id_from_mojom(data.range));
    *out.primary_matrix_values_mut() = data.custom_primary_matrix;
    if !data.custom_primary_matrix.iter().all(|v| v.is_finite()) {
        return false;
    }
    *out.transfer_param_values_mut() = data.transfer_params;
    data.transfer_params.iter().all(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_ids_round_trip() {
        let all = [
            PrimaryID::Invalid,
            PrimaryID::Bt709,
            PrimaryID::Bt470M,
            PrimaryID::Bt470BG,
            PrimaryID::Smpte170M,
            PrimaryID::Smpte240M,
            PrimaryID::Film,
            PrimaryID::Bt2020,
            PrimaryID::SmpteSt4281,
            PrimaryID::SmpteRp4312,
            PrimaryID::P3,
            PrimaryID::XyzD50,
            PrimaryID::AdobeRgb,
            PrimaryID::AppleGenericRgb,
            PrimaryID::WideGamutColorSpin,
            PrimaryID::Custom,
            PrimaryID::Ebu3213E,
        ];
        assert_eq!(all.len(), mojom::ColorSpacePrimaryID::ALL.len());
        for id in all {
            assert_eq!(primary_id_from_mojom(primary_id_to_mojom(id)), id);
        }
        assert_eq!(
            primary_id_to_mojom(PrimaryID::Ebu3213E),
            mojom::ColorSpacePrimaryID::EBU_3213_E
        );
    }

    #[test]
    fn transfer_ids_round_trip() {
        let all = [
            TransferID::Invalid,
            TransferID::Bt709,
            TransferID::Bt709Apple,
            TransferID::Gamma18,
            TransferID::Gamma22,
            TransferID::Gamma24,
            TransferID::Gamma28,
            TransferID::Smpte170M,
            TransferID::Smpte240M,
            TransferID::Linear,
            TransferID::Log,
            TransferID::LogSqrt,
            TransferID::Iec61966Part24,
            TransferID::Bt1361Ecg,
            TransferID::Srgb,
            TransferID::Bt2020Ten,
            TransferID::Bt2020Twelve,
            TransferID::Pq,
            TransferID::SmpteSt4281,
            TransferID::Hlg,
            TransferID::SrgbHdr,
            TransferID::LinearHdr,
            TransferID::Custom,
            TransferID::CustomHdr,
            TransferID::ScrgbLinear80Nits,
        ];
        assert_eq!(all.len(), mojom::ColorSpaceTransferID::ALL.len());
        for id in all {
            assert_eq!(transfer_id_from_mojom(transfer_id_to_mojom(id)), id);
        }
        assert_eq!(
            transfer_id_to_mojom(TransferID::ScrgbLinear80Nits),
            mojom::ColorSpaceTransferID::SCRGB_LINEAR_80_NITS
        );
    }

    #[test]
    fn matrix_and_range_ids_round_trip() {
        let matrices = [
            MatrixID::Invalid,
            MatrixID::Rgb,
            MatrixID::Bt709,
            MatrixID::Fcc,
            MatrixID::Bt470BG,
            MatrixID::Smpte170M,
            MatrixID::Smpte240M,
            MatrixID::YCoCg,
            MatrixID::Bt2020Ncl,
            MatrixID::YDzDx,
            MatrixID::Gbr,
        ];
        assert_eq!(matrices.len(), mojom::ColorSpaceMatrixID::ALL.len());
        for id in matrices {
            assert_eq!(matrix_id_from_mojom(matrix_id_to_mojom(id)), id);
        }
        let ranges = [
            RangeID::Invalid,
            RangeID::Limited,
            RangeID::Full,
            RangeID::Derived,
        ];
        assert_eq!(ranges.len(), mojom::ColorSpaceRangeID::ALL.len());
        for id in ranges {
            assert_eq!(range_id_from_mojom(range_id_to_mojom(id)), id);
        }
    }

    #[test]
    fn struct_getters_return_the_ids_of_srgb() {
        let srgb = ColorSpace::create_srgb();
        assert_eq!(primaries(&srgb), srgb.get_primary_id());
        assert_eq!(transfer(&srgb), srgb.get_transfer_id());
        assert_eq!(matrix(&srgb), srgb.get_matrix_id());
        assert_eq!(range(&srgb), srgb.get_range_id());
    }

    /// A stand-in for `gfx::ColorSpace` that keeps the fields `Read` writes.
    #[derive(Debug, Default, PartialEq)]
    struct FakeColorSpace {
        primaries: Option<PrimaryID>,
        transfer: Option<TransferID>,
        matrix: Option<MatrixID>,
        range: Option<RangeID>,
        primary_matrix: [f32; 9],
        transfer_params: [f32; 7],
    }

    impl ColorSpaceFields for FakeColorSpace {
        fn set_primary_id(&mut self, primaries: PrimaryID) {
            self.primaries = Some(primaries);
        }
        fn set_transfer_id(&mut self, transfer: TransferID) {
            self.transfer = Some(transfer);
        }
        fn set_matrix_id(&mut self, matrix: MatrixID) {
            self.matrix = Some(matrix);
        }
        fn set_range_id(&mut self, range: RangeID) {
            self.range = Some(range);
        }
        fn primary_matrix_values(&self) -> &[f32; 9] {
            &self.primary_matrix
        }
        fn primary_matrix_values_mut(&mut self) -> &mut [f32; 9] {
            &mut self.primary_matrix
        }
        fn transfer_param_values(&self) -> &[f32; 7] {
            &self.transfer_params
        }
        fn transfer_param_values_mut(&mut self) -> &mut [f32; 7] {
            &mut self.transfer_params
        }
    }

    /// Mojom data of a custom color space with the identity primaries and the
    /// transfer parameters of `skcms_TransferFunction{2.2, 1, 0, 0, 0, 0, 0}`.
    fn valid_mojom_color_space() -> mojom::ColorSpace {
        mojom::ColorSpace {
            primaries: mojom::ColorSpacePrimaryID::CUSTOM,
            transfer: mojom::ColorSpaceTransferID::CUSTOM,
            matrix: mojom::ColorSpaceMatrixID::RGB,
            range: mojom::ColorSpaceRangeID::FULL,
            custom_primary_matrix: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            transfer_params: [2.2, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }
    }

    #[test]
    fn read_writes_every_field() {
        let data = valid_mojom_color_space();
        let mut out = FakeColorSpace::default();
        assert!(read(&data, &mut out));
        assert_eq!(out.primaries, Some(PrimaryID::Custom));
        assert_eq!(out.transfer, Some(TransferID::Custom));
        assert_eq!(out.matrix, Some(MatrixID::Rgb));
        assert_eq!(out.range, Some(RangeID::Full));
        assert_eq!(out.primary_matrix, data.custom_primary_matrix);
        assert_eq!(out.transfer_params, [2.2, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn read_returns_false_for_invalid_floats() {
        let nan = f32::NAN;
        let inf = f32::INFINITY;

        // NaN custom primaries.
        let mut data = valid_mojom_color_space();
        data.custom_primary_matrix[0] = nan;
        assert!(!read(&data, &mut FakeColorSpace::default()));

        // Inf custom primaries.
        let mut data = valid_mojom_color_space();
        data.custom_primary_matrix[0] = inf;
        assert!(!read(&data, &mut FakeColorSpace::default()));

        // NaN transfer parameter g.
        let mut data = valid_mojom_color_space();
        data.transfer_params[6] = nan;
        assert!(!read(&data, &mut FakeColorSpace::default()));

        // Inf transfer parameter g.
        let mut data = valid_mojom_color_space();
        data.transfer_params[6] = inf;
        assert!(!read(&data, &mut FakeColorSpace::default()));
    }

    #[test]
    fn read_keeps_the_fields_read_before_a_failure() {
        // The primaries and the IDs are written before the check, as in the
        // C++ code, and the check of the transfer parameters comes last.
        let mut data = valid_mojom_color_space();
        data.transfer_params[3] = f32::NEG_INFINITY;
        let mut out = FakeColorSpace::default();
        assert!(!read(&data, &mut out));
        assert_eq!(out.primaries, Some(PrimaryID::Custom));
        assert_eq!(out.primary_matrix, data.custom_primary_matrix);
        assert_eq!(out.transfer_params, data.transfer_params);
    }

    #[test]
    fn array_getters_return_the_fields() {
        let mut fake = FakeColorSpace::default();
        assert!(read(&valid_mojom_color_space(), &mut fake));
        assert_eq!(custom_primary_matrix(&fake), &fake.primary_matrix[..]);
        assert_eq!(
            transfer_params(&fake),
            &[2.2, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0][..]
        );
    }
}
