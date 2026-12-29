// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_colour_parser.{h,cc}`.
//!
//! Differences from the C++:
//! - The C++ `OnListStart` returns the client that receives the children of
//!   the list. Here `on_list_start` accepts the list and
//!   [`WebMParserClient::list_client`] returns that client.
//! - The C++ `DVLOG`/`LOG(ERROR)` messages are not ported.
//! - The C++ `DCHECK(dst)` is not needed: every id that reaches the `dst`
//!   selection is matched.
//! - The `mkvmuxer::Colour` range values are the constants of libwebm's
//!   `mkvmuxer.h`, written as the `RANGE_*` constants of this module.

use chromium_mojom::skia::public::mojom::hdr_metadata::{
    SkHdrContentLightLevelInformation, SkHdrMasteringDisplayColorVolume,
};
use media_base_s4::video_color_space::VideoColorSpace;
use ui_gfx_s3::color_space::RangeID;
use ui_gfx_s5::hdr_metadata::HdrMetadata;
use webm_parser::constants::{
    ID_BITS_PER_CHANNEL, ID_CB_SUBSAMPLING_HORZ, ID_CB_SUBSAMPLING_VERT, ID_CHROMA_SITING_HORZ,
    ID_CHROMA_SITING_VERT, ID_CHROMA_SUBSAMPLING_HORZ, ID_CHROMA_SUBSAMPLING_VERT,
    ID_COLOR_VOLUME_METADATA, ID_LUMINANCE_MAX, ID_LUMINANCE_MIN, ID_MATRIX_COEFFICIENTS,
    ID_MAX_CLL, ID_MAX_FALL, ID_PRIMARIES, ID_PRIMARY_B_CHROMATICITY_X,
    ID_PRIMARY_B_CHROMATICITY_Y, ID_PRIMARY_G_CHROMATICITY_X, ID_PRIMARY_G_CHROMATICITY_Y,
    ID_PRIMARY_R_CHROMATICITY_X, ID_PRIMARY_R_CHROMATICITY_Y, ID_RANGE,
    ID_TRANSFER_CHARACTERISTICS, ID_WHITE_POINT_CHROMATICITY_X, ID_WHITE_POINT_CHROMATICITY_Y,
};
use webm_parser::parser::WebMParserClient;

/// `mkvmuxer::Colour::kUnspecifiedCr`.
const RANGE_UNSPECIFIED_CR: i64 = 0;
/// `mkvmuxer::Colour::kBroadcastRange`.
const RANGE_BROADCAST_RANGE: i64 = 1;
/// `mkvmuxer::Colour::kFullRange`.
const RANGE_FULL_RANGE: i64 = 2;
/// `mkvmuxer::Colour::kMcTcDefined`.
const RANGE_MC_TC_DEFINED: i64 = 3;

/// `WebMColorMetadata`: the colour information of a WebM video track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebMColorMetadata {
    pub bits_per_channel: u32,
    pub chroma_subsampling_horz: u32,
    pub chroma_subsampling_vert: u32,
    pub cb_subsampling_horz: u32,
    pub cb_subsampling_vert: u32,
    pub chroma_siting_horz: u32,
    pub chroma_siting_vert: u32,
    pub color_space: VideoColorSpace,
    pub hdr_metadata: HdrMetadata,
}

/// `WebMColorVolumeMetadataParser`: reads the mastering display colour volume.
#[derive(Debug, Default)]
pub struct WebMColorVolumeMetadataParser {
    mdcv: SkHdrMasteringDisplayColorVolume,
}

impl WebMColorVolumeMetadataParser {
    /// `GetColorVolumeMetadata`.
    pub fn color_volume_metadata(&self) -> SkHdrMasteringDisplayColorVolume {
        self.mdcv.clone()
    }
}

