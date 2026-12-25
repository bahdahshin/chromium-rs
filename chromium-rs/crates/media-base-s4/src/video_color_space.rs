// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_color_space.h` and `.cc`.
//!
//! `VideoColorSpace` is a color space as it is found in video streams. It is
//! stored as a `gfx::ColorSpace`, plus a flag for each of primaries, transfer
//! and matrix that says whether the stream left it unspecified.

use ui_gfx_s3::color_space::{
    ColorSpace, MatrixID as GfxMatrixID, PrimaryID as GfxPrimaryID, RangeID,
    TransferID as GfxTransferID,
};

/// The values of `VideoColorSpace::PrimaryID` (ISO 23001-8, table 2).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrimaryID {
    Invalid = 0,
    Bt709 = 1,
    Unspecified = 2,
    Bt470M = 4,
    Bt470BG = 5,
    Smpte170M = 6,
    Smpte240M = 7,
    Film = 8,
    Bt2020 = 9,
    SmpteSt4281 = 10,
    SmpteRp4312 = 11,
    /// SMPTE EG 432-1, the DCI-P3 primaries (`SMPTEST432_1` in C++).
    SmpteEg4321 = 12,
    Ebu3213E = 22,
}

impl PrimaryID {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Ebu3213E;
}

/// The values of `VideoColorSpace::TransferID` (ISO 23001-8, table 3).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TransferID {
    Invalid = 0,
    Bt709 = 1,
    Unspecified = 2,
    Gamma22 = 4,
    Gamma28 = 5,
    Smpte170M = 6,
    Smpte240M = 7,
    Linear = 8,
    Log = 9,
    LogSqrt = 10,
    Iec61966Part24 = 11,
    Bt1361Ecg = 12,
    Iec61966Part21 = 13,
    Bt2020Ten = 14,
    Bt2020Twelve = 15,
    /// SMPTE ST 2084, also known as PQ (`SMPTEST2084` in C++).
    Smpte2084 = 16,
    SmpteSt4281 = 17,
    /// Not yet standardized. Also known as hybrid-log gamma, HLG.
    AribStdB67 = 18,
}

impl TransferID {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AribStdB67;
}

/// The values of `VideoColorSpace::MatrixID` (ISO 23001-8, table 4).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatrixID {
    Rgb = 0,
    Bt709 = 1,
    Unspecified = 2,
    Fcc = 4,
    Bt470BG = 5,
    Smpte170M = 6,
    Smpte240M = 7,
    YCoCg = 8,
    Bt2020Ncl = 9,
    /// No longer supported (b/333906350). It is never produced by the
    /// conversions.
    Bt2020Cl = 10,
    YDzDx = 11,
    Invalid = 255,
}

impl MatrixID {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Invalid;
}

/// `VideoColorSpace::GetPrimaryID`: the value of `primary`, or `Invalid` if
/// it is not a valid primaries value.
pub fn get_primary_id(primary: i32) -> PrimaryID {
    match primary {
        2 => PrimaryID::Unspecified,
        1 => PrimaryID::Bt709,
        4 => PrimaryID::Bt470M,
        5 => PrimaryID::Bt470BG,
        6 => PrimaryID::Smpte170M,
        7 => PrimaryID::Smpte240M,
        8 => PrimaryID::Film,
        9 => PrimaryID::Bt2020,
        10 => PrimaryID::SmpteSt4281,
        11 => PrimaryID::SmpteRp4312,
        12 => PrimaryID::SmpteEg4321,
        22 => PrimaryID::Ebu3213E,
        _ => PrimaryID::Invalid,
    }
}

