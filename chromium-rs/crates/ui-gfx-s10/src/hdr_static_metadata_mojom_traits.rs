// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/hdr_static_metadata_mojom_traits.h`: the struct conversion of
//! `gfx::HDRStaticMetadata`. Every value is copied, so reading never fails.

use chromium_mojom::ui::gfx::mojom::hdr_static_metadata as mojom;
use ui_gfx_s7::hdr_static_metadata::HDRStaticMetadata;

/// `StructTraits<HDRStaticMetadataDataView, HDRStaticMetadata>::max`.
pub fn hdr_static_metadata_max(input: &HDRStaticMetadata) -> f32 {
    input.max as f32
}

/// `StructTraits<HDRStaticMetadataDataView, HDRStaticMetadata>::max_avg`.
pub fn hdr_static_metadata_max_avg(input: &HDRStaticMetadata) -> f32 {
    input.max_avg as f32
}

/// `StructTraits<HDRStaticMetadataDataView, HDRStaticMetadata>::min`.
pub fn hdr_static_metadata_min(input: &HDRStaticMetadata) -> f32 {
    input.min as f32
}

/// `StructTraits<HDRStaticMetadataDataView, HDRStaticMetadata>::supported_eotf_mask`.
pub fn hdr_static_metadata_supported_eotf_mask(input: &HDRStaticMetadata) -> u8 {
    input.supported_eotf_mask
}

/// `StructTraits<HDRStaticMetadataDataView, HDRStaticMetadata>::Read`.
pub fn read_hdr_static_metadata(data: &mojom::HDRStaticMetadata) -> HDRStaticMetadata {
    HDRStaticMetadata {
        max: f64::from(data.max),
        max_avg: f64::from(data.max_avg),
        min: f64::from(data.min),
        supported_eotf_mask: data.supported_eotf_mask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_copies_every_value() {
        let data = mojom::HDRStaticMetadata {
            max: 1000.0,
            max_avg: 400.5,
            min: 0.25,
            supported_eotf_mask: 0b101,
        };
        let out = read_hdr_static_metadata(&data);
        assert_eq!(hdr_static_metadata_max(&out), 1000.0);
        assert_eq!(hdr_static_metadata_max_avg(&out), 400.5);
        assert_eq!(hdr_static_metadata_min(&out), 0.25);
        assert_eq!(hdr_static_metadata_supported_eotf_mask(&out), 0b101);
    }
}
