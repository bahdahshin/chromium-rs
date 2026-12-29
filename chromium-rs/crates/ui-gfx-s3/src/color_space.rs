// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/color_space.h` and `.cc`.
//!
//! `ColorSpace` names a color space by enums (primaries, transfer function,
//! matrix and range), or by a custom matrix and transfer function. Many of its
//! functions call Skia or skcms. Those calls are in [`ColorSpaceSkia`], which the
//! caller implements. Skia's named constants are behind it too, because their
//! headers are not in this checkout. The logic that uses them is ported here.
//!
//! The functions that take `skia: &impl ColorSpaceSkia` are the ones that need
//! those calls. The rest are plain Rust.

use std::cmp::Ordering;

use dbus_s1::skcolorspace_primaries::{
    get_d65_primaries_from_to_xyz_d50_matrix, named, ColorSpacePrimaries, Skcms,
};
use dbus_s1::skia_utils_base::skcms_transfer_function_to_string;
use third_party_api::skia::{ColorSpace as SkColorSpace, Matrix3x3, TransferFunction, M44};

use crate::display_color_spaces::ContentColorUsage;

/// The default peak luminance of HLG, in nits (`kDefaultPeakWhite`).
const DEFAULT_PEAK_WHITE: f32 = 1000.0;

/// The default system gamma of HLG (`kDefaultSystemGamma`).
const DEFAULT_SYSTEM_GAMMA: f32 = 1.2;

/// The identity matrix, `SkNamedGamut::kXYZ`.
const XYZ_IDENTITY: Matrix3x3 = Matrix3x3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

/// `SkNamedTransferFn::kLinear`, which is `{g = 1, a = 1}` with the rest zero.
const LINEAR_TRANSFER: TransferFunction = TransferFunction {
    g: 1.0,
    a: 1.0,
    b: 0.0,
    c: 0.0,
    d: 0.0,
    e: 0.0,
    f: 0.0,
};

/// The Skia and skcms calls, and the named constants, that `color_space.cc`
/// uses. The caller implements them.
///
/// Each method documents the C++ it stands for. The named constants are the
/// values of Skia's `SkNamedTransferFn`, `SkNamedGamut` and `SkNamedPrimaries`.
pub trait ColorSpaceSkia: Skcms {
    /// The named transfer functions that Chromium uses.
    fn named_transfer_fn(&self, id: NamedTransferFn) -> TransferFunction;

    /// The named gamuts (to XYZ D50) that Chromium uses.
    fn named_gamut(&self, id: NamedGamut) -> Matrix3x3;

    /// The named primaries that `dbus_s1::skcolorspace_primaries::named` does
    /// not have.
    fn named_primaries(&self, id: NamedPrimaries) -> ColorSpacePrimaries;

    /// `skcms_TransferFunction_isSRGBish`.
    fn transfer_is_srgbish(&self, f: &TransferFunction) -> bool;
    /// `skcms_TransferFunction_isPQish`.
    fn transfer_is_pqish(&self, f: &TransferFunction) -> bool;
    /// `skcms_TransferFunction_isPQ`.
    fn transfer_is_pq(&self, f: &TransferFunction) -> bool;
    /// `skcms_TransferFunction_isHLGish`.
    fn transfer_is_hlgish(&self, f: &TransferFunction) -> bool;
    /// `skcms_TransferFunction_isHLG`.
    fn transfer_is_hlg(&self, f: &TransferFunction) -> bool;

    /// `skcms_TransferFunction_makeHLG`.
    fn transfer_make_hlg(
        &self,
        hdr_reference_white: f32,
        peak_white: f32,
        system_gamma: f32,
    ) -> TransferFunction;

    /// `skcms_TransferFunction_makePQ`.
    fn transfer_make_pq(&self, hdr_reference_white: f32) -> TransferFunction;

    /// `SkTransferFnInverse`.
    fn transfer_invert(&self, f: &TransferFunction) -> TransferFunction;

    /// `SkColorSpacePrimaries::toXYZD50`. `None` if the primaries are singular.
    fn primaries_to_xyz_d50(&self, primaries: &ColorSpacePrimaries) -> Option<Matrix3x3>;

    /// `SkColorSpace::MakeRGB`. `None` if Skia refuses the transfer function
    /// or the matrix.
    fn make_rgb(&self, transfer: TransferFunction, to_xyz_d50: Matrix3x3) -> Option<SkColorSpace>;
}

/// Named transfer functions used by [`ColorSpace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedTransferFn {
    /// `SkNamedTransferFn::kIEC61966_2_1`, the sRGB curve.
    Srgb,
    /// `SkNamedTransferFn::kRec470SystemM`, the gamma 2.2 curve.
    Rec470SystemM,
    /// `SkNamedTransferFn::kRec470SystemBG`, the gamma 2.8 curve.
    Rec470SystemBG,
    /// `SkNamedTransferFn::kSMPTE_ST_240`.
    SmpteSt240,
    /// `SkNamedTransferFn::kSMPTE_ST_428_1`.
    SmpteSt4281,
    /// `SkNamedTransferFn::kPQ`.
    Pq,
}

/// Named gamuts used by [`ColorSpace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedGamut {
    /// `SkNamedGamut::kSRGB`.
    Srgb,
    /// `SkNamedGamut::kAdobeRGB`.
    AdobeRgb,
    /// `SkNamedGamut::kDisplayP3`.
    DisplayP3,
    /// `SkNamedGamut::kRec2020`.
    Rec2020,
}

/// Named primaries that the `dbus_s1` crate does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedPrimaries {
    /// `SkNamedPrimaries::kRec470SystemM`.
    Rec470SystemM,
    /// `SkNamedPrimaries::kRec470SystemBG`.
    Rec470SystemBG,
    /// `SkNamedPrimaries::kRec601`.
    Rec601,
    /// `SkNamedPrimaries::kSMPTE_ST_240`.
    SmpteSt240,
    /// `SkNamedPrimaries::kGenericFilm`.
    GenericFilm,
    /// `SkNamedPrimaries::kSMPTE_ST_428_1`.
    SmpteSt4281,
    /// `SkNamedPrimaries::kSMPTE_RP_431_2`.
    SmpteRp4312,
    /// `SkNamedPrimaries::kITU_T_H273_Value22`, EBU 3213-E.
    ItuTH273Value22,
}

/// `gfx::ColorSpace::PrimaryID`. The order is the C++ value order, which
/// `Ord` uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrimaryID {
    #[default]
    Invalid,
    /// BT.709 is also the primaries of sRGB.
    Bt709,
    Bt470M,
    Bt470BG,
    Smpte170M,
    Smpte240M,
    Film,
    Bt2020,
    SmpteSt4281,
    SmpteRp4312,
    P3,
    XyzD50,
    AdobeRgb,
    /// The primaries of the "Generic RGB" profile of Apple ColorSync.
    AppleGenericRgb,
    /// A very wide gamut with rotated primaries. Used by layout tests.
    WideGamutColorSpin,
    /// The primaries of the custom primary matrix.
    Custom,
    Ebu3213E,
}

impl PrimaryID {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Ebu3213E;

    /// The C++ enumerator name, as `ToString` prints it.
    fn name(self) -> &'static str {
        match self {
            Self::Invalid => "INVALID",
            Self::Bt709 => "BT709",
            Self::Bt470M => "BT470M",
            Self::Bt470BG => "BT470BG",
            Self::Smpte170M => "SMPTE170M",
            Self::Smpte240M => "SMPTE240M",
            Self::Film => "FILM",
            Self::Bt2020 => "BT2020",
            Self::SmpteSt4281 => "SMPTEST428_1",
            Self::SmpteRp4312 => "SMPTEST431_2",
            Self::P3 => "P3",
            Self::XyzD50 => "XYZ_D50",
            Self::AdobeRgb => "ADOBE_RGB",
            Self::AppleGenericRgb => "APPLE_GENERIC_RGB",
            Self::WideGamutColorSpin => "WIDE_GAMUT_COLOR_SPIN",
            Self::Custom => "CUSTOM",
            Self::Ebu3213E => "EBU_3213_E",
        }
    }
}

/// `gfx::ColorSpace::TransferID`. The order is the C++ value order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TransferID {
    #[default]
    Invalid,
    Bt709,
    /// The gamma 1.961 curve of macOS BT.709 hardware-decoded frames.
    Bt709Apple,
    Gamma18,
    Gamma22,
    Gamma24,
    Gamma28,
    Smpte170M,
    Smpte240M,
    Linear,
    Log,
    LogSqrt,
    Iec61966Part24,
    Bt1361Ecg,
    Srgb,
    Bt2020Ten,
    Bt2020Twelve,
    /// Perceptual quantizer, also known as SMPTE ST 2084.
    Pq,
    SmpteSt4281,
    /// Hybrid-log gamma, also known as ARIB STD-B67.
    Hlg,
    /// The sRGB curve on [0, 1], continued beyond 1 and point symmetric below 0.
    SrgbHdr,
    /// The linear curve, defined for all real values.
    LinearHdr,
    /// A parametric transfer function given by the transfer parameters.
    Custom,
    /// An HDR parametric transfer function given by the transfer parameters.
    CustomHdr,
    /// Linear, with the value 1 at 80 nits. It needs an SDR white level.
    ScrgbLinear80Nits,
}

impl TransferID {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ScrgbLinear80Nits;

    fn name(self) -> &'static str {
        match self {
            Self::Invalid => "INVALID",
            Self::Bt709 => "BT709",
            Self::Bt709Apple => "BT709_APPLE",
            Self::Gamma18 => "GAMMA18",
            Self::Gamma22 => "GAMMA22",
            Self::Gamma24 => "GAMMA24",
            Self::Gamma28 => "GAMMA28",
            Self::Smpte170M => "SMPTE170M",
            Self::Smpte240M => "SMPTE240M",
            Self::Linear => "LINEAR",
            Self::Log => "LOG",
            Self::LogSqrt => "LOG_SQRT",
            Self::Iec61966Part24 => "IEC61966_2_4",
            Self::Bt1361Ecg => "BT1361_ECG",
            Self::Srgb => "SRGB",
            Self::Bt2020Ten => "BT2020_10",
            Self::Bt2020Twelve => "BT2020_12",
            Self::Pq => "PQ",
            Self::SmpteSt4281 => "SMPTEST428_1",
            Self::Hlg => "HLG",
            Self::SrgbHdr => "SRGB_HDR",
            Self::LinearHdr => "LINEAR_HDR",
            Self::Custom => "CUSTOM",
            Self::CustomHdr => "CUSTOM_HDR",
            Self::ScrgbLinear80Nits => "SCRGB_LINEAR_80_NITS",
        }
    }
}