/// `VideoColorSpace::GetTransferID`: the value of `transfer`, or `Invalid` if
/// it is not a valid transfer value.
pub fn get_transfer_id(transfer: i32) -> TransferID {
    match transfer {
        1 => TransferID::Bt709,
        2 => TransferID::Unspecified,
        4 => TransferID::Gamma22,
        5 => TransferID::Gamma28,
        6 => TransferID::Smpte170M,
        7 => TransferID::Smpte240M,
        8 => TransferID::Linear,
        9 => TransferID::Log,
        10 => TransferID::LogSqrt,
        11 => TransferID::Iec61966Part24,
        12 => TransferID::Bt1361Ecg,
        13 => TransferID::Iec61966Part21,
        14 => TransferID::Bt2020Ten,
        15 => TransferID::Bt2020Twelve,
        16 => TransferID::Smpte2084,
        17 => TransferID::SmpteSt4281,
        18 => TransferID::AribStdB67,
        _ => TransferID::Invalid,
    }
}

/// `VideoColorSpace::GetMatrixID`: the value of `matrix`, or `Invalid` if it
/// is not a valid matrix value.
pub fn get_matrix_id(matrix: i32) -> MatrixID {
    match matrix {
        0 => MatrixID::Rgb,
        1 => MatrixID::Bt709,
        2 => MatrixID::Unspecified,
        4 => MatrixID::Fcc,
        5 => MatrixID::Bt470BG,
        6 => MatrixID::Smpte170M,
        7 => MatrixID::Smpte240M,
        8 => MatrixID::YCoCg,
        9 => MatrixID::Bt2020Ncl,
        11 => MatrixID::YDzDx,
        // BT2020_CL (10) is no longer supported, so it is invalid too.
        _ => MatrixID::Invalid,
    }
}

fn to_media_primary_id(primary_id: GfxPrimaryID) -> PrimaryID {
    match primary_id {
        GfxPrimaryID::Bt709 => PrimaryID::Bt709,
        GfxPrimaryID::Bt470M => PrimaryID::Bt470M,
        GfxPrimaryID::Bt470BG => PrimaryID::Bt470BG,
        GfxPrimaryID::Smpte170M => PrimaryID::Smpte170M,
        GfxPrimaryID::Smpte240M => PrimaryID::Smpte240M,
        GfxPrimaryID::Film => PrimaryID::Film,
        GfxPrimaryID::Bt2020 => PrimaryID::Bt2020,
        GfxPrimaryID::SmpteSt4281 => PrimaryID::SmpteSt4281,
        GfxPrimaryID::SmpteRp4312 => PrimaryID::SmpteRp4312,
        GfxPrimaryID::P3 => PrimaryID::SmpteEg4321,
        GfxPrimaryID::Ebu3213E => PrimaryID::Ebu3213E,
        _ => PrimaryID::Invalid,
    }
}

fn to_gfx_primary_id(primary_id: PrimaryID) -> GfxPrimaryID {
    match primary_id {
        PrimaryID::Bt709 => GfxPrimaryID::Bt709,
        PrimaryID::Bt470M => GfxPrimaryID::Bt470M,
        PrimaryID::Bt470BG => GfxPrimaryID::Bt470BG,
        PrimaryID::Smpte170M => GfxPrimaryID::Smpte170M,
        PrimaryID::Smpte240M => GfxPrimaryID::Smpte240M,
        PrimaryID::Film => GfxPrimaryID::Film,
        PrimaryID::Bt2020 => GfxPrimaryID::Bt2020,
        PrimaryID::SmpteSt4281 => GfxPrimaryID::SmpteSt4281,
        PrimaryID::SmpteRp4312 => GfxPrimaryID::SmpteRp4312,
        PrimaryID::SmpteEg4321 => GfxPrimaryID::P3,
        PrimaryID::Ebu3213E => GfxPrimaryID::Ebu3213E,
        PrimaryID::Invalid | PrimaryID::Unspecified => GfxPrimaryID::Invalid,
    }
}

