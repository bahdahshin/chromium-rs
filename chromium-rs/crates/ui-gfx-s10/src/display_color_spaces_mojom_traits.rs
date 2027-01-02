// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/display_color_spaces_mojom_traits.h` and `.cc`, in part.
//!
//! Ported: the `ContentColorUsage` enum traits, and the getters of
//! `DisplayColorSpacesDataView` for the primaries, the two luminances and
//! `srgb_is_gamma22`.
//!
//! Not ported: the `color_spaces` and `formats` getters and `Read`. They need
//! the constructor of `gfx::DisplayColorSpaces` and the access to its two
//! arrays, and `ui-gfx-s3` has neither: its arrays are private, it has no
//! constructor, and its `display_color_spaces.cc` is not ported.

use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;
use chromium_mojom::ui::gfx::mojom::display_color_spaces as mojom;
use ui_gfx_s3::display_color_spaces::{ContentColorUsage, DisplayColorSpaces};

/// `EnumTraits<ContentColorUsage, gfx::ContentColorUsage>::ToMojom`.
pub fn content_color_usage_to_mojom(input: ContentColorUsage) -> mojom::ContentColorUsage {
    match input {
        ContentColorUsage::Srgb => mojom::ContentColorUsage::kSRGB,
        ContentColorUsage::WideColorGamut => mojom::ContentColorUsage::kWideColorGamut,
        ContentColorUsage::Hdr => mojom::ContentColorUsage::kHDR,
    }
}

/// `EnumTraits<ContentColorUsage, gfx::ContentColorUsage>::FromMojom`.
pub fn content_color_usage_from_mojom(input: mojom::ContentColorUsage) -> ContentColorUsage {
    match input {
        mojom::ContentColorUsage::kSRGB => ContentColorUsage::Srgb,
        mojom::ContentColorUsage::kWideColorGamut => ContentColorUsage::WideColorGamut,
        mojom::ContentColorUsage::kHDR => ContentColorUsage::Hdr,
    }
}

/// `SkColorSpacePrimaries` of the mojom struct, from the `dbus-s1` type that
/// `ui-gfx-s3` uses for the same Skia struct. Both have the same eight fields.
fn primaries_to_mojom(
    input: &dbus_s1::skcolorspace_primaries::ColorSpacePrimaries,
) -> SkColorSpacePrimaries {
    SkColorSpacePrimaries {
        rX: input.r_x,
        rY: input.r_y,
        gX: input.g_x,
        gY: input.g_y,
        bX: input.b_x,
        bY: input.b_y,
        wX: input.w_x,
        wY: input.w_y,
    }
}

/// `StructTraits<DisplayColorSpacesDataView, DisplayColorSpaces>::primaries`.
pub fn display_color_spaces_primaries(input: &DisplayColorSpaces) -> SkColorSpacePrimaries {
    primaries_to_mojom(input.get_primaries())
}

/// `StructTraits<DisplayColorSpacesDataView, DisplayColorSpaces>::sdr_max_luminance_nits`.
pub fn display_color_spaces_sdr_max_luminance_nits(input: &DisplayColorSpaces) -> f32 {
    input.get_sdr_max_luminance_nits()
}

/// `StructTraits<DisplayColorSpacesDataView, DisplayColorSpaces>::hdr_max_luminance_relative`.
pub fn display_color_spaces_hdr_max_luminance_relative(input: &DisplayColorSpaces) -> f32 {
    input.get_hdr_max_luminance_relative()
}

/// `StructTraits<DisplayColorSpacesDataView, DisplayColorSpaces>::srgb_is_gamma22`.
pub fn display_color_spaces_srgb_is_gamma22(input: &DisplayColorSpaces) -> bool {
    input.srgb_is_gamma22()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_color_usage_round_trips_every_value() {
        for usage in [
            ContentColorUsage::Srgb,
            ContentColorUsage::WideColorGamut,
            ContentColorUsage::Hdr,
        ] {
            assert_eq!(
                content_color_usage_from_mojom(content_color_usage_to_mojom(usage)),
                usage
            );
        }
    }

    #[test]
    fn content_color_usage_maps_each_value_to_its_mojom_name() {
        assert_eq!(
            content_color_usage_to_mojom(ContentColorUsage::Srgb),
            mojom::ContentColorUsage::kSRGB
        );
        assert_eq!(
            content_color_usage_to_mojom(ContentColorUsage::WideColorGamut),
            mojom::ContentColorUsage::kWideColorGamut
        );
        assert_eq!(
            content_color_usage_to_mojom(ContentColorUsage::Hdr),
            mojom::ContentColorUsage::kHDR
        );
    }

    #[test]
    fn primaries_map_each_field() {
        let primaries = dbus_s1::skcolorspace_primaries::ColorSpacePrimaries {
            r_x: 0.64,
            r_y: 0.33,
            g_x: 0.3,
            g_y: 0.6,
            b_x: 0.15,
            b_y: 0.06,
            w_x: 0.3127,
            w_y: 0.329,
        };
        let mojom_primaries = primaries_to_mojom(&primaries);
        assert_eq!(mojom_primaries.rX, 0.64);
        assert_eq!(mojom_primaries.rY, 0.33);
        assert_eq!(mojom_primaries.gX, 0.3);
        assert_eq!(mojom_primaries.gY, 0.6);
        assert_eq!(mojom_primaries.bX, 0.15);
        assert_eq!(mojom_primaries.bY, 0.06);
        assert_eq!(mojom_primaries.wX, 0.3127);
        assert_eq!(mojom_primaries.wY, 0.329);
    }
}
