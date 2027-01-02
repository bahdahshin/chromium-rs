// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/hdr_metadata_mojom_traits.h` and `.cc`: the struct conversion
//! of `gfx::HDRMetadata`. Each of the three optional items (CLLI, MDCV and AGTM)
//! is written only when the metadata has it, and read only when it is present.

use chromium_mojom::skia::public::mojom::hdr_metadata::{
    SkHdrAdaptiveGlobalToneMap, SkHdrContentLightLevelInformation, SkHdrMasteringDisplayColorVolume,
};
use chromium_mojom::ui::gfx::mojom::hdr_metadata as mojom;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// `StructTraits<HDRMetadataDataView, HDRMetadata>::clli`: the CLLI item, if
/// the metadata has one.
pub fn hdr_metadata_clli(input: &HdrMetadata) -> Option<SkHdrContentLightLevelInformation> {
    input.get_clli().cloned()
}

/// `StructTraits<HDRMetadataDataView, HDRMetadata>::mdcv`: the MDCV item, if
/// the metadata has one.
pub fn hdr_metadata_mdcv(input: &HdrMetadata) -> Option<SkHdrMasteringDisplayColorVolume> {
    input.get_mdcv().cloned()
}

/// `StructTraits<HDRMetadataDataView, HDRMetadata>::agtm`: the AGTM item, if
/// the metadata has one.
pub fn hdr_metadata_agtm(input: &HdrMetadata) -> Option<SkHdrAdaptiveGlobalToneMap> {
    input.get_agtm().cloned()
}

/// `StructTraits<HDRMetadataDataView, HDRMetadata>::Read`: starts from empty
/// metadata and sets each item that the message carries. The reads cannot
/// fail, because every item is an optional value of the generated struct.
pub fn read_hdr_metadata(data: &mojom::HDRMetadata) -> HdrMetadata {
    let mut output = HdrMetadata::default();
    if let Some(clli) = &data.clli {
        output.set_clli(clli.clone());
    }
    if let Some(mdcv) = &data.mdcv {
        output.set_mdcv(mdcv.clone());
    }
    if let Some(agtm) = &data.agtm {
        output.set_agtm(agtm.clone());
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;

    fn clli() -> SkHdrContentLightLevelInformation {
        SkHdrContentLightLevelInformation {
            max_cll: 1000.0,
            max_fall: 400.0,
        }
    }

    fn mdcv() -> SkHdrMasteringDisplayColorVolume {
        SkHdrMasteringDisplayColorVolume {
            primaries: SkColorSpacePrimaries {
                rX: 0.68,
                rY: 0.32,
                gX: 0.265,
                gY: 0.69,
                bX: 0.15,
                bY: 0.06,
                wX: 0.3127,
                wY: 0.329,
            },
            max_luminance: 1000.0,
            min_luminance: 0.0001,
        }
    }

    fn agtm() -> SkHdrAdaptiveGlobalToneMap {
        SkHdrAdaptiveGlobalToneMap {
            hdr_reference_white: 203.0,
            headroom_adaptive_tone_map: None,
        }
    }

    #[test]
    fn empty_metadata_writes_no_items() {
        let input = HdrMetadata::default();
        let out = mojom::HDRMetadata {
            clli: hdr_metadata_clli(&input),
            mdcv: hdr_metadata_mdcv(&input),
            agtm: hdr_metadata_agtm(&input),
        };
        assert_eq!(out.clli, None);
        assert_eq!(out.mdcv, None);
        assert_eq!(out.agtm, None);
        let read = read_hdr_metadata(&out);
        assert!(read.is_empty());
    }

    #[test]
    fn each_item_round_trips_alone() {
        let mut input = HdrMetadata::default();
        input.set_clli(clli());
        let out = mojom::HDRMetadata {
            clli: hdr_metadata_clli(&input),
            mdcv: hdr_metadata_mdcv(&input),
            agtm: hdr_metadata_agtm(&input),
        };
        let read = read_hdr_metadata(&out);
        assert_eq!(read.get_clli(), Some(&clli()));
        assert!(!read.has_mdcv());
        assert!(!read.has_agtm());
    }

    #[test]
    fn all_items_round_trip() {
        let mut input = HdrMetadata::from_mdcv_and_clli(mdcv(), clli());
        input.set_agtm(agtm());
        let out = mojom::HDRMetadata {
            clli: hdr_metadata_clli(&input),
            mdcv: hdr_metadata_mdcv(&input),
            agtm: hdr_metadata_agtm(&input),
        };
        let read = read_hdr_metadata(&out);
        assert_eq!(read.get_clli(), Some(&clli()));
        assert_eq!(read.get_mdcv(), Some(&mdcv()));
        assert_eq!(read.get_agtm(), Some(&agtm()));
    }
}