impl WebMParserClient for WebMColorVolumeMetadataParser {
    /// `WebMColorVolumeMetadataParser::OnFloat`. An unknown id is rejected.
    fn on_float(&mut self, id: u32, value: f64) -> bool {
        // The C++ stores the double in a float field.
        let value = value as f32;
        let primaries = &mut self.mdcv.primaries;
        match id {
            ID_PRIMARY_R_CHROMATICITY_X => primaries.rX = value,
            ID_PRIMARY_R_CHROMATICITY_Y => primaries.rY = value,
            ID_PRIMARY_G_CHROMATICITY_X => primaries.gX = value,
            ID_PRIMARY_G_CHROMATICITY_Y => primaries.gY = value,
            ID_PRIMARY_B_CHROMATICITY_X => primaries.bX = value,
            ID_PRIMARY_B_CHROMATICITY_Y => primaries.bY = value,
            ID_WHITE_POINT_CHROMATICITY_X => primaries.wX = value,
            ID_WHITE_POINT_CHROMATICITY_Y => primaries.wY = value,
            ID_LUMINANCE_MAX => self.mdcv.max_luminance = value,
            ID_LUMINANCE_MIN => self.mdcv.min_luminance = value,
            _ => return false,
        }
        true
    }
}

/// `WebMColourParser`: reads the `Colour` element of a WebM video track.
#[derive(Debug)]
pub struct WebMColourParser {
    matrix_coefficients: i64,
    bits_per_channel: i64,
    chroma_subsampling_horz: i64,
    chroma_subsampling_vert: i64,
    cb_subsampling_horz: i64,
    cb_subsampling_vert: i64,
    chroma_siting_horz: i64,
    chroma_siting_vert: i64,
    range: i64,
    transfer_characteristics: i64,
    primaries: i64,
    max_content_light_level: i64,
    max_frame_average_light_level: i64,
    color_volume_metadata_parser: WebMColorVolumeMetadataParser,
    color_volume_metadata_parsed: bool,
}

impl Default for WebMColourParser {
    fn default() -> Self {
        Self::new()
    }
}

impl WebMColourParser {
    /// `WebMColourParser::WebMColourParser`.
    pub fn new() -> Self {
        let mut parser = WebMColourParser {
            matrix_coefficients: -1,
            bits_per_channel: -1,
            chroma_subsampling_horz: -1,
            chroma_subsampling_vert: -1,
            cb_subsampling_horz: -1,
            cb_subsampling_vert: -1,
            chroma_siting_horz: -1,
            chroma_siting_vert: -1,
            range: -1,
            transfer_characteristics: -1,
            primaries: -1,
            max_content_light_level: -1,
            max_frame_average_light_level: -1,
            color_volume_metadata_parser: WebMColorVolumeMetadataParser::default(),
            color_volume_metadata_parsed: false,
        };
        parser.reset();
        parser
    }

    /// `WebMColourParser::Reset`: every value is unset (-1).
    pub fn reset(&mut self) {
        self.matrix_coefficients = -1;
        self.bits_per_channel = -1;
        self.chroma_subsampling_horz = -1;
        self.chroma_subsampling_vert = -1;
        self.cb_subsampling_horz = -1;
        self.cb_subsampling_vert = -1;
        self.chroma_siting_horz = -1;
        self.chroma_siting_vert = -1;
        self.range = -1;
        self.transfer_characteristics = -1;
        self.primaries = -1;
        self.max_content_light_level = -1;
        self.max_frame_average_light_level = -1;
    }