fn to_media_transfer_id(transfer_id: GfxTransferID) -> TransferID {
    match transfer_id {
        GfxTransferID::Bt709 | GfxTransferID::Bt709Apple => TransferID::Bt709,
        GfxTransferID::Gamma22 => TransferID::Gamma22,
        GfxTransferID::Gamma28 => TransferID::Gamma28,
        GfxTransferID::Smpte170M => TransferID::Smpte170M,
        GfxTransferID::Smpte240M => TransferID::Smpte240M,
        GfxTransferID::Linear => TransferID::Linear,
        GfxTransferID::Log => TransferID::Log,
        GfxTransferID::LogSqrt => TransferID::LogSqrt,
        GfxTransferID::Iec61966Part24 => TransferID::Iec61966Part24,
        GfxTransferID::Bt1361Ecg => TransferID::Bt1361Ecg,
        GfxTransferID::Srgb => TransferID::Iec61966Part21,
        GfxTransferID::Bt2020Ten => TransferID::Bt2020Ten,
        GfxTransferID::Bt2020Twelve => TransferID::Bt2020Twelve,
        GfxTransferID::Pq => TransferID::Smpte2084,
        GfxTransferID::SmpteSt4281 => TransferID::SmpteSt4281,
        GfxTransferID::Hlg => TransferID::AribStdB67,
        _ => TransferID::Invalid,
    }
}

fn to_gfx_transfer_id(transfer_id: TransferID) -> GfxTransferID {
    match transfer_id {
        TransferID::Bt709 => GfxTransferID::Bt709,
        TransferID::Gamma22 => GfxTransferID::Gamma22,
        TransferID::Gamma28 => GfxTransferID::Gamma28,
        TransferID::Smpte170M => GfxTransferID::Smpte170M,
        TransferID::Smpte240M => GfxTransferID::Smpte240M,
        TransferID::Linear => GfxTransferID::Linear,
        TransferID::Log => GfxTransferID::Log,
        TransferID::LogSqrt => GfxTransferID::LogSqrt,
        TransferID::Iec61966Part24 => GfxTransferID::Iec61966Part24,
        TransferID::Bt1361Ecg => GfxTransferID::Bt1361Ecg,
        TransferID::Iec61966Part21 => GfxTransferID::Srgb,
        TransferID::Bt2020Ten => GfxTransferID::Bt2020Ten,
        TransferID::Bt2020Twelve => GfxTransferID::Bt2020Twelve,
        TransferID::Smpte2084 => GfxTransferID::Pq,
        TransferID::SmpteSt4281 => GfxTransferID::SmpteSt4281,
        TransferID::AribStdB67 => GfxTransferID::Hlg,
        TransferID::Invalid | TransferID::Unspecified => GfxTransferID::Invalid,
    }
}

fn to_media_matrix_id(matrix_id: GfxMatrixID) -> MatrixID {
    match matrix_id {
        GfxMatrixID::Rgb => MatrixID::Rgb,
        GfxMatrixID::Bt709 => MatrixID::Bt709,
        GfxMatrixID::Fcc => MatrixID::Fcc,
        GfxMatrixID::Bt470BG => MatrixID::Bt470BG,
        GfxMatrixID::Smpte170M => MatrixID::Smpte170M,
        GfxMatrixID::Smpte240M => MatrixID::Smpte240M,
        GfxMatrixID::YCoCg => MatrixID::YCoCg,
        GfxMatrixID::Bt2020Ncl => MatrixID::Bt2020Ncl,
        GfxMatrixID::YDzDx => MatrixID::YDzDx,
        // gfx::ColorSpace uses GBR for the identity matrix (no color
        // transform). VideoColorSpace calls this RGB. They represent the
        // same thing.
        GfxMatrixID::Gbr => MatrixID::Rgb,
        _ => MatrixID::Invalid,
    }
}

fn to_gfx_matrix_id(matrix_id: MatrixID) -> GfxMatrixID {
    match matrix_id {
        MatrixID::Rgb => GfxMatrixID::Gbr,
        MatrixID::Bt709 => GfxMatrixID::Bt709,
        MatrixID::Fcc => GfxMatrixID::Fcc,
        MatrixID::Bt470BG => GfxMatrixID::Bt470BG,
        MatrixID::Smpte170M => GfxMatrixID::Smpte170M,
        MatrixID::Smpte240M => GfxMatrixID::Smpte240M,
        MatrixID::YCoCg => GfxMatrixID::YCoCg,
        MatrixID::Bt2020Ncl => GfxMatrixID::Bt2020Ncl,
        MatrixID::YDzDx => GfxMatrixID::YDzDx,
        _ => GfxMatrixID::Invalid,
    }
}

