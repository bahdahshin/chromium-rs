// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/parsers/h26x_parser.{h,cc}`: the H.26x SEI structures that
//! H.264 and H.265 share, and their conversion to Skia HDR metadata.
//!
//! The Skia types `skhdr::ContentLightLevelInformation` and
//! `skhdr::MasteringDisplayColorVolume` are the ones in `chromium-mojom`:
//! `SkHdrContentLightLevelInformation` and `SkHdrMasteringDisplayColorVolume`.
//! The Skia header itself is not in this repository, so `MakeUint16` is taken
//! to convert each value to `f32`, which the name suggests. This is not checked
//! against Skia.

use chromium_mojom::skia::public::mojom::hdr_metadata::{
    SkHdrContentLightLevelInformation, SkHdrMasteringDisplayColorVolume,
};
use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;

/// `kChromaDenominator`: display primaries and white points are in units of
/// 0.00002.
const CHROMA_DENOMINATOR: f32 = 50000.0;
/// `kLumaDenominator`: luminance is in units of 0.0001 cd/m^2.
const LUMA_DENOMINATOR: f32 = 10000.0;

/// Content light level info from the content light level SEI message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct H26xSEIContentLightLevelInfo {
    pub max_content_light_level: u16,
    pub max_picture_average_light_level: u16,
}

impl H26xSEIContentLightLevelInfo {
    /// `ToSkHdr()`: the same values, as Skia HDR metadata.
    pub fn to_sk_hdr(&self) -> SkHdrContentLightLevelInformation {
        SkHdrContentLightLevelInformation {
            max_cll: f32::from(self.max_content_light_level),
            max_fall: f32::from(self.max_picture_average_light_level),
        }
    }
}

/// Mastering display colour volume from the SEI message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct H26xSEIMasteringDisplayInfo {
    /// `[primary][x or y]` for the three primaries, in G/B/R order in the MDCV
    /// SEI.
    pub display_primaries: [[u16; 2]; 3],
    pub white_points: [u16; 2],
    pub max_luminance: u32,
    pub min_luminance: u32,
}

impl H26xSEIMasteringDisplayInfo {
    /// `ToSkHdr()`: the same values, as Skia HDR metadata. The display primaries
    /// are reordered from G/B/R to R/G/B, as Skia stores them.
    pub fn to_sk_hdr(&self) -> SkHdrMasteringDisplayColorVolume {
        let [green, blue, red] = [
            self.display_primaries[0],
            self.display_primaries[1],
            self.display_primaries[2],
        ];
        let chroma = |value: u16| f32::from(value) / CHROMA_DENOMINATOR;
        SkHdrMasteringDisplayColorVolume {
            primaries: SkColorSpacePrimaries {
                rX: chroma(red[0]),
                rY: chroma(red[1]),
                gX: chroma(green[0]),
                gY: chroma(green[1]),
                bX: chroma(blue[0]),
                bY: chroma(blue[1]),
                wX: chroma(self.white_points[0]),
                wY: chroma(self.white_points[1]),
            },
            max_luminance: self.max_luminance as f32 / LUMA_DENOMINATOR,
            min_luminance: self.min_luminance as f32 / LUMA_DENOMINATOR,
        }
    }
}

/// User data registered by ITU-T T.35.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct H26xSEIUserDataRegisteredT35 {
    pub country_code: u8,
    pub country_code_extension_byte: u8,
    pub payload: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_light_level_converts_each_value() {
        let info = H26xSEIContentLightLevelInfo {
            max_content_light_level: 1000,
            max_picture_average_light_level: 400,
        };
        let hdr = info.to_sk_hdr();
        assert_eq!(hdr.max_cll, 1000.0);
        assert_eq!(hdr.max_fall, 400.0);
    }

    #[test]
    fn mastering_display_reorders_primaries_from_gbr() {
        let info = H26xSEIMasteringDisplayInfo {
            // G, B, R in the SEI.
            display_primaries: [[1000, 2000], [3000, 4000], [5000, 6000]],
            white_points: [15635, 16450],
            max_luminance: 10_000_000,
            min_luminance: 50,
        };
        let hdr = info.to_sk_hdr();
        let p = &hdr.primaries;
        assert_eq!(p.rX, 5000.0 / 50000.0);
        assert_eq!(p.rY, 6000.0 / 50000.0);
        assert_eq!(p.gX, 1000.0 / 50000.0);
        assert_eq!(p.gY, 2000.0 / 50000.0);
        assert_eq!(p.bX, 3000.0 / 50000.0);
        assert_eq!(p.bY, 4000.0 / 50000.0);
        assert_eq!(p.wX, 15635.0 / 50000.0);
        assert_eq!(p.wY, 16450.0 / 50000.0);
        assert_eq!(hdr.max_luminance, 1000.0);
        assert_eq!(hdr.min_luminance, 50.0 / 10000.0);
    }

    #[test]
    fn user_data_defaults_to_empty() {
        let data = H26xSEIUserDataRegisteredT35::default();
        assert_eq!(data.country_code, 0);
        assert_eq!(data.country_code_extension_byte, 0);
        assert!(data.payload.is_empty());
    }
}