/// `gfx::ColorSpace::MatrixID`. The order is the C++ value order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatrixID {
    #[default]
    Invalid,
    Rgb,
    Bt709,
    Fcc,
    Bt470BG,
    Smpte170M,
    Smpte240M,
    YCoCg,
    Bt2020Ncl,
    YDzDx,
    Gbr,
}

impl MatrixID {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Gbr;

    fn name(self) -> &'static str {
        match self {
            Self::Invalid => "INVALID",
            Self::Rgb => "RGB",
            Self::Bt709 => "BT709",
            Self::Fcc => "FCC",
            Self::Bt470BG => "BT470BG",
            Self::Smpte170M => "SMPTE170M",
            Self::Smpte240M => "SMPTE240M",
            Self::YCoCg => "YCOCG",
            Self::Bt2020Ncl => "BT2020_NCL",
            Self::YDzDx => "YDZDX",
            Self::Gbr => "GBR",
        }
    }
}

/// `gfx::ColorSpace::RangeID`. The order is the C++ value order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RangeID {
    #[default]
    Invalid,
    /// Limited Rec. 709 range, where RGB values run from 16 to 235.
    Limited,
    /// Full range, where RGB values run from 0 to 255.
    Full,
    /// The range is given by the transfer and matrix.
    Derived,
}

impl RangeID {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Derived;

    fn name(self) -> &'static str {
        match self {
            Self::Invalid => "INVALID",
            Self::Limited => "LIMITED",
            Self::Full => "FULL",
            Self::Derived => "DERIVED",
        }
    }
}

/// `gfx::ColorSpace::CompatSRGB`: which parts `GetWithCompatSRGB` replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompatSRGB {
    /// Only the transfer function.
    Transfer,
    /// The primaries and the transfer function.
    PrimariesAndTransfer,
}

/// `SkYUVColorSpace`, for the values that `ToSkYUVColorSpace` returns. The
/// Skia header is not in this checkout, so only these values are here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkYUVColorSpace {
    Rec709Full,
    Rec709Limited,
    JpegFull,
    Rec601Limited,
    Bt2020Bits8Full,
    Bt2020Bits8Limited,
    Bt2020Bits10Full,
    Bt2020Bits10Limited,
    Bt2020Bits12Full,
    Bt2020Bits12Limited,
    Bt2020Bits16Full,
    Bt2020Bits16Limited,
    FccFull,
    FccLimited,
    Smpte240Full,
    Smpte240Limited,
    YDzDxFull,
    YDzDxLimited,
    GbrFull,
    GbrLimited,
    YCgCoBits8Full,
    YCgCoBits8Limited,
    YCgCoBits10Full,
    YCgCoBits10Limited,
    YCgCoBits12Full,
    YCgCoBits12Limited,
    YCgCoBits16Full,
    YCgCoBits16Limited,
}

/// `gfx::ColorSpace`: a color space for color conversion. It is small enough to
/// send over IPC.
#[derive(Clone, Copy, Debug)]
pub struct ColorSpace {
    primaries: PrimaryID,
    transfer: TransferID,
    matrix: MatrixID,
    range: RangeID,
    /// Only used when `primaries` is `Custom`: the matrix to XYZ D50, by rows.
    custom_primary_matrix: [f32; 9],
    /// The transfer parameters. Only `transfer_param_count` of them are used,
    /// and the others are zero. For `Custom` and `CustomHdr` they are the
    /// fields a to g of the transfer function. For `Pq`, the SDR white level. For
    /// `Hlg`, the SDR white level, the peak luminance and the system gamma.
    transfer_params: [f32; 7],
}

impl Default for ColorSpace {
    /// An invalid color space: every ID is `INVALID`.
    fn default() -> Self {
        Self::from_ids(
            PrimaryID::Invalid,
            TransferID::Invalid,
            MatrixID::Invalid,
            RangeID::Invalid,
        )
    }
}

impl ColorSpace {
    /// The default number of nits for SDR white. It is used for color
    /// transformations that do not give an SDR white level, such as 2D canvas.
    pub const DEFAULT_SDR_WHITE_LEVEL: f32 = 203.0;

    /// The number of bits that `to_sk_yuv_color_space_default` assumes.
    const DEFAULT_BIT_DEPTH: i32 = 8;

    /// The primaries and transfer function, with RGB matrix and full range.
    pub const fn new(primaries: PrimaryID, transfer: TransferID) -> Self {
        Self::from_ids(primaries, transfer, MatrixID::Rgb, RangeID::Full)
    }

    /// The four IDs, with no custom parameters.
    pub const fn from_ids(
        primaries: PrimaryID,
        transfer: TransferID,
        matrix: MatrixID,
        range: RangeID,
    ) -> Self {
        Self {
            primaries,
            transfer,
            matrix,
            range,
            custom_primary_matrix: [0.0; 9],
            transfer_params: [0.0; 7],
        }
    }

    /// The four IDs, with an optional custom primary matrix and transfer
    /// function. The C++ constructor with the same parameters.
    pub fn with_custom(
        skia: &impl ColorSpaceSkia,
        primaries: PrimaryID,
        transfer: TransferID,
        matrix: MatrixID,
        range: RangeID,
        custom_primary_matrix: Option<&Matrix3x3>,
        custom_transfer_fn: Option<&TransferFunction>,
    ) -> Self {
        let mut result = Self::from_ids(primaries, transfer, matrix, range);
        if let Some(to_xyz_d50) = custom_primary_matrix {
            result.set_custom_primaries(skia, to_xyz_d50);
        }
        if let Some(fn_) = custom_transfer_fn {
            result.set_custom_transfer_function(skia, fn_, transfer == TransferID::CustomHdr);
        }
        result
    }

    /// The C++ constructor from primaries and a transfer function. If the
    /// primaries are singular, the result is invalid, with RGB and full range.
    pub fn from_primaries_and_transfer(
        skia: &impl ColorSpaceSkia,
        primaries: &ColorSpacePrimaries,
        fn_: &TransferFunction,
    ) -> Self {
        let mut result = Self::from_ids(
            PrimaryID::Invalid,
            TransferID::Invalid,
            MatrixID::Rgb,
            RangeID::Full,
        );
        let Some(to_xyz_d50) = skia.primaries_to_xyz_d50(primaries) else {
            return result;
        };
        result.set_custom_primaries(skia, &to_xyz_d50);
        result.set_custom_transfer_function(skia, fn_, false);
        result
    }

    /// The C++ constructor from a `SkColorSpace`. A null color space gives an
    /// invalid color space.
    ///
    /// The C++ code first tries `isNumericalTransferFn`, and then the HLG and
    /// PQ forms of a table transfer function. A [`SkColorSpace`] always has a
    /// numerical transfer function, so only that branch is ported.
    pub fn from_sk_color_space(
        skia: &impl ColorSpaceSkia,
        sk_color_space: Option<&SkColorSpace>,
        is_hdr: bool,
    ) -> Self {
        let mut result = Self::default();
        let Some(sk) = sk_color_space else {
            return result;
        };
        result.matrix = MatrixID::Rgb;
        result.range = RangeID::Full;
        result.set_custom_transfer_function(skia, &sk.transfer, is_hdr);
        result.set_custom_primaries(skia, &sk.to_xyz_d50);
        result
    }

    /// True if this is not the default object.
    pub fn is_valid(&self) -> bool {
        self.primaries != PrimaryID::Invalid
            && self.transfer != TransferID::Invalid
            && self.matrix != MatrixID::Invalid
            && self.range != RangeID::Invalid
    }

