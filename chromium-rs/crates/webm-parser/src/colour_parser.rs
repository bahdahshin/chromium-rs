// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for the WebM Colour element and its MasteringMetadata child.
//!
//! Ported from media/formats/webm/webm_colour_parser.{h,cc}, but only the
//! element parsing. The result is kept as raw element values. The C++
//! conversion into VideoColorSpace and gfx::HDRMetadata is not ported.

use crate::constants::{
    ID_BITS_PER_CHANNEL, ID_CB_SUBSAMPLING_HORZ, ID_CB_SUBSAMPLING_VERT, ID_CHROMA_SITING_HORZ,
    ID_CHROMA_SITING_VERT, ID_CHROMA_SUBSAMPLING_HORZ, ID_CHROMA_SUBSAMPLING_VERT,
    ID_COLOR_VOLUME_METADATA, ID_LUMINANCE_MAX, ID_LUMINANCE_MIN, ID_MATRIX_COEFFICIENTS,
    ID_MAX_CLL, ID_MAX_FALL, ID_PRIMARIES, ID_PRIMARY_B_CHROMATICITY_X,
    ID_PRIMARY_B_CHROMATICITY_Y, ID_PRIMARY_G_CHROMATICITY_X, ID_PRIMARY_G_CHROMATICITY_Y,
    ID_PRIMARY_R_CHROMATICITY_X, ID_PRIMARY_R_CHROMATICITY_Y, ID_RANGE,
    ID_TRANSFER_CHARACTERISTICS, ID_WHITE_POINT_CHROMATICITY_X, ID_WHITE_POINT_CHROMATICITY_Y,
};
use crate::parser::WebMParserClient;

/// Raw values of the MasteringMetadata child of a Colour element. `None`
/// means the element was not present.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ColorVolumeMetadata {
    pub primary_r_x: Option<f64>,
    pub primary_r_y: Option<f64>,
    pub primary_g_x: Option<f64>,
    pub primary_g_y: Option<f64>,
    pub primary_b_x: Option<f64>,
    pub primary_b_y: Option<f64>,
    pub white_point_x: Option<f64>,
    pub white_point_y: Option<f64>,
    pub luminance_max: Option<f64>,
    pub luminance_min: Option<f64>,
}

/// Parser for the MasteringMetadata child of a Colour element.
#[derive(Debug, Default)]
pub struct WebMColorVolumeMetadataParser {
    metadata: ColorVolumeMetadata,
}

impl WebMColorVolumeMetadataParser {
    /// Returns the values read so far.
    pub fn metadata(&self) -> &ColorVolumeMetadata {
        &self.metadata
    }
}

impl WebMParserClient for WebMColorVolumeMetadataParser {
    fn on_float(&mut self, id: u32, value: f64) -> bool {
        let slot = match id {
            ID_PRIMARY_R_CHROMATICITY_X => &mut self.metadata.primary_r_x,
            ID_PRIMARY_R_CHROMATICITY_Y => &mut self.metadata.primary_r_y,
            ID_PRIMARY_G_CHROMATICITY_X => &mut self.metadata.primary_g_x,
            ID_PRIMARY_G_CHROMATICITY_Y => &mut self.metadata.primary_g_y,
            ID_PRIMARY_B_CHROMATICITY_X => &mut self.metadata.primary_b_x,
            ID_PRIMARY_B_CHROMATICITY_Y => &mut self.metadata.primary_b_y,
            ID_WHITE_POINT_CHROMATICITY_X => &mut self.metadata.white_point_x,
            ID_WHITE_POINT_CHROMATICITY_Y => &mut self.metadata.white_point_y,
            ID_LUMINANCE_MAX => &mut self.metadata.luminance_max,
            ID_LUMINANCE_MIN => &mut self.metadata.luminance_min,
            _ => return false,
        };
        *slot = Some(value);
        true
    }
}

/// Integer values of a Colour element. `None` means the element was not
/// present.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ColourValues {
    pub matrix_coefficients: Option<i64>,
    pub bits_per_channel: Option<i64>,
    pub chroma_subsampling_horz: Option<i64>,
    pub chroma_subsampling_vert: Option<i64>,
    pub cb_subsampling_horz: Option<i64>,
    pub cb_subsampling_vert: Option<i64>,
    pub chroma_siting_horz: Option<i64>,
    pub chroma_siting_vert: Option<i64>,
    pub range: Option<i64>,
    pub transfer_characteristics: Option<i64>,
    pub primaries: Option<i64>,
    pub max_content_light_level: Option<i64>,
    pub max_frame_average_light_level: Option<i64>,
}

/// Parser for the WebM Colour element.
#[derive(Debug, Default)]
pub struct WebMColourParser {
    values: ColourValues,
    color_volume_metadata: WebMColorVolumeMetadataParser,
    color_volume_metadata_parsed: bool,
}

impl WebMColourParser {
    /// Creates a parser with no values set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the integer values. The MasteringMetadata values are kept, as in
    /// the C++ `Reset`.
    pub fn reset(&mut self) {
        self.values = ColourValues::default();
    }

    /// Returns the integer values read so far.
    pub fn values(&self) -> &ColourValues {
        &self.values
    }

    /// Returns the MasteringMetadata values if that child was parsed.
    pub fn color_volume_metadata(&self) -> Option<&ColorVolumeMetadata> {
        if self.color_volume_metadata_parsed {
            Some(self.color_volume_metadata.metadata())
        } else {
            None
        }
    }
}

impl WebMParserClient for WebMColourParser {
    fn on_list_start(&mut self, id: u32) -> bool {
        if id == ID_COLOR_VOLUME_METADATA {
            self.color_volume_metadata_parsed = false;
        }
        true
    }

    fn list_client(&mut self, id: u32) -> Option<&mut dyn WebMParserClient> {
        if id == ID_COLOR_VOLUME_METADATA {
            Some(&mut self.color_volume_metadata)
        } else {
            None
        }
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        if id == ID_COLOR_VOLUME_METADATA {
            self.color_volume_metadata_parsed = true;
        }
        true
    }

    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        let slot = match id {
            ID_MATRIX_COEFFICIENTS => &mut self.values.matrix_coefficients,
            ID_BITS_PER_CHANNEL => &mut self.values.bits_per_channel,
            ID_CHROMA_SUBSAMPLING_HORZ => &mut self.values.chroma_subsampling_horz,
            ID_CHROMA_SUBSAMPLING_VERT => &mut self.values.chroma_subsampling_vert,
            ID_CB_SUBSAMPLING_HORZ => &mut self.values.cb_subsampling_horz,
            ID_CB_SUBSAMPLING_VERT => &mut self.values.cb_subsampling_vert,
            ID_CHROMA_SITING_HORZ => &mut self.values.chroma_siting_horz,
            ID_CHROMA_SITING_VERT => &mut self.values.chroma_siting_vert,
            ID_RANGE => &mut self.values.range,
            ID_TRANSFER_CHARACTERISTICS => &mut self.values.transfer_characteristics,
            ID_PRIMARIES => &mut self.values.primaries,
            ID_MAX_CLL => &mut self.values.max_content_light_level,
            ID_MAX_FALL => &mut self.values.max_frame_average_light_level,
            _ => return true,
        };
        if slot.is_some() {
            return false;
        }
        *slot = Some(value);
        true
    }
}