/// `VideoColorSpace`: a color space of a video stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoColorSpace {
    color_space: ColorSpace,
    primaries_unspecified: bool,
    transfer_unspecified: bool,
    matrix_unspecified: bool,
}

impl Default for VideoColorSpace {
    /// The C++ default constructor: an invalid `gfx::ColorSpace`, and every
    /// field unspecified.
    fn default() -> Self {
        Self {
            color_space: ColorSpace::default(),
            primaries_unspecified: true,
            transfer_unspecified: true,
            matrix_unspecified: true,
        }
    }
}

impl VideoColorSpace {
    /// Makes a color space from enum values. The C++ constructor that takes
    /// `PrimaryID`, `TransferID` and `MatrixID`.
    pub fn new(
        primaries: PrimaryID,
        transfer: TransferID,
        matrix: MatrixID,
        range: RangeID,
    ) -> Self {
        Self {
            color_space: ColorSpace::from_ids(
                to_gfx_primary_id(primaries),
                to_gfx_transfer_id(transfer),
                to_gfx_matrix_id(matrix),
                range,
            ),
            primaries_unspecified: primaries == PrimaryID::Unspecified,
            transfer_unspecified: transfer == TransferID::Unspecified,
            matrix_unspecified: matrix == MatrixID::Unspecified,
        }
    }

    /// Makes a color space from the numbers of the stream. The C++ constructor
    /// that takes `int`. Numbers that are not valid become `Invalid`.
    pub fn from_ints(primaries: i32, transfer: i32, matrix: i32, range: RangeID) -> Self {
        Self::new(
            get_primary_id(primaries),
            get_transfer_id(transfer),
            get_matrix_id(matrix),
            range,
        )
    }

    /// The private C++ constructor from a `gfx::ColorSpace` and the flags.
    fn from_parts(
        color_space: ColorSpace,
        primaries_unspecified: bool,
        transfer_unspecified: bool,
        matrix_unspecified: bool,
    ) -> Self {
        Self {
            color_space,
            primaries_unspecified,
            transfer_unspecified,
            matrix_unspecified,
        }
    }

    /// Returns true if all of the fields have a value other than INVALID or
    /// UNSPECIFIED.
    pub fn is_specified(&self) -> bool {
        !self.primaries_unspecified
            && !self.transfer_unspecified
            && !self.matrix_unspecified
            && self.color_space.is_valid()
    }

    /// Returns true if the transfer function is HDR (PQ or HLG).
    pub fn is_hdr(&self) -> bool {
        if self.transfer_unspecified {
            return false;
        }
        self.color_space.is_hdr()
    }

    /// Returns `primary` as a `PrimaryID`. `Invalid` if it is not valid.
    /// (C++ `GetPrimaryID`.)
    pub fn get_primary_id(primary: i32) -> PrimaryID {
        get_primary_id(primary)
    }

    /// Returns `transfer` as a `TransferID`. (C++ `GetTransferID`.)
    pub fn get_transfer_id(transfer: i32) -> TransferID {
        get_transfer_id(transfer)
    }

    /// Returns `matrix` as a `MatrixID`. (C++ `GetMatrixID`.)
    pub fn get_matrix_id(matrix: i32) -> MatrixID {
        get_matrix_id(matrix)
    }

    /// BT.709 primaries, transfer and matrix, with limited range.
    pub fn rec709() -> Self {
        Self::new(
            PrimaryID::Bt709,
            TransferID::Bt709,
            MatrixID::Bt709,
            RangeID::Limited,
        )
    }

    /// SMPTE 170M primaries, transfer and matrix, with limited range.
    pub fn rec601() -> Self {
        Self::new(
            PrimaryID::Smpte170M,
            TransferID::Smpte170M,
            MatrixID::Smpte170M,
            RangeID::Limited,
        )
    }