    /// `WebMColourParser::GetWebMColorMetadata`.
    pub fn web_m_color_metadata(&self) -> WebMColorMetadata {
        let mut color_metadata = WebMColorMetadata::default();

        // An unset value keeps the default of the metadata. The C++ assigns
        // the int64 to an unsigned field, which keeps the low 32 bits.
        if self.bits_per_channel != -1 {
            color_metadata.bits_per_channel = self.bits_per_channel as u32;
        }
        if self.chroma_subsampling_horz != -1 {
            color_metadata.chroma_subsampling_horz = self.chroma_subsampling_horz as u32;
        }
        if self.chroma_subsampling_vert != -1 {
            color_metadata.chroma_subsampling_vert = self.chroma_subsampling_vert as u32;
        }
        if self.cb_subsampling_horz != -1 {
            color_metadata.cb_subsampling_horz = self.cb_subsampling_horz as u32;
        }
        if self.cb_subsampling_vert != -1 {
            color_metadata.cb_subsampling_vert = self.cb_subsampling_vert as u32;
        }
        if self.chroma_siting_horz != -1 {
            color_metadata.chroma_siting_horz = self.chroma_siting_horz as u32;
        }
        if self.chroma_siting_vert != -1 {
            color_metadata.chroma_siting_vert = self.chroma_siting_vert as u32;
        }

        let mut range_id = RangeID::Invalid;
        if (RANGE_UNSPECIFIED_CR..=RANGE_MC_TC_DEFINED).contains(&self.range) {
            range_id = match self.range {
                RANGE_UNSPECIFIED_CR => RangeID::Invalid,
                RANGE_BROADCAST_RANGE => RangeID::Limited,
                RANGE_FULL_RANGE => RangeID::Full,
                RANGE_MC_TC_DEFINED => RangeID::Derived,
                _ => RangeID::Invalid,
            };
        }

        color_metadata.color_space = VideoColorSpace::from_ints(
            self.primaries as i32,
            self.transfer_characteristics as i32,
            self.matrix_coefficients as i32,
            range_id,
        );

        if self.max_content_light_level != -1 || self.max_frame_average_light_level != -1 {
            let mut clli = SkHdrContentLightLevelInformation::default();
            if self.max_content_light_level != -1 {
                clli.max_cll = self.max_content_light_level as f32;
            }
            if self.max_frame_average_light_level != -1 {
                clli.max_fall = self.max_frame_average_light_level as f32;
            }
            // The C++ comment asks whether metadata that does not specify
            // all values should be rejected. The values are kept as they are.
            color_metadata.hdr_metadata.set_clli(clli);
        }

        if self.color_volume_metadata_parsed {
            color_metadata
                .hdr_metadata
                .set_mdcv(self.color_volume_metadata_parser.color_volume_metadata());
        }

        color_metadata
    }

    /// The slot of `id` in this parser, or `None` if `id` is not a value of
    /// the colour element.
    fn value_slot(&mut self, id: u32) -> Option<&mut i64> {
        Some(match id {
            ID_MATRIX_COEFFICIENTS => &mut self.matrix_coefficients,
            ID_BITS_PER_CHANNEL => &mut self.bits_per_channel,
            ID_CHROMA_SUBSAMPLING_HORZ => &mut self.chroma_subsampling_horz,
            ID_CHROMA_SUBSAMPLING_VERT => &mut self.chroma_subsampling_vert,
            ID_CB_SUBSAMPLING_HORZ => &mut self.cb_subsampling_horz,
            ID_CB_SUBSAMPLING_VERT => &mut self.cb_subsampling_vert,
            ID_CHROMA_SITING_HORZ => &mut self.chroma_siting_horz,
            ID_CHROMA_SITING_VERT => &mut self.chroma_siting_vert,
            ID_RANGE => &mut self.range,
            ID_TRANSFER_CHARACTERISTICS => &mut self.transfer_characteristics,
            ID_PRIMARIES => &mut self.primaries,
            ID_MAX_CLL => &mut self.max_content_light_level,
            ID_MAX_FALL => &mut self.max_frame_average_light_level,
            _ => return None,
        })
    }
}

impl WebMParserClient for WebMColourParser {
    /// `WebMColourParser::OnListStart`: the colour volume list is accepted and
    /// its children go to the colour volume parser (see `list_client`).
    fn on_list_start(&mut self, id: u32) -> bool {
        if id == ID_COLOR_VOLUME_METADATA {
            self.color_volume_metadata_parsed = false;
        }
        true
    }

    fn list_client(&mut self, id: u32) -> Option<&mut dyn WebMParserClient> {
        if id == ID_COLOR_VOLUME_METADATA {
            Some(&mut self.color_volume_metadata_parser)
        } else {
            None
        }
    }

    /// `WebMColourParser::OnListEnd`.
    fn on_list_end(&mut self, id: u32) -> bool {
        if id == ID_COLOR_VOLUME_METADATA {
            self.color_volume_metadata_parsed = true;
        }
        true
    }

    /// `WebMColourParser::OnUInt`. A value is set only once: a second value
    /// for the same id is rejected. Unknown ids are ignored.
    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        let Some(slot) = self.value_slot(id) else {
            return true;
        };
        if *slot != -1 {
            // The C++ logs "Multiple values for id".
            return false;
        }
        *slot = value;
        true
    }
}