    pub const fn create_srgb() -> Self {
        Self::from_ids(
            PrimaryID::Bt709,
            TransferID::Srgb,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    pub const fn create_display_p3_d65() -> Self {
        Self::from_ids(
            PrimaryID::P3,
            TransferID::Srgb,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    /// A custom color space with the given matrix to XYZ D50 and transfer
    /// function.
    pub fn create_custom(
        skia: &impl ColorSpaceSkia,
        to_xyz_d50: &Matrix3x3,
        fn_: &TransferFunction,
    ) -> Self {
        Self::with_custom(
            skia,
            PrimaryID::Custom,
            TransferID::Custom,
            MatrixID::Rgb,
            RangeID::Full,
            Some(to_xyz_d50),
            Some(fn_),
        )
    }

    /// A custom color space with the given matrix to XYZ D50 and a named
    /// transfer function.
    pub fn create_custom_with_transfer(
        skia: &impl ColorSpaceSkia,
        to_xyz_d50: &Matrix3x3,
        transfer: TransferID,
    ) -> Self {
        Self::with_custom(
            skia,
            PrimaryID::Custom,
            transfer,
            MatrixID::Rgb,
            RangeID::Full,
            Some(to_xyz_d50),
            None,
        )
    }

    pub const fn create_xyz_d50() -> Self {
        Self::from_ids(
            PrimaryID::XyzD50,
            TransferID::Linear,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    /// Extended sRGB matches sRGB on [0, 1], and extends the transfer function
    /// to all real values.
    pub const fn create_extended_srgb() -> Self {
        Self::from_ids(
            PrimaryID::Bt709,
            TransferID::SrgbHdr,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    /// scRGB: the sRGB primaries with a linear transfer function over all real
    /// values.
    pub const fn create_srgb_linear() -> Self {
        Self::from_ids(
            PrimaryID::Bt709,
            TransferID::LinearHdr,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    /// scRGB with an SDR white level of 80 nits.
    pub const fn create_scrgb_linear80_nits() -> Self {
        Self::from_ids(
            PrimaryID::Bt709,
            TransferID::ScrgbLinear80Nits,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    /// HDR10: BT.2020 primaries with the PQ transfer function.
    pub const fn create_hdr10() -> Self {
        Self::from_ids(
            PrimaryID::Bt2020,
            TransferID::Pq,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    /// HLG: BT.2020 primaries with the HLG transfer function.
    pub const fn create_hlg() -> Self {
        Self::from_ids(
            PrimaryID::Bt2020,
            TransferID::Hlg,
            MatrixID::Rgb,
            RangeID::Full,
        )
    }

    /// An extended sRGB color space with 10 bits per channel. It has the sRGB
    /// curve, extended to 4.99 times the SDR headroom, and P3 primaries.
    pub fn create_extended_srgb10_bit(skia: &impl ColorSpaceSkia) -> Self {
        let srgb = skia.named_transfer_fn(NamedTransferFn::Srgb);
        // `kSRGBExtended1023Over510` in skcolorspace_trfn.h.
        let extended = TransferFunction {
            g: srgb.g,
            a: srgb.a * 1023.0 / 510.0,
            b: srgb.b,
            c: srgb.c * 1023.0 / 510.0,
            d: srgb.d * 1023.0 / 510.0,
            e: srgb.e,
            f: srgb.f,
        };
        Self::with_custom(
            skia,
            PrimaryID::P3,
            TransferID::CustomHdr,
            MatrixID::Rgb,
            RangeID::Full,
            None,
            Some(&extended),
        )
    }

    /// Creates a color space for JPEG images. The C++ source notes that the
    /// primaries and transfer function it uses are not the ones it names.
    pub const fn create_jpeg() -> Self {
        Self::from_ids(
            PrimaryID::Bt709,
            TransferID::Srgb,
            MatrixID::Smpte170M,
            RangeID::Full,
        )
    }

    pub const fn create_rec601() -> Self {
        Self::from_ids(
            PrimaryID::Smpte170M,
            TransferID::Smpte170M,
            MatrixID::Smpte170M,
            RangeID::Limited,
        )
    }

    pub const fn create_rec709() -> Self {
        Self::from_ids(
            PrimaryID::Bt709,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        )
    }

    /// `operator==`. The custom primaries and the transfer parameters are
    /// compared by their bits, as the C++ compares their bytes.
    pub fn equals(&self, other: &Self) -> bool {
        if self.primaries != other.primaries
            || self.transfer != other.transfer
            || self.matrix != other.matrix
            || self.range != other.range
        {
            return false;
        }
        if self.primaries == PrimaryID::Custom
            && bytes_of(&self.custom_primary_matrix) != bytes_of(&other.custom_primary_matrix)
        {
            return false;
        }
        let param_count = transfer_param_count(self.transfer);
        if param_count != 0
            && bytes_of(&self.transfer_params[..param_count])
                != bytes_of(&other.transfer_params[..param_count])
        {
            return false;
        }
        true
    }

    /// `operator<`. It orders by the IDs, then by the custom matrix and the
    /// transfer parameters, comparing bytes as the C++ does.
    pub fn less_than(&self, other: &Self) -> bool {
        match self.primaries.cmp(&other.primaries) {
            Ordering::Less => return true,
            Ordering::Greater => return false,
            Ordering::Equal => {}
        }
        match self.transfer.cmp(&other.transfer) {
            Ordering::Less => return true,
            Ordering::Greater => return false,
            Ordering::Equal => {}
        }
        match self.matrix.cmp(&other.matrix) {
            Ordering::Less => return true,
            Ordering::Greater => return false,
            Ordering::Equal => {}
        }
        match self.range.cmp(&other.range) {
            Ordering::Less => return true,
            Ordering::Greater => return false,
            Ordering::Equal => {}
        }
        if self.primaries == PrimaryID::Custom {
            let lhs = bytes_of(&self.custom_primary_matrix);
            let rhs = bytes_of(&other.custom_primary_matrix);
            match lhs.cmp(&rhs) {
                Ordering::Less => return true,
                Ordering::Greater => return false,
                Ordering::Equal => {}
            }
        }
        let param_count = transfer_param_count(self.transfer);
        if param_count != 0 {
            return bytes_of(&self.transfer_params[..param_count])
                < bytes_of(&other.transfer_params[..param_count]);
        }
        false
    }

    /// A hash of the color space. The C++ code XORs the bits of some fields.
    pub fn get_hash(&self) -> usize {
        let mut result: u64 = (self.primaries as u64)
            | ((self.transfer as u64) << 8)
            | ((self.matrix as u64) << 16)
            | ((self.range as u64) << 24);
        if self.primaries == PrimaryID::Custom {
            result ^= u64::from(self.custom_primary_matrix[0].to_bits());
            result ^= u64::from(self.custom_primary_matrix[4].to_bits());
            result ^= u64::from(self.custom_primary_matrix[8].to_bits());
        }
        result ^= u64::from(self.transfer_params[3].to_bits());
        result ^= u64::from(self.transfer_params[6].to_bits());
        result as usize
    }

    /// True if the color space is wider than sRGB.
    pub fn is_wide(&self) -> bool {
        if matches!(
            self.transfer,
            TransferID::SrgbHdr | TransferID::LinearHdr | TransferID::CustomHdr
        ) {
            return true;
        }
        matches!(
            self.primaries,
            PrimaryID::Bt2020
                | PrimaryID::SmpteRp4312
                | PrimaryID::P3
                | PrimaryID::AdobeRgb
                | PrimaryID::WideGamutColorSpin
                | PrimaryID::Custom
        )
    }

    /// True if the transfer function is an HDR one: PQ, HLG, or a linear or
    /// sRGB curve that extends to HDR values.
    pub fn is_hdr(&self) -> bool {
        matches!(
            self.transfer,
            TransferID::Pq
                | TransferID::Hlg
                | TransferID::LinearHdr
                | TransferID::SrgbHdr
                | TransferID::CustomHdr
                | TransferID::ScrgbLinear80Nits
        )
    }

    /// True if a default tone mapping applies to content in this color space:
    /// PQ and HLG.
    pub fn is_tone_mapped_by_default(&self) -> bool {
        matches!(self.transfer, TransferID::Pq | TransferID::Hlg)
    }

    /// True if the SDR white level changes how the color space is read.
    pub fn is_affected_by_sdr_white_level(&self) -> bool {
        matches!(
            self.transfer,
            TransferID::Pq | TransferID::Hlg | TransferID::ScrgbLinear80Nits
        )
    }

    /// The color space with `sdr_white_level` as its SDR white level. A color
    /// space that the level does not affect is returned unchanged. If Skia
    /// cannot make the color space, the result is invalid.
    pub fn get_with_sdr_white_level(
        &self,
        skia: &impl ColorSpaceSkia,
        sdr_white_level: f32,
    ) -> Self {
        if !self.is_affected_by_sdr_white_level() {
            return *self;
        }
        let sk = self.to_sk_color_space(skia, Some(sdr_white_level));
        Self::from_sk_color_space(skia, sk.as_ref(), true)
    }

    /// True if the encoded values can be outside 0 to 1.
    pub fn full_range_encoded_values(&self) -> bool {
        matches!(
            self.transfer,
            TransferID::LinearHdr
                | TransferID::SrgbHdr
                | TransferID::CustomHdr
                | TransferID::ScrgbLinear80Nits
                | TransferID::Bt1361Ecg
                | TransferID::Iec61966Part24
        )
    }

    /// The content color usage: sRGB, wide color gamut, or HDR.
    pub fn get_content_color_usage(&self) -> ContentColorUsage {
        if self.is_hdr() {
            return ContentColorUsage::Hdr;
        }
        if self.is_wide() {
            return ContentColorUsage::WideColorGamut;
        }
        ContentColorUsage::Srgb
    }

    /// This color space with any YUV to RGB conversion removed.
    pub fn get_as_rgb(&self) -> Self {
        let mut result = *self;
        if self.is_valid() {
            result.matrix = MatrixID::Rgb;
        }
        result
    }

    /// This color space with any range adjustment or YUV to RGB conversion
    /// removed.
    pub fn get_as_full_range_rgb(&self) -> Self {
        let mut result = *self;
        if !self.is_valid() {
            return result;
        }
        result.matrix = MatrixID::Rgb;
        result.range = RangeID::Full;
        result
    }

    /// Replaces the components named by `components` with their sRGB
    /// equivalents, for legacy SDR video. Returns `self` if it is not valid.
    ///
    /// Primaries SMPTE 170M and 240M become BT.709. Transfers BT.709 Apple,
    /// SMPTE 170M and SMPTE 240M become sRGB.
    pub fn get_with_compat_srgb(&self, components: CompatSRGB) -> Self {
        let mut result = *self;
        if !self.is_valid() {
            return result;
        }
        if components == CompatSRGB::PrimariesAndTransfer
            && matches!(
                result.primaries,
                PrimaryID::Smpte170M | PrimaryID::Smpte240M
            )
        {
            result.primaries = PrimaryID::Bt709;
        }
        if matches!(
            result.transfer,
            TransferID::Bt709Apple | TransferID::Smpte170M | TransferID::Smpte240M
        ) {
            result.transfer = TransferID::Srgb;
        }
        result
    }

    /// The color space with every value scaled by `factor`. Converting from
    /// sRGB to `GetScaledColorSpace(2.0)` gives half the brightness in linear
    /// lumens.
    ///
    /// If the matrix to XYZ D50 cannot be made, the result is this color space.
    pub fn get_scaled_color_space(&self, skia: &impl ColorSpaceSkia, factor: f32) -> Self {
        let mut result = *self;
        let Some(mut to_xyz_d50) = self.get_primary_matrix(skia) else {
            return result;
        };
        for row in &mut to_xyz_d50.0 {
            for val in row {
                *val *= factor;
            }
        }
        result.set_custom_primaries(skia, &to_xyz_d50);
        result
    }

    /// True if blending in this color space is close enough to blending in
    /// sRGB. Only PQ and nearly linear transfer functions are not.
    pub fn is_suitable_for_blending(&self) -> bool {
        match self.transfer {
            TransferID::Pq
            | TransferID::Hlg
            | TransferID::LinearHdr
            | TransferID::ScrgbLinear80Nits => false,
            TransferID::CustomHdr => {
                const MIN_GAMMA: f32 = 1.25;
                self.custom_transfer_function().g >= MIN_GAMMA
            }
            _ => true,
        }
    }

    /// The color space with the matrix and range replaced.
    pub fn get_with_matrix_and_range(&self, matrix: MatrixID, range: RangeID) -> Self {
        let mut result = *self;
        if !self.is_valid() {
            return result;
        }
        result.matrix = matrix;
        result.range = range;
        result
    }

    /// The color space with an HDR version of its transfer function, if it
    /// has one.
    pub fn get_as_hdr(&self, skia: &impl ColorSpaceSkia) -> Self {
        let mut result = *self;
        if let Some(fn_) = result.get_transfer_function(skia, None) {
            result.set_custom_transfer_function(skia, &fn_, true);
        }
        result
    }

    /// The color space with the named transfer function `transfer`.
    /// `Custom` and `CustomHdr` are not allowed here, as the C++ code checks.
    pub fn get_with_transfer_function(&self, transfer: TransferID) -> Self {
        let mut result = *self;
        result.transfer = transfer;
        result
    }

    /// The color space with the transfer function `fn_`, which is HDR if
    /// `is_hdr`.
    pub fn get_with_custom_transfer_function(
        &self,
        skia: &impl ColorSpaceSkia,
        fn_: &TransferFunction,
        is_hdr: bool,
    ) -> Self {
        let mut result = *self;
        result.set_custom_transfer_function(skia, fn_, is_hdr);
        result
    }

    /// The Skia color space for this one. `None` for non-RGB spaces, spaces
    /// with a range other than full, invalid spaces, and spaces that need an
    /// SDR white level that is not given.
    pub fn to_sk_color_space(
        &self,
        skia: &impl ColorSpaceSkia,
        sdr_white_level: Option<f32>,
    ) -> Option<SkColorSpace> {
        if !self.is_valid() || self.matrix != MatrixID::Rgb || self.range != RangeID::Full {
            return None;
        }
        if self.primaries == PrimaryID::Bt709 {
            if self.transfer == TransferID::Srgb {
                // `SkColorSpace::MakeSRGB()`.
                return skia.make_rgb(
                    skia.named_transfer_fn(NamedTransferFn::Srgb),
                    skia.named_gamut(NamedGamut::Srgb),
                );
            }
            if matches!(self.transfer, TransferID::Linear | TransferID::LinearHdr) {
                // `SkColorSpace::MakeSRGBLinear()`.
                return skia.make_rgb(LINEAR_TRANSFER, skia.named_gamut(NamedGamut::Srgb));
            }
        }

        // The default is the sRGB curve, written out as in the C++ code.
        let mut transfer_fn = TransferFunction {
            g: 2.4,
            a: 0.947_867_345_704_f64 as f32,
            b: 0.052_132_654_296_f64 as f32,
            c: 0.077_399_380_805_f64 as f32,
            d: 0.040_449_937_172_f64 as f32,
            e: 0.0,
            f: 0.0,
        };
        match self.transfer {
            TransferID::Srgb => {}
            TransferID::Linear | TransferID::LinearHdr => {
                transfer_fn = LINEAR_TRANSFER;
            }
            TransferID::Hlg => {
                let hdr_reference_white =
                    sdr_white_level.unwrap_or(if self.transfer_params[0] > 0.0 {
                        self.transfer_params[0]
                    } else {
                        Self::DEFAULT_SDR_WHITE_LEVEL
                    });
                let peak_white = if self.transfer_params[1] > 0.0 {
                    self.transfer_params[1]
                } else {
                    DEFAULT_PEAK_WHITE
                };
                let system_gamma = if self.transfer_params[2] > 0.0 {
                    self.transfer_params[2]
                } else {
                    DEFAULT_SYSTEM_GAMMA
                };
                transfer_fn = skia.transfer_make_hlg(hdr_reference_white, peak_white, system_gamma);
            }
            TransferID::Pq => {
                let hdr_reference_white =
                    sdr_white_level.unwrap_or(if self.transfer_params[0] > 0.0 {
                        self.transfer_params[0]
                    } else {
                        Self::DEFAULT_SDR_WHITE_LEVEL
                    });
                transfer_fn = skia.transfer_make_pq(hdr_reference_white);
            }
            _ => {
                // The C++ code logs an error here. The caller sees `None`.
                transfer_fn = self.get_transfer_function(skia, sdr_white_level)?;
            }
        }

        let gamut = match self.primaries {
            PrimaryID::Bt709 => skia.named_gamut(NamedGamut::Srgb),
            PrimaryID::AdobeRgb => skia.named_gamut(NamedGamut::AdobeRgb),
            PrimaryID::P3 => skia.named_gamut(NamedGamut::DisplayP3),
            PrimaryID::Bt2020 => skia.named_gamut(NamedGamut::Rec2020),
            // If the matrix cannot be made, the C++ gamut keeps its sRGB
            // initial value.
            _ => self
                .get_primary_matrix(skia)
                .unwrap_or_else(|| skia.named_gamut(NamedGamut::Srgb)),
        };
        // The C++ code logs if Skia refuses. The caller sees `None`.
        skia.make_rgb(transfer_fn, gamut)
    }

    /// `ColorSpace::GetPrimaryID`.
    pub fn get_primary_id(&self) -> PrimaryID {
        self.primaries
    }

    /// `ColorSpace::GetTransferID`.
    pub fn get_transfer_id(&self) -> TransferID {
        self.transfer
    }

    /// `ColorSpace::GetMatrixID`.
    pub fn get_matrix_id(&self) -> MatrixID {
        self.matrix
    }

    /// `ColorSpace::GetRangeID`.
    pub fn get_range_id(&self) -> RangeID {
        self.range
    }

    /// True if the transfer function is an extended `skcms` function. This is
    /// true unless the matrix is not RGB.
    pub fn has_extended_sk_transfer_fn(&self) -> bool {
        self.matrix == MatrixID::Rgb
    }

    /// True if the transfer function has the values of `fn_`.
    ///
    /// For a transfer function that has no values here, the C++ reads an unset
    /// function. This port returns false.
    pub fn is_transfer_function_equal_to(
        &self,
        skia: &impl ColorSpaceSkia,
        fn_: &TransferFunction,
    ) -> bool {
        if self.transfer == TransferID::Pq {
            return skia.transfer_is_pqish(fn_) || skia.transfer_is_pq(fn_);
        }
        if self.transfer == TransferID::Hlg {
            return skia.transfer_is_hlgish(fn_) || skia.transfer_is_hlg(fn_);
        }
        if !skia.transfer_is_srgbish(fn_) {
            return false;
        }
        let Some(transfer_fn) = self.get_transfer_function(skia, None) else {
            return false;
        };
        fn_.a == transfer_fn.a
            && fn_.b == transfer_fn.b
            && fn_.c == transfer_fn.c
            && fn_.d == transfer_fn.d
            && fn_.e == transfer_fn.e
            && fn_.f == transfer_fn.f
            && fn_.g == transfer_fn.g
    }

    /// True if every color in `other` can be expressed in this color space.
    pub fn contains(&self, skia: &impl ColorSpaceSkia, other: &Self) -> bool {
        if self.primaries == PrimaryID::Invalid || other.primaries == PrimaryID::Invalid {
            return false;
        }
        if self.primaries != PrimaryID::Custom && other.primaries == PrimaryID::Bt709 {
            return primary_id_contains_srgb(self.primaries);
        }
        let Some(other_to_xyz) = other.get_primary_matrix(skia) else {
            return false;
        };
        let Some(this_to_xyz) = self.get_primary_matrix(skia) else {
            return false;
        };
        let xyz_to_this = skia.matrix3x3_invert(&this_to_xyz);
        let matrix = skia.matrix3x3_concat(&xyz_to_this, &other_to_xyz);
        const EPSILON: f32 = 0.001;
        for row in matrix.0 {
            for value in row {
                if !(-EPSILON..=1.0 + EPSILON).contains(&value) {
                    return false;
                }
            }
        }
        true
    }

    /// The chromaticities of the primaries.
    pub fn get_primaries(&self, skia: &impl ColorSpaceSkia) -> ColorSpacePrimaries {
        let matrix = self.custom_matrix();
        get_color_space_primaries(skia, self.primaries, Some(&matrix))
    }

    /// The matrix to XYZ D50 of the primaries. `None` if Skia cannot make it.
    pub fn get_primary_matrix(&self, skia: &impl ColorSpaceSkia) -> Option<Matrix3x3> {
        if self.primaries == PrimaryID::Custom {
            Some(self.custom_matrix())
        } else {
            primary_matrix_of(skia, self.primaries)
        }
    }

    /// `GetPrimaryMatrix()` returning `SkM44`: the matrix of
    /// [`Self::get_primary_matrix`], as a 4x4 matrix. `None` where that one
    /// gives `None`.
    pub fn get_primary_matrix_m44(&self, skia: &impl ColorSpaceSkia) -> Option<M44> {
        self.get_primary_matrix(skia)
            .map(|matrix| sk_m44_from_skcms_matrix3x3(&matrix))
    }

    /// `AsGLColorSpace`. The C++ code casts this object to an opaque GL type.
    /// The GL side is not in any slice, so this returns the same object.
    pub fn as_gl_color_space(&self) -> &Self {
        self
    }

    /// The parametric transfer function, if there is one. `sdr_white_level` is
    /// needed for the scRGB transfer function, and it is `None` for the other
    /// functions.
    pub fn get_transfer_function(
        &self,
        skia: &impl ColorSpaceSkia,
        sdr_white_level: Option<f32>,
    ) -> Option<TransferFunction> {
        match self.transfer {
            TransferID::Custom | TransferID::CustomHdr => Some(self.custom_transfer_function()),
            TransferID::ScrgbLinear80Nits => sdr_white_level.map(|white| TransferFunction {
                g: 1.0,
                a: 80.0 / white,
                b: 0.0,
                c: 0.0,
                d: 0.0,
                e: 0.0,
                f: 0.0,
            }),
            _ => {
                let (fn_, found) = static_transfer_function(skia, self.transfer);
                found.then_some(fn_)
            }
        }
    }

    /// The inverse of [`Self::get_transfer_function`].
    pub fn get_inverse_transfer_function(
        &self,
        skia: &impl ColorSpaceSkia,
        sdr_white_level: Option<f32>,
    ) -> Option<TransferFunction> {
        let fn_ = self.get_transfer_function(skia, sdr_white_level)?;
        Some(skia.transfer_invert(&fn_))
    }

    /// The matrix that transfers from RGB to YUV, for `bit_depth` bits per
    /// channel. Bit depths below 8 are not valid, and the C++ code checks that.
    pub fn get_transfer_matrix(&self, bit_depth: i32) -> M44 {
        // `1 << bit_depth` wraps, rather than panicking, for an invalid depth.
        let chroma_0_5 = (1i32.wrapping_shl(bit_depth.wrapping_sub(1) as u32) as f32)
            / 1i32.wrapping_shl(bit_depth as u32).wrapping_sub(1) as f32;
        let (kr, kb): (f32, f32);
        match self.matrix {
            MatrixID::Rgb | MatrixID::Invalid => return identity_m44(),
            MatrixID::Bt709 => {
                kr = 0.2126;
                kb = 0.0722;
            }
            MatrixID::Fcc => {
                kr = 0.30;
                kb = 0.11;
            }
            MatrixID::Bt470BG | MatrixID::Smpte170M => {
                kr = 0.299;
                kb = 0.114;
            }
            MatrixID::Smpte240M => {
                kr = 0.212;
                kb = 0.087;
            }
            MatrixID::YCoCg => {
                return M44([
                    [0.25, 0.5, 0.25, 0.0],
                    [-0.25, 0.5, -0.25, chroma_0_5],
                    [0.5, 0.0, -0.5, chroma_0_5],
                    [0.0, 0.0, 0.0, 1.0],
                ]);
            }
            MatrixID::Bt2020Ncl => {
                kr = 0.2627;
                kb = 0.0593;
            }
            MatrixID::YDzDx => {
                return M44([
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, -0.5, 0.986_566 / 2.0, chroma_0_5],
                    [0.5, -0.991_902 / 2.0, 0.0, chroma_0_5],
                    [0.0, 0.0, 0.0, 1.0],
                ]);
            }
            MatrixID::Gbr => {
                return M44([
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ]);
            }
        }
        let kg = 1.0 - kr - kb;
        let u_m = 0.5 / (1.0 - kb);
        let v_m = 0.5 / (1.0 - kr);
        M44([
            [kr, kg, kb, 0.0],
            [u_m * -kr, u_m * -kg, u_m * (1.0 - kb), chroma_0_5],
            [v_m * (1.0 - kr), v_m * -kg, v_m * -kb, chroma_0_5],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// The matrix that takes values in this range to full range, for
    /// `bit_depth` bits per channel.
    pub fn get_range_adjust_matrix(&self, bit_depth: i32) -> M44 {
        match self.range {
            RangeID::Full | RangeID::Invalid => return identity_m44(),
            RangeID::Derived | RangeID::Limited => {}
        }
        let shift = bit_depth.wrapping_sub(8) as u32;
        let a_y = 219i32.wrapping_shl(shift) as f32;
        let c = 1i32.wrapping_shl(bit_depth as u32).wrapping_sub(1) as f32;
        let scale_y = c / a_y;
        match self.matrix {
            MatrixID::Rgb | MatrixID::Gbr | MatrixID::Invalid | MatrixID::YCoCg => {
                scale_then_translate(
                    scale_y,
                    scale_y,
                    scale_y,
                    -16.0 / 219.0,
                    -16.0 / 219.0,
                    -16.0 / 219.0,
                )
            }
            MatrixID::Bt709
            | MatrixID::Fcc
            | MatrixID::Bt470BG
            | MatrixID::Smpte170M
            | MatrixID::Smpte240M
            | MatrixID::Bt2020Ncl
            | MatrixID::YDzDx => {
                let a_uv = 224i32.wrapping_shl(shift) as f32;
                let scale_uv = c / a_uv;
                let chroma_midpoint = 1i32.wrapping_shl(bit_depth.wrapping_sub(1) as u32) as f32;
                let translate_uv = chroma_midpoint / c - chroma_midpoint / a_uv;
                scale_then_translate(
                    scale_y,
                    scale_uv,
                    scale_uv,
                    -16.0 / 219.0,
                    translate_uv,
                    translate_uv,
                )
            }
        }
    }

    /// The YUV color space for `bit_depth` bits per channel, if there is one.
    /// The C++ code returns it through an out parameter.
    pub fn to_sk_yuv_color_space(&self, bit_depth: i32) -> Option<SkYUVColorSpace> {
        let full = self.range == RangeID::Full;
        let out = match self.matrix {
            MatrixID::Bt709 => {
                if full {
                    SkYUVColorSpace::Rec709Full
                } else {
                    SkYUVColorSpace::Rec709Limited
                }
            }
            MatrixID::Bt470BG | MatrixID::Smpte170M => {
                if full {
                    SkYUVColorSpace::JpegFull
                } else {
                    SkYUVColorSpace::Rec601Limited
                }
            }
            MatrixID::Bt2020Ncl => {
                if bit_depth <= 8 {
                    if full {
                        SkYUVColorSpace::Bt2020Bits8Full
                    } else {
                        SkYUVColorSpace::Bt2020Bits8Limited
                    }
                } else if bit_depth <= 10 {
                    if full {
                        SkYUVColorSpace::Bt2020Bits10Full
                    } else {
                        SkYUVColorSpace::Bt2020Bits10Limited
                    }
                } else if bit_depth <= 12 {
                    if full {
                        SkYUVColorSpace::Bt2020Bits12Full
                    } else {
                        SkYUVColorSpace::Bt2020Bits12Limited
                    }
                } else if full {
                    SkYUVColorSpace::Bt2020Bits16Full
                } else {
                    SkYUVColorSpace::Bt2020Bits16Limited
                }
            }
            MatrixID::Fcc => {
                if full {
                    SkYUVColorSpace::FccFull
                } else {
                    SkYUVColorSpace::FccLimited
                }
            }
            MatrixID::Smpte240M => {
                if full {
                    SkYUVColorSpace::Smpte240Full
                } else {
                    SkYUVColorSpace::Smpte240Limited
                }
            }
            MatrixID::YDzDx => {
                if full {
                    SkYUVColorSpace::YDzDxFull
                } else {
                    SkYUVColorSpace::YDzDxLimited
                }
            }
            MatrixID::Gbr => {
                if full {
                    SkYUVColorSpace::GbrFull
                } else {
                    SkYUVColorSpace::GbrLimited
                }
            }
            MatrixID::YCoCg => {
                if bit_depth <= 8 {
                    if full {
                        SkYUVColorSpace::YCgCoBits8Full
                    } else {
                        SkYUVColorSpace::YCgCoBits8Limited
                    }
                } else if bit_depth <= 10 {
                    if full {
                        SkYUVColorSpace::YCgCoBits10Full
                    } else {
                        SkYUVColorSpace::YCgCoBits10Limited
                    }
                } else if bit_depth <= 12 {
                    if full {
                        SkYUVColorSpace::YCgCoBits12Full
                    } else {
                        SkYUVColorSpace::YCgCoBits12Limited
                    }
                } else if full {
                    SkYUVColorSpace::YCgCoBits16Full
                } else {
                    SkYUVColorSpace::YCgCoBits16Limited
                }
            }
            MatrixID::Rgb | MatrixID::Invalid => return None,
        };
        Some(out)
    }

    /// `ToSkYUVColorSpace` with the default bit depth of 8.
    pub fn to_sk_yuv_color_space_default(&self) -> Option<SkYUVColorSpace> {
        self.to_sk_yuv_color_space(Self::DEFAULT_BIT_DEPTH)
    }

    /// `ColorSpace::ToString`. The C++ code names the custom primaries through
    /// Skia, so this needs the skcms calls.
    pub fn to_string_with(&self, skia: &impl ColorSpaceSkia) -> String {
        let mut out = String::new();
        if self.primaries != PrimaryID::Custom {
            out.push_str("{primaries:");
        }
        if self.primaries == PrimaryID::Custom {
            out.push_str(
                &dbus_s1::skcolorspace_primaries::sk_color_space_primaries_to_string(
                    &self.get_primaries(skia),
                ),
            );
        } else {
            out.push_str(self.primaries.name());
        }

        out.push_str(", transfer:");
        match self.transfer {
            TransferID::Hlg => {
                out.push_str(&format!(
                    "HLG (white:{:.4} nits, peak:{:.4} nits, gamma:{:.4})",
                    nonpositive_or(self.transfer_params[0], Self::DEFAULT_SDR_WHITE_LEVEL),
                    nonpositive_or(self.transfer_params[1], DEFAULT_PEAK_WHITE),
                    nonpositive_or(self.transfer_params[2], DEFAULT_SYSTEM_GAMMA),
                ));
            }
            TransferID::Pq => {
                out.push_str(&format!(
                    "PQ (white:{:.4} nits)",
                    nonpositive_or(self.transfer_params[0], Self::DEFAULT_SDR_WHITE_LEVEL),
                ));
            }
            TransferID::Custom => {
                let fn_ = self.custom_transfer_function();
                out.push_str(&skcms_transfer_function_to_string(&fn_));
            }
            TransferID::CustomHdr => {
                let fn_ = self.custom_transfer_function();
                if fn_.g == 1.0
                    && fn_.a > 0.0
                    && fn_.b == 0.0
                    && fn_.c == 0.0
                    && fn_.d == 0.0
                    && fn_.e == 0.0
                    && fn_.f == 0.0
                {
                    out.push_str(&format!("LINEAR_HDR (slope {:.4})", fn_.a));
                } else {
                    out.push_str(&skcms_transfer_function_to_string(&fn_));
                }
            }
            TransferID::ScrgbLinear80Nits => out.push_str("scRGB linear (80 nit white)"),
            other => out.push_str(other.name()),
        }

        out.push_str(", matrix:");
        out.push_str(self.matrix.name());
        out.push_str(", range:");
        out.push_str(self.range.name());
        out.push('}');
        out
    }

    /// The custom primary matrix, by rows.
    fn custom_matrix(&self) -> Matrix3x3 {
        copy_array_to_matrix(&self.custom_primary_matrix)
    }

    /// The transfer function of the custom transfer parameters.
    fn custom_transfer_function(&self) -> TransferFunction {
        let p = &self.transfer_params;
        TransferFunction {
            a: p[0],
            b: p[1],
            c: p[2],
            d: p[3],
            e: p[4],
            f: p[5],
            g: p[6],
        }
    }

    /// Sets the primaries from the matrix to XYZ D50. If the matrix is that of
    /// a named primary, the ID is that primary. Otherwise it is `Custom`.
    fn set_custom_primaries(&mut self, skia: &impl ColorSpaceSkia, to_xyz_d50: &Matrix3x3) {
        const IDS_TO_CHECK: [PrimaryID; 15] = [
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
            PrimaryID::Ebu3213E,
        ];
        for id in IDS_TO_CHECK {
            // A matrix that Skia cannot make matches nothing.
            let Some(matrix) = primary_matrix_of(skia, id) else {
                continue;
            };
            if matrices_equal_within_tolerance(to_xyz_d50, &matrix, 0.001) {
                self.primaries = id;
                return;
            }
        }
        self.custom_primary_matrix = copy_matrix_to_array(to_xyz_d50);
        self.primaries = PrimaryID::Custom;
    }

    /// Sets the transfer function. It is the named function that matches, if
    /// there is one, and otherwise it is the custom one with its parameters.
    fn set_custom_transfer_function(
        &mut self,
        skia: &impl ColorSpaceSkia,
        fn_: &TransferFunction,
        is_hdr: bool,
    ) {
        self.transfer = if is_hdr {
            TransferID::CustomHdr
        } else {
            TransferID::Custom
        };
        if self.transfer == TransferID::Custom {
            const IDS_TO_CHECK: [TransferID; 9] = [
                TransferID::Srgb,
                TransferID::Linear,
                TransferID::Gamma18,
                TransferID::Gamma22,
                TransferID::Gamma24,
                TransferID::Gamma28,
                TransferID::Smpte240M,
                TransferID::Bt709Apple,
                TransferID::SmpteSt4281,
            ];
            for id in IDS_TO_CHECK {
                if self.check_transfer_fn(skia, id, fn_) {
                    return;
                }
            }
        }
        if self.transfer == TransferID::CustomHdr {
            for id in [TransferID::SrgbHdr, TransferID::LinearHdr] {
                if self.check_transfer_fn(skia, id, fn_) {
                    return;
                }
            }
        }
        self.transfer_params = [fn_.a, fn_.b, fn_.c, fn_.d, fn_.e, fn_.f, fn_.g];
    }

    /// If `fn_` matches the named transfer function `id`, sets the transfer to
    /// `id` and returns true.
    fn check_transfer_fn(
        &mut self,
        skia: &impl ColorSpaceSkia,
        id: TransferID,
        fn_: &TransferFunction,
    ) -> bool {
        // The C++ compares with the function even when `id` gives none.
        let (id_fn, _) = static_transfer_function(skia, id);
        if !transfer_functions_equal_within_tolerance(fn_, &id_fn, 0.001) {
            return false;
        }
        self.transfer = id;
        true
    }
}

/// `PRINT_ENUM_CASE` names for `ToString` are in each enum's `name`. Numbers
/// are printed with `%.4`, as the C++ stream is set to fixed with four digits.
fn nonpositive_or(value: f32, fallback: f32) -> f32 {
    if value <= 0.0 {
        fallback
    } else {
        value
    }
}

/// The bytes of the floats, as the C++ byte spans compare them. Floats are
/// little endian, as on the systems this crate builds for.
fn bytes_of(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// `TransferParamCount`: how many of the transfer parameters are used.
fn transfer_param_count(transfer: TransferID) -> usize {
    match transfer {
        TransferID::Custom | TransferID::CustomHdr => 7,
        TransferID::Pq => 1,
        TransferID::Hlg => 3,
        _ => 0,
    }
}

/// `PrimaryIdContainsSRGB`: true if the gamut of `id` contains sRGB.
fn primary_id_contains_srgb(id: PrimaryID) -> bool {
    matches!(
        id,
        PrimaryID::Bt709
            | PrimaryID::Bt2020
            | PrimaryID::SmpteSt4281
            | PrimaryID::SmpteRp4312
            | PrimaryID::P3
            | PrimaryID::XyzD50
            | PrimaryID::AdobeRgb
            | PrimaryID::WideGamutColorSpin
    )
}

/// `MatricesEqualWithinTolerance`.
fn matrices_equal_within_tolerance(lhs: &Matrix3x3, rhs: &Matrix3x3, tol: f32) -> bool {
    lhs.0
        .iter()
        .flatten()
        .zip(rhs.0.iter().flatten())
        .all(|(l, r)| (l - r).abs() <= tol)
}

/// `TransferFunctionsEqualWithinTolerance`. Only fields a to g are compared.
fn transfer_functions_equal_within_tolerance(
    lhs: &TransferFunction,
    rhs: &TransferFunction,
    tol: f32,
) -> bool {
    (lhs.a - rhs.a).abs() <= tol
        && (lhs.b - rhs.b).abs() <= tol
        && (lhs.c - rhs.c).abs() <= tol
        && (lhs.d - rhs.d).abs() <= tol
        && (lhs.e - rhs.e).abs() <= tol
        && (lhs.f - rhs.f).abs() <= tol
        && (lhs.g - rhs.g).abs() <= tol
}

/// `GetTransferFunction(TransferID, fn)`: the named function. It returns the
/// function that the C++ code writes, which is `{g = 1, a = 1}` when the ID
/// has none, and `false` in that case.
fn static_transfer_function(
    skia: &impl ColorSpaceSkia,
    transfer: TransferID,
) -> (TransferFunction, bool) {
    let default = LINEAR_TRANSFER;
    let mut fn_ = default;
    let found = match transfer {
        TransferID::Linear | TransferID::LinearHdr => {
            fn_ = LINEAR_TRANSFER;
            true
        }
        TransferID::Gamma18 => {
            fn_.g = 1.801;
            true
        }
        TransferID::Gamma22 => {
            fn_ = skia.named_transfer_fn(NamedTransferFn::Rec470SystemM);
            true
        }
        TransferID::Gamma24 => {
            fn_.g = 2.4;
            true
        }
        TransferID::Gamma28 => {
            fn_ = skia.named_transfer_fn(NamedTransferFn::Rec470SystemBG);
            true
        }
        TransferID::Smpte240M => {
            fn_ = skia.named_transfer_fn(NamedTransferFn::SmpteSt240);
            true
        }
        TransferID::Bt709
        | TransferID::Smpte170M
        | TransferID::Bt2020Ten
        | TransferID::Bt2020Twelve
        | TransferID::Srgb
        | TransferID::SrgbHdr => {
            fn_ = skia.named_transfer_fn(NamedTransferFn::Srgb);
            true
        }
        TransferID::Bt709Apple => {
            // `SkNamedTransferFnExt::kRec709Apple` is `{1.961f, 1.}`.
            fn_ = TransferFunction {
                g: 1.961,
                a: 1.0,
                b: 0.0,
                c: 0.0,
                d: 0.0,
                e: 0.0,
                f: 0.0,
            };
            true
        }
        TransferID::SmpteSt4281 => {
            fn_ = skia.named_transfer_fn(NamedTransferFn::SmpteSt4281);
            true
        }
        TransferID::Iec61966Part24
        | TransferID::Hlg
        | TransferID::Bt1361Ecg
        | TransferID::Log
        | TransferID::LogSqrt
        | TransferID::Pq
        | TransferID::Custom
        | TransferID::CustomHdr
        | TransferID::ScrgbLinear80Nits
        | TransferID::Invalid => false,
    };
    (fn_, found)
}

/// `CopyMatrixToArray`: the nine values of `matrix`, by rows.
pub fn copy_matrix_to_array(matrix: &Matrix3x3) -> [f32; 9] {
    let m = &matrix.0;
    [
        m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2],
    ]
}

/// `CopyArrayToMatrix`: the matrix whose rows are the nine values, in order.
pub fn copy_array_to_matrix(values: &[f32; 9]) -> Matrix3x3 {
    Matrix3x3([
        [values[0], values[1], values[2]],
        [values[3], values[4], values[5]],
        [values[6], values[7], values[8]],
    ])
}

/// `SkM44FromSkcmsMatrix3x3`: the 3x3 matrix in the top left of a 4x4 matrix.
/// The last column and the last row are 0, except for the last value, which is
/// 1.
pub fn sk_m44_from_skcms_matrix3x3(matrix: &Matrix3x3) -> M44 {
    let v = copy_matrix_to_array(matrix);
    M44([
        [v[0], v[1], v[2], 0.0],
        [v[3], v[4], v[5], 0.0],
        [v[6], v[7], v[8], 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

/// `SkcmsMatrix3x3FromSkM44`: the top left 3x3 matrix of `m`.
pub fn skcms_matrix3x3_from_sk_m44(m: &M44) -> Matrix3x3 {
    let r = &m.0;
    Matrix3x3([
        [r[0][0], r[0][1], r[0][2]],
        [r[1][0], r[1][1], r[1][2]],
        [r[2][0], r[2][1], r[2][2]],
    ])
}

/// `GetSDRWhiteLevelFromPQSkTransferFunction`: the SDR white level, in nits, of
/// a PQ transfer function. The C++ `DCHECK_EQ(fn.g, kPQ.g)` is not reproduced.
pub fn get_sdr_white_level_from_pq_sk_transfer_function(
    transfer: &TransferFunction,
    skia: &impl ColorSpaceSkia,
) -> f32 {
    let pq = skia.named_transfer_fn(NamedTransferFn::Pq);
    let ws_a = f64::from(transfer.a) / f64::from(pq.a);
    let w_a = ws_a.powf(f64::from(transfer.f));
    let sdr_white_level_a = 10000.0_f64 / w_a;
    sdr_white_level_a as f32
}

/// `GetPrimaryMatrix(PrimaryID, to_XYZD50)`, for the named primaries. The
/// custom and invalid IDs give the identity matrix. `None` if Skia cannot make
/// the matrix.
fn primary_matrix_of(skia: &impl ColorSpaceSkia, id: PrimaryID) -> Option<Matrix3x3> {
    let primaries = get_color_space_primaries(skia, id, None);
    if matches!(id, PrimaryID::Custom | PrimaryID::Invalid) {
        return Some(XYZ_IDENTITY);
    }
    skia.primaries_to_xyz_d50(&primaries)
}

/// `GetColorSpacePrimaries`: the chromaticities of `id`. With a custom matrix,
/// and the `Custom` ID, they come from the matrix, with a D65 white point.
fn get_color_space_primaries(
    skia: &impl ColorSpaceSkia,
    id: PrimaryID,
    custom_primary_matrix: Option<&Matrix3x3>,
) -> ColorSpacePrimaries {
    if let Some(matrix) = custom_primary_matrix {
        if id == PrimaryID::Custom {
            return get_d65_primaries_from_to_xyz_d50_matrix(skia, matrix);
        }
    }
    match id {
        PrimaryID::Custom | PrimaryID::Invalid => named::INVALID,
        PrimaryID::Bt709 => named::SRGB,
        PrimaryID::Bt470M => skia.named_primaries(NamedPrimaries::Rec470SystemM),
        PrimaryID::Bt470BG => skia.named_primaries(NamedPrimaries::Rec470SystemBG),
        PrimaryID::Smpte170M => skia.named_primaries(NamedPrimaries::Rec601),
        PrimaryID::Smpte240M => skia.named_primaries(NamedPrimaries::SmpteSt240),
        PrimaryID::AppleGenericRgb => named::APPLE_GENERIC_RGB,
        PrimaryID::WideGamutColorSpin => named::WIDE_GAMUT_COLOR_SPIN,
        PrimaryID::Film => skia.named_primaries(NamedPrimaries::GenericFilm),
        PrimaryID::Bt2020 => named::REC2020,
        PrimaryID::SmpteSt4281 => skia.named_primaries(NamedPrimaries::SmpteSt4281),
        PrimaryID::SmpteRp4312 => skia.named_primaries(NamedPrimaries::SmpteRp4312),
        PrimaryID::P3 => named::P3,
        PrimaryID::XyzD50 => named::XYZ_D50,
        PrimaryID::AdobeRgb => named::A98_RGB,
        PrimaryID::Ebu3213E => skia.named_primaries(NamedPrimaries::ItuTH273Value22),
    }
}

/// An identity 4x4 matrix.
fn identity_m44() -> M44 {
    M44([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

/// `SkM44::Scale(sx, sy, sz).postTranslate(tx, ty, tz)`. The scale is applied
/// first, so the translation is the last column.
fn scale_then_translate(sx: f32, sy: f32, sz: f32, tx: f32, ty: f32, tz: f32) -> M44 {
    M44([
        [sx, 0.0, 0.0, tx],
        [0.0, sy, 0.0, ty],
        [0.0, 0.0, sz, tz],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

impl PartialEq for ColorSpace {
    fn eq(&self, other: &Self) -> bool {
        self.equals(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_spaces_are_valid_and_named() {
        assert!(ColorSpace::create_srgb().is_valid());
        assert_eq!(ColorSpace::create_srgb().get_primary_id(), PrimaryID::Bt709);
        assert_eq!(
            ColorSpace::create_srgb().get_transfer_id(),
            TransferID::Srgb
        );
        assert!(!ColorSpace::default().is_valid());
    }

    #[test]
    fn content_usage_follows_wideness_and_hdr() {
        assert_eq!(
            ColorSpace::create_srgb().get_content_color_usage(),
            ContentColorUsage::Srgb
        );
        assert_eq!(
            ColorSpace::create_display_p3_d65().get_content_color_usage(),
            ContentColorUsage::WideColorGamut
        );
        assert_eq!(
            ColorSpace::create_hdr10().get_content_color_usage(),
            ContentColorUsage::Hdr
        );
    }

    #[test]
    fn hdr_and_tone_mapping_flags() {
        assert!(ColorSpace::create_hdr10().is_hdr());
        assert!(ColorSpace::create_hlg().is_tone_mapped_by_default());
        assert!(!ColorSpace::create_srgb().is_hdr());
        assert!(ColorSpace::create_scrgb_linear80_nits().is_affected_by_sdr_white_level());
        assert!(!ColorSpace::create_srgb_linear().is_affected_by_sdr_white_level());
        assert!(ColorSpace::create_extended_srgb().full_range_encoded_values());
    }

    #[test]
    fn with_compat_srgb_replaces_legacy_parts() {
        let rec601 = ColorSpace::create_rec601();
        let transfer = rec601.get_with_compat_srgb(CompatSRGB::Transfer);
        assert_eq!(transfer.get_primary_id(), PrimaryID::Smpte170M);
        assert_eq!(transfer.get_transfer_id(), TransferID::Srgb);
        let both = rec601.get_with_compat_srgb(CompatSRGB::PrimariesAndTransfer);
        assert_eq!(both.get_primary_id(), PrimaryID::Bt709);
        assert_eq!(both.get_transfer_id(), TransferID::Srgb);
        assert_eq!(both.get_matrix_id(), MatrixID::Smpte170M);
    }

    #[test]
    fn equality_and_order_use_the_ids() {
        let srgb = ColorSpace::create_srgb();
        assert!(srgb == ColorSpace::create_srgb());
        assert!(srgb != ColorSpace::create_display_p3_d65());
        assert!(srgb.less_than(&ColorSpace::create_display_p3_d65()));
        assert!(!ColorSpace::create_display_p3_d65().less_than(&srgb));
        assert_eq!(srgb.get_hash(), ColorSpace::create_srgb().get_hash());
    }

    #[test]
    fn the_matrix_of_a_full_range_color_space_is_the_identity() {
        let m = ColorSpace::create_srgb().get_range_adjust_matrix(8);
        assert_eq!(m, identity_m44());
    }

    #[test]
    fn yuv_color_space_depends_on_the_matrix_range_and_depth() {
        let rec709 = ColorSpace::create_rec709();
        assert_eq!(
            rec709.to_sk_yuv_color_space_default(),
            Some(SkYUVColorSpace::Rec709Limited)
        );
        let rgb = ColorSpace::create_srgb();
        assert_eq!(rgb.to_sk_yuv_color_space_default(), None);
        let hdr10 = ColorSpace::from_ids(
            PrimaryID::Bt2020,
            TransferID::Pq,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        );
        assert_eq!(
            hdr10.to_sk_yuv_color_space(10),
            Some(SkYUVColorSpace::Bt2020Bits10Limited)
        );
        assert_eq!(
            hdr10.to_sk_yuv_color_space(16),
            Some(SkYUVColorSpace::Bt2020Bits16Limited)
        );
    }

    #[test]
    fn transfer_matrix_has_the_chroma_centre_in_its_last_column() {
        // BT.2020 non-constant luminance, 8 bits: Cb and Cr sit at 128/255.
        let cs = ColorSpace::from_ids(
            PrimaryID::Bt2020,
            TransferID::Bt2020Ten,
            MatrixID::Bt2020Ncl,
            RangeID::Limited,
        );
        let m = cs.get_transfer_matrix(8);
        let expected = 128.0f32 / 255.0;
        assert!((m.0[1][3] - expected).abs() < 1e-6);
        assert!((m.0[2][3] - expected).abs() < 1e-6);
    }

    #[test]
    fn primary_id_names_match_the_c_names() {
        assert_eq!(PrimaryID::SmpteSt4281.name(), "SMPTEST428_1");
        assert_eq!(TransferID::ScrgbLinear80Nits.name(), "SCRGB_LINEAR_80_NITS");
        assert_eq!(MatrixID::Bt2020Ncl.name(), "BT2020_NCL");
        assert_eq!(RangeID::Derived.name(), "DERIVED");
    }

    #[test]
    fn blending_depends_on_the_transfer_function() {
        assert!(!ColorSpace::create_srgb_linear().is_suitable_for_blending());
        assert!(ColorSpace::create_xyz_d50().is_suitable_for_blending());
        assert!(!ColorSpace::create_hdr10().is_suitable_for_blending());
    }

    #[test]
    fn with_matrix_and_range_keeps_invalid_spaces() {
        let invalid = ColorSpace::default();
        let same = invalid.get_with_matrix_and_range(MatrixID::Rgb, RangeID::Full);
        assert_eq!(same.get_matrix_id(), MatrixID::Invalid);
        let changed =
            ColorSpace::create_srgb().get_with_matrix_and_range(MatrixID::Bt709, RangeID::Limited);
        assert_eq!(changed.get_matrix_id(), MatrixID::Bt709);
        assert_eq!(changed.get_range_id(), RangeID::Limited);
    }
}

/// The tests of `color_space_unittest.cc` that need no Skia call. Skia's
/// `SkM44::invert` and the product of `SkM44` and `SkV4` are written here for
/// the tests only.
#[cfg(test)]
mod unit_tests {
    use super::*;

    /// `SkM44::invert`, by Gauss-Jordan elimination in double precision.
    fn invert(m: &M44) -> Option<M44> {
        let mut a = [[0.0f64; 8]; 4];
        for (i, row) in m.0.iter().enumerate() {
            for (j, value) in row.iter().enumerate() {
                a[i][j] = f64::from(*value);
            }
            a[i][4 + i] = 1.0;
        }
        for col in 0..4 {
            let pivot = (col..4).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
            if a[pivot][col].abs() < 1e-12 {
                return None;
            }
            a.swap(col, pivot);
            let p = a[col][col];
            for value in &mut a[col] {
                *value /= p;
            }
            for row in 0..4 {
                if row != col {
                    let factor = a[row][col];
                    let pivot_row = a[col];
                    for (value, pivot_value) in a[row].iter_mut().zip(pivot_row) {
                        *value -= factor * pivot_value;
                    }
                }
            }
        }
        let mut out = [[0.0f32; 4]; 4];
        for (i, row) in out.iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value = a[i][4 + j] as f32;
            }
        }
        Some(M44(out))
    }

    /// `SkM44 * SkV4`.
    fn apply(m: &M44, v: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for (i, row) in m.0.iter().enumerate() {
            out[i] = row.iter().zip(v).map(|(a, b)| a * b).sum();
        }
        out
    }

    /// `SkM44 * SkM44`.
    fn multiply(a: &M44, b: &M44) -> M44 {
        let mut out = [[0.0f32; 4]; 4];
        for (i, row) in out.iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value = (0..4).map(|k| a.0[i][k] * b.0[k][j]).sum();
            }
        }
        M44(out)
    }

    /// The largest difference between the components.
    fn diff(a: [f32; 4], b: [f32; 4]) -> f32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn rgb_to_yuv() {
        const EPSILON: f32 = 1.0e-3;
        let test_rgbs = [
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
        ];
        let color_spaces = [
            ColorSpace::create_rec601(),
            ColorSpace::create_rec709(),
            ColorSpace::create_jpeg(),
            ColorSpace::create_xyz_d50(),
        ];
        let expected_yuvs = [
            [
                [0.3195, 0.3537, 0.9412, 1.0000],
                [0.5669, 0.2110, 0.1342, 1.0000],
                [0.1607, 0.9412, 0.4305, 1.0000],
            ],
            [
                [0.2453, 0.4013, 0.9412, 1.0000],
                [0.6770, 0.1634, 0.1030, 1.0000],
                [0.1248, 0.9412, 0.4617, 1.0000],
            ],
            [
                [0.2990, 0.3332, 1.0020, 1.0000],
                [0.5870, 0.1707, 0.0833, 1.0000],
                [0.1140, 1.0020, 0.4206, 1.0000],
            ],
            [
                [1.0000, 0.0000, 0.0000, 1.0000],
                [0.0000, 1.0000, 0.0000, 1.0000],
                [0.0000, 0.0000, 1.0000, 1.0000],
            ],
        ];
        for (i, color_space) in color_spaces.iter().enumerate() {
            let transfer = color_space.get_transfer_matrix(8);
            let range_adjust = color_space.get_range_adjust_matrix(8);
            let range_adjust_inv = invert(&range_adjust).expect("the range matrix inverts");
            for (j, rgb) in test_rgbs.iter().enumerate() {
                let yuv = apply(&multiply(&range_adjust_inv, &transfer), *rgb);
                assert!(diff(yuv, expected_yuvs[i][j]) < EPSILON, "{i} {j}: {yuv:?}");
            }
        }
    }

    #[test]
    fn yuv_transforms_use_bit_depth_aware_chroma_center() {
        let bit_depths = [8, 10, 12, 16];
        let matrix_ids = [MatrixID::Bt2020Ncl, MatrixID::YDzDx, MatrixID::YCoCg];
        for matrix_id in matrix_ids {
            let color_space = ColorSpace::from_ids(
                PrimaryID::Bt2020,
                TransferID::Bt2020Ten,
                matrix_id,
                RangeID::Limited,
            );
            for bit_depth in bit_depths {
                let expected = (1i32 << (bit_depth - 1)) as f32 / ((1i32 << bit_depth) - 1) as f32;
                let transfer = color_space.get_transfer_matrix(bit_depth);
                assert!((transfer.0[1][3] - expected).abs() <= 4.0 * f32::EPSILON * expected);
                assert!((transfer.0[2][3] - expected).abs() <= 4.0 * f32::EPSILON * expected);
                if matrix_id != MatrixID::YCoCg {
                    let neutral = [0.0, expected, expected, 1.0];
                    let adjusted = apply(&color_space.get_range_adjust_matrix(bit_depth), neutral);
                    assert!((adjusted[1] - expected).abs() < 1.0e-6, "{adjusted:?}");
                    assert!((adjusted[2] - expected).abs() < 1.0e-6, "{adjusted:?}");
                }
            }
        }
    }

    #[test]
    fn range_adjust() {
        const EPSILON: f32 = 1.0e-3;
        let test_yuvs = [[1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]];
        let bit_depths = [8, 10, 12];
        let color_spaces = [
            ColorSpace::create_rec601(),
            ColorSpace::create_jpeg(),
            ColorSpace::from_ids(
                PrimaryID::Invalid,
                TransferID::Invalid,
                MatrixID::YCoCg,
                RangeID::Limited,
            ),
        ];
        let expected_yuvs = [
            [
                [
                    [235.0 / 255.0, 239.5608 / 255.0, 239.5608 / 255.0, 1.0],
                    [16.0 / 255.0, 15.5608 / 255.0, 15.5608 / 255.0, 1.0],
                ],
                [
                    [940.0 / 1023.0, 959.5621 / 1023.0, 959.5621 / 1023.0, 1.0],
                    [64.0 / 1023.0, 63.5621 / 1023.0, 63.5621 / 1023.0, 1.0],
                ],
                [
                    [3760.0 / 4095.0, 3839.5624 / 4095.0, 3839.5624 / 4095.0, 1.0],
                    [256.0 / 4095.0, 255.5624 / 4095.0, 255.5624 / 4095.0, 1.0],
                ],
            ],
            [
                [[1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]],
                [[1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]],
                [[1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]],
            ],
            [
                [
                    [235.0 / 255.0, 235.0 / 255.0, 235.0 / 255.0, 1.0],
                    [16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0, 1.0],
                ],
                [
                    [940.0 / 1023.0, 940.0 / 1023.0, 940.0 / 1023.0, 1.0],
                    [64.0 / 1023.0, 64.0 / 1023.0, 64.0 / 1023.0, 1.0],
                ],
                [
                    [3760.0 / 4095.0, 3760.0 / 4095.0, 3760.0 / 4095.0, 1.0],
                    [256.0 / 4095.0, 256.0 / 4095.0, 256.0 / 4095.0, 1.0],
                ],
            ],
        ];
        for (i, color_space) in color_spaces.iter().enumerate() {
            for (j, bit_depth) in bit_depths.iter().enumerate() {
                let range_adjust = color_space.get_range_adjust_matrix(*bit_depth);
                let range_adjust_inv = invert(&range_adjust).expect("the range matrix inverts");
                for (k, yuv) in test_yuvs.iter().enumerate() {
                    let result = apply(&range_adjust_inv, *yuv);
                    assert!(
                        diff(result, expected_yuvs[i][j][k]) < EPSILON,
                        "{i} {j} {k}"
                    );
                }
            }
        }
    }

    #[test]
    fn blending() {
        let mut display_color_space = ColorSpace::create_srgb_linear();
        assert!(!display_color_space.is_suitable_for_blending());
        display_color_space = ColorSpace::create_xyz_d50();
        assert!(display_color_space.is_suitable_for_blending());
    }

    /// `ColorSpace.MixedInvalid`.
    #[test]
    fn mixed_invalid() {
        let mut color_space = ColorSpace::default();
        color_space = color_space.get_with_matrix_and_range(MatrixID::Invalid, RangeID::Invalid);
        assert!(!color_space.is_valid());
        color_space = color_space.get_with_matrix_and_range(MatrixID::Smpte170M, RangeID::Limited);
        assert!(!color_space.is_valid());
    }

    /// `ColorSpace.MixedSRGBWithRec601`.
    #[test]
    fn mixed_srgb_with_rec601() {
        let expected_color_space = ColorSpace::from_ids(
            PrimaryID::Bt709,
            TransferID::Srgb,
            MatrixID::Smpte170M,
            RangeID::Limited,
        );
        let mut color_space = ColorSpace::create_srgb();
        color_space = color_space.get_with_matrix_and_range(MatrixID::Smpte170M, RangeID::Limited);
        assert!(expected_color_space.is_valid());
        assert_eq!(color_space, expected_color_space);
    }

    /// `ColorSpace.MixedHDR10WithRec709`.
    #[test]
    fn mixed_hdr10_with_rec709() {
        let expected_color_space = ColorSpace::from_ids(
            PrimaryID::Bt2020,
            TransferID::Pq,
            MatrixID::Bt709,
            RangeID::Limited,
        );
        let mut color_space = ColorSpace::create_hdr10();
        color_space = color_space.get_with_matrix_and_range(MatrixID::Bt709, RangeID::Limited);
        assert!(expected_color_space.is_valid());
        assert_eq!(color_space, expected_color_space);
    }

    /// `ColorSpace.GetsPrimariesTransferMatrixAndRange`.
    #[test]
    fn gets_primaries_transfer_matrix_and_range() {
        let color_space = ColorSpace::from_ids(
            PrimaryID::Bt709,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        );
        assert_eq!(color_space.get_primary_id(), PrimaryID::Bt709);
        assert_eq!(color_space.get_transfer_id(), TransferID::Bt709);
        assert_eq!(color_space.get_matrix_id(), MatrixID::Bt709);
        assert_eq!(color_space.get_range_id(), RangeID::Limited);
    }

    #[test]
    fn copy_between_matrix_and_array_keeps_the_row_order() {
        let matrix = Matrix3x3([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]);
        let values = copy_matrix_to_array(&matrix);
        assert_eq!(values, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        assert_eq!(copy_array_to_matrix(&values), matrix);
    }

    #[test]
    fn skia_m44_conversions_pad_with_an_identity_corner() {
        let matrix = Matrix3x3([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]);
        let m44 = sk_m44_from_skcms_matrix3x3(&matrix);
        assert_eq!(
            m44.0,
            [
                [1.0, 2.0, 3.0, 0.0],
                [4.0, 5.0, 6.0, 0.0],
                [7.0, 8.0, 9.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]
        );
        assert_eq!(skcms_matrix3x3_from_sk_m44(&m44), matrix);
    }
}