    /// The JPEG color space.
    pub fn jpeg() -> Self {
        // The C++ code does not say which primaries and transfer function were
        // intended here.
        Self::new(
            PrimaryID::Bt709,
            TransferID::Iec61966Part21,
            MatrixID::Smpte170M,
            RangeID::Full,
        )
    }

    /// Returns the `gfx::ColorSpace` of this color space, as it is.
    pub fn to_gfx_color_space(&self) -> ColorSpace {
        self.color_space
    }

    /// Similar to `to_gfx_color_space`, but attempts to guess a
    /// `gfx::ColorSpace` from a fully or partially specified `VideoColorSpace`.
    /// E.g., a completely invalid `VideoColorSpace` returns a BT.709
    /// `gfx::ColorSpace`.
    pub fn guess_gfx_color_space(&self) -> ColorSpace {
        let mut primary_id = to_gfx_primary_id(self.primaries());
        let mut transfer_id = to_gfx_transfer_id(self.transfer());
        let mut matrix_id = to_gfx_matrix_id(self.matrix());
        let mut range_id = self.range();

        // Bitfield, note that guesses with higher values take precedence over
        // guesses with lower values.
        const GUESS_BT709: u32 = 1 << 5;
        const GUESS_BT2020: u32 = 1 << 4;
        const GUESS_BT470M: u32 = 1 << 3;
        const GUESS_BT470BG: u32 = 1 << 2;
        const GUESS_SMPTE170M: u32 = 1 << 1;
        const GUESS_SMPTE240M: u32 = 1;

        let mut guess: u32 = 0;

        match self.primaries() {
            PrimaryID::Bt709 => guess |= GUESS_BT709,
            PrimaryID::Bt470M => guess |= GUESS_BT470M,
            PrimaryID::Bt470BG => guess |= GUESS_BT470BG,
            PrimaryID::Smpte170M => guess |= GUESS_SMPTE170M,
            PrimaryID::Smpte240M => guess |= GUESS_SMPTE240M,
            PrimaryID::Bt2020 => guess |= GUESS_BT2020,
            PrimaryID::Film
            | PrimaryID::SmpteSt4281
            | PrimaryID::SmpteRp4312
            | PrimaryID::SmpteEg4321
            | PrimaryID::Ebu3213E
            | PrimaryID::Invalid
            | PrimaryID::Unspecified => {}
        }

        match self.transfer() {
            TransferID::Bt709 => guess |= GUESS_BT709,
            TransferID::Smpte170M => guess |= GUESS_SMPTE170M,
            TransferID::Smpte240M => guess |= GUESS_SMPTE240M,
            TransferID::Bt2020Ten
            | TransferID::Bt2020Twelve
            | TransferID::Smpte2084
            | TransferID::AribStdB67 => guess |= GUESS_BT2020,
            TransferID::Gamma22
            | TransferID::Gamma28
            | TransferID::Linear
            | TransferID::Log
            | TransferID::LogSqrt
            | TransferID::Iec61966Part24
            | TransferID::Bt1361Ecg
            | TransferID::Iec61966Part21
            | TransferID::SmpteSt4281
            | TransferID::Invalid
            | TransferID::Unspecified => {}
        }

        match self.matrix() {
            MatrixID::Bt709 => guess |= GUESS_BT709,
            MatrixID::Bt470BG => guess |= GUESS_BT470BG,
            MatrixID::Smpte170M => guess |= GUESS_SMPTE170M,
            MatrixID::Smpte240M => guess |= GUESS_SMPTE240M,
            MatrixID::Bt2020Ncl => guess |= GUESS_BT2020,
            MatrixID::Rgb
            | MatrixID::Fcc
            | MatrixID::YCoCg
            | MatrixID::YDzDx
            | MatrixID::Bt2020Cl
            | MatrixID::Invalid
            | MatrixID::Unspecified => {}
        }

        // Isolates the highest precedence guess.
        while guess & guess.wrapping_sub(1) != 0 {
            guess &= guess.wrapping_sub(1);
        }
        if guess == 0 {
            guess = GUESS_BT709;
        }

        // If no fields were specified at all, default the range to LIMITED so
        // the final guess falls through to a plain BT.709 limited-range color
        // space.
        if self.color_space == ColorSpace::default() {
            range_id = RangeID::Limited;
        }

        if primary_id == GfxPrimaryID::Invalid {
            match guess {
                GUESS_BT709 => primary_id = GfxPrimaryID::Bt709,
                GUESS_BT470M => primary_id = GfxPrimaryID::Bt470M,
                GUESS_BT470BG => primary_id = GfxPrimaryID::Bt470BG,
                GUESS_SMPTE170M => primary_id = GfxPrimaryID::Smpte170M,
                GUESS_SMPTE240M => primary_id = GfxPrimaryID::Smpte240M,
                GUESS_BT2020 => primary_id = GfxPrimaryID::Bt2020,
                _ => {}
            }
        }

        if transfer_id == GfxTransferID::Invalid {
            match guess {
                GUESS_BT709 => transfer_id = GfxTransferID::Bt709,
                GUESS_BT470M | GUESS_BT470BG | GUESS_SMPTE170M => {
                    transfer_id = GfxTransferID::Smpte170M
                }
                GUESS_SMPTE240M => transfer_id = GfxTransferID::Smpte240M,
                GUESS_BT2020 => transfer_id = GfxTransferID::Bt2020Ten,
                _ => {}
            }
        }

        if matrix_id == GfxMatrixID::Invalid {
            match guess {
                GUESS_BT709 => matrix_id = GfxMatrixID::Bt709,
                GUESS_BT470M | GUESS_BT470BG | GUESS_SMPTE170M => {
                    matrix_id = GfxMatrixID::Smpte170M
                }
                GUESS_SMPTE240M => matrix_id = GfxMatrixID::Smpte240M,
                GUESS_BT2020 => matrix_id = GfxMatrixID::Bt2020Ncl,
                _ => {}
            }
        }

        if range_id == RangeID::Invalid {
            let guessed_bt709 = primary_id == GfxPrimaryID::Bt709
                && transfer_id == GfxTransferID::Bt709
                && matrix_id == GfxMatrixID::Bt709;
            range_id = if guessed_bt709 {
                RangeID::Limited
            } else {
                RangeID::Derived
            };
        }

        ColorSpace::from_ids(primary_id, transfer_id, matrix_id, range_id)
    }

