// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of libgav1 that the ported files name.
//!
//! libgav1 (`third_party/libgav1`) is not ported, so these are the enum values
//! and the metadata structs that `av1_builder` and `av1_picture` use, with the
//! values that libgav1 defines. The OBU parser and the decoder state are not
//! here. The values are the AV1 specification's, so the packed bits do not
//! depend on the library.

/// `libgav1::FrameType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameType {
    #[default]
    FrameKey = 0,
    FrameInter = 1,
    FrameIntraOnly = 2,
    FrameSwitch = 3,
}

/// `libgav1::ObuType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ObuType {
    SequenceHeader = 1,
    TemporalDelimiter = 2,
    FrameHeader = 3,
    TileGroup = 4,
    Metadata = 5,
    Frame = 6,
    RedundantFrameHeader = 7,
    TileList = 8,
    Padding = 15,
}

/// `libgav1::BitstreamProfile`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum BitstreamProfile {
    #[default]
    Profile0 = 0,
    Profile1 = 1,
    Profile2 = 2,
}

/// `libgav1::TxMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TxMode {
    #[default]
    Only4x4 = 0,
    Largest = 1,
    Select = 2,
}

/// `libgav1::InterpolationFilter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum InterpolationFilter {
    #[default]
    EightTap = 0,
    EightTapSmooth = 1,
    EightTapSharp = 2,
    Bilinear = 3,
    Switchable = 4,
}

/// `libgav1::LoopRestorationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum LoopRestorationType {
    #[default]
    None = 0,
    Wiener = 1,
    Sgrproj = 2,
    Switchable = 3,
}

/// `Libgav1ColorPrimary`, `Libgav1TransferCharacteristics`,
/// `Libgav1MatrixCoefficients`, `Libgav1ColorRange` and
/// `Libgav1ChromaSamplePosition`: the code points from the AV1 specification.
pub type Libgav1ColorPrimary = u8;
pub type Libgav1TransferCharacteristics = u8;
pub type Libgav1MatrixCoefficients = u8;
pub type Libgav1ColorRange = u8;
pub type Libgav1ChromaSamplePosition = u8;

pub const LIBGAV1_COLOR_PRIMARY_BT709: Libgav1ColorPrimary = 1;
pub const LIBGAV1_COLOR_PRIMARY_BT2020: Libgav1ColorPrimary = 9;
pub const LIBGAV1_TRANSFER_CHARACTERISTICS_BT709: Libgav1TransferCharacteristics = 1;
pub const LIBGAV1_TRANSFER_CHARACTERISTICS_SMPTE2084: Libgav1TransferCharacteristics = 16;
pub const LIBGAV1_MATRIX_COEFFICIENTS_BT709: Libgav1MatrixCoefficients = 1;
pub const LIBGAV1_MATRIX_COEFFICIENTS_BT2020_NCL: Libgav1MatrixCoefficients = 9;
pub const LIBGAV1_COLOR_RANGE_STUDIO: Libgav1ColorRange = 0;
pub const LIBGAV1_COLOR_RANGE_FULL: Libgav1ColorRange = 1;
pub const LIBGAV1_CHROMA_SAMPLE_POSITION_UNKNOWN: Libgav1ChromaSamplePosition = 0;
pub const LIBGAV1_CHROMA_SAMPLE_POSITION_COLOCATED: Libgav1ChromaSamplePosition = 2;

/// `kMaxSegments` and `kSegmentFeatureMax`.
pub const MAX_SEGMENTS: usize = 8;
pub const SEGMENT_FEATURE_MAX: usize = 8;
/// `kSegmentFeatureQuantizer`.
pub const SEGMENT_FEATURE_QUANTIZER: usize = 0;

/// `kMetadataTypeHdrContentLightLevel` and
/// `kMetadataTypeHdrMasteringDisplayColorVolume`.
pub const METADATA_TYPE_HDR_CONTENT_LIGHT_LEVEL: u32 = 1;
pub const METADATA_TYPE_HDR_MASTERING_DISPLAY_COLOR_VOLUME: u32 = 2;

/// `Libgav1ObuMetadataHdrCll`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Libgav1ObuMetadataHdrCll {
    pub max_cll: u16,
    pub max_fall: u16,
}

/// `Libgav1ObuMetadataHdrMdcv`. The chromaticities are in R, G, B order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Libgav1ObuMetadataHdrMdcv {
    pub primary_chromaticity_x: [u16; 3],
    pub primary_chromaticity_y: [u16; 3],
    pub white_point_chromaticity_x: u16,
    pub white_point_chromaticity_y: u16,
    pub luminance_max: u32,
    pub luminance_min: u32,
}