    /// Returns a text form like `{primary=1, transfer=1, matrix=1, range=1}`.
    pub fn to_string_form(&self) -> String {
        format!(
            "{{primary={}, transfer={}, matrix={}, range={}}}",
            self.primaries() as i32,
            self.transfer() as i32,
            self.matrix() as i32,
            self.range() as i32,
        )
    }

    /// Makes a color space from a `gfx::ColorSpace`. All fields are specified.
    pub fn from_gfx_color_space(color_space: &ColorSpace) -> Self {
        Self::from_parts(*color_space, false, false, false)
    }

    /// The primaries of this color space. `Unspecified` if the stream did not
    /// set them.
    pub fn primaries(&self) -> PrimaryID {
        if self.primaries_unspecified {
            return PrimaryID::Unspecified;
        }
        to_media_primary_id(self.color_space.get_primary_id())
    }

    /// The transfer function of this color space. `Unspecified` if the stream
    /// did not set it.
    pub fn transfer(&self) -> TransferID {
        if self.transfer_unspecified {
            return TransferID::Unspecified;
        }
        to_media_transfer_id(self.color_space.get_transfer_id())
    }

    /// The matrix of this color space. `Unspecified` if the stream did not set
    /// it.
    pub fn matrix(&self) -> MatrixID {
        if self.matrix_unspecified {
            return MatrixID::Unspecified;
        }
        to_media_matrix_id(self.color_space.get_matrix_id())
    }

    /// The range of this color space.
    pub fn range(&self) -> RangeID {
        self.color_space.get_range_id()
    }
}

// The tests are in `video_color_space_tests.rs`.
#[cfg(test)]
#[path = "video_color_space_tests.rs"]
mod tests;
