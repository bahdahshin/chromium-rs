// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/display_color_spaces_mojom_traits.h` and `.cc`: the enum
//! traits of `gfx::ContentColorUsage` and the struct traits of
//! `gfx::DisplayColorSpaces`.
//!
//! `ui-gfx-s3` keeps the color spaces and the formats of `DisplayColorSpaces`
//! private and has no constructor. Its getters and `Read` are therefore written
//! against [`DisplayColorSpacesMembers`], a trait with the accessors and the
//! builder that they need. `ui-gfx-s3` does not implement it yet, and its type
//! does not change.
//!
//! The primaries are the `dbus-s1` type that `ui-gfx-s3` returns from
//! `get_primaries`, converted to and from the mojom `SkColorSpacePrimaries`.

use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;
use chromium_mojom::ui::gfx::mojom::display_color_spaces as mojom;
use components_viz_s1::shared_image_format::SharedImageFormat;
use dbus_s1::skcolorspace_primaries::ColorSpacePrimaries;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s3::display_color_spaces::{ContentColorUsage, DisplayColorSpaces};

/// `DisplayColorSpaces::CONFIG_COUNT`: the 3 usages times opaque or transparent.
pub const CONFIG_COUNT: usize = DisplayColorSpaces::CONFIG_COUNT;

/// The members of `gfx::DisplayColorSpaces` that its mojom traits use, with
/// the builder that `Read` needs.
pub trait DisplayColorSpacesMembers: Sized {
    /// `color_spaces_`.
    fn color_spaces(&self) -> &[ColorSpace; CONFIG_COUNT];

    /// `formats_`.
    fn formats(&self) -> &[SharedImageFormat; CONFIG_COUNT];

    /// `GetPrimaries()`.
    fn primaries(&self) -> ColorSpacePrimaries;

    /// `GetSDRMaxLuminanceNits()`.
    fn sdr_max_luminance_nits(&self) -> f32;

    /// `GetHDRMaxLuminanceRelative()`.
    fn hdr_max_luminance_relative(&self) -> f32;

    /// `srgb_is_gamma22()`.
    fn srgb_is_gamma22(&self) -> bool;

    /// A value with every member set, as `Read` builds it.
    fn from_members(
        color_spaces: [ColorSpace; CONFIG_COUNT],
        formats: [SharedImageFormat; CONFIG_COUNT],
        primaries: ColorSpacePrimaries,
        sdr_max_luminance_nits: f32,
        hdr_max_luminance_relative: f32,
        srgb_is_gamma22: bool,
    ) -> Self;
}

/// The generated `gfx::mojom::DisplayColorSpacesDataView`, with the reads of
/// its fields.
pub trait DisplayColorSpacesDataView {
    /// `ReadFormats`: six formats. `None` if they do not read.
    fn read_formats(&self) -> Option<[SharedImageFormat; CONFIG_COUNT]>;

    /// `ReadColorSpaces`: six color spaces. `None` if they do not read.
    fn read_color_spaces(&self) -> Option<[ColorSpace; CONFIG_COUNT]>;

    /// `ReadPrimaries`. `None` if they do not read.
    fn read_primaries(&self) -> Option<SkColorSpacePrimaries>;

    /// `sdr_max_luminance_nits()`.
    fn sdr_max_luminance_nits(&self) -> f32;

    /// `hdr_max_luminance_relative()`.
    fn hdr_max_luminance_relative(&self) -> f32;

    /// `srgb_is_gamma22()`.
    fn srgb_is_gamma22(&self) -> bool;
}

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

/// The reverse of `primaries_to_mojom`, for `Read`.
fn primaries_from_mojom(input: &SkColorSpacePrimaries) -> ColorSpacePrimaries {
    ColorSpacePrimaries {
        r_x: input.rX,
        r_y: input.rY,
        g_x: input.gX,
        g_y: input.gY,
        b_x: input.bX,
        b_y: input.bY,
        w_x: input.wX,
        w_y: input.wY,
    }
}

/// `StructTraits<DisplayColorSpacesDataView, DisplayColorSpaces>::color_spaces`.
pub fn display_color_spaces_color_spaces<T: DisplayColorSpacesMembers>(input: &T) -> &[ColorSpace] {
    input.color_spaces()
}

/// `StructTraits<DisplayColorSpacesDataView, DisplayColorSpaces>::formats`.
pub fn display_color_spaces_formats<T: DisplayColorSpacesMembers>(
    input: &T,
) -> &[SharedImageFormat] {
    input.formats()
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

/// `StructTraits<DisplayColorSpacesDataView, DisplayColorSpaces>::Read`. `None`
/// when a field does not read; the C++ returns false then.
pub fn read<T: DisplayColorSpacesMembers>(data: &impl DisplayColorSpacesDataView) -> Option<T> {
    let formats = data.read_formats()?;
    let color_spaces = data.read_color_spaces()?;
    let primaries = primaries_from_mojom(&data.read_primaries()?);
    Some(T::from_members(
        color_spaces,
        formats,
        primaries,
        data.sdr_max_luminance_nits(),
        data.hdr_max_luminance_relative(),
        data.srgb_is_gamma22(),
    ))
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

#[cfg(test)]
mod member_tests {
    use super::*;

    /// A stand-in for `gfx::DisplayColorSpaces`, with its members public.
    #[derive(Debug)]
    struct FakeDisplayColorSpaces {
        color_spaces: [ColorSpace; CONFIG_COUNT],
        formats: [SharedImageFormat; CONFIG_COUNT],
        primaries: ColorSpacePrimaries,
        sdr_max_luminance_nits: f32,
        hdr_max_luminance_relative: f32,
        srgb_is_gamma22: bool,
    }

    impl DisplayColorSpacesMembers for FakeDisplayColorSpaces {
        fn color_spaces(&self) -> &[ColorSpace; CONFIG_COUNT] {
            &self.color_spaces
        }

        fn formats(&self) -> &[SharedImageFormat; CONFIG_COUNT] {
            &self.formats
        }

        fn primaries(&self) -> ColorSpacePrimaries {
            self.primaries
        }

        fn sdr_max_luminance_nits(&self) -> f32 {
            self.sdr_max_luminance_nits
        }

        fn hdr_max_luminance_relative(&self) -> f32 {
            self.hdr_max_luminance_relative
        }

        fn srgb_is_gamma22(&self) -> bool {
            self.srgb_is_gamma22
        }

        fn from_members(
            color_spaces: [ColorSpace; CONFIG_COUNT],
            formats: [SharedImageFormat; CONFIG_COUNT],
            primaries: ColorSpacePrimaries,
            sdr_max_luminance_nits: f32,
            hdr_max_luminance_relative: f32,
            srgb_is_gamma22: bool,
        ) -> Self {
            Self {
                color_spaces,
                formats,
                primaries,
                sdr_max_luminance_nits,
                hdr_max_luminance_relative,
                srgb_is_gamma22,
            }
        }
    }

    /// A data view whose reads may fail.
    struct FakeDataView {
        formats: Option<[SharedImageFormat; CONFIG_COUNT]>,
        color_spaces: Option<[ColorSpace; CONFIG_COUNT]>,
        primaries_read: bool,
    }

    impl DisplayColorSpacesDataView for FakeDataView {
        fn read_formats(&self) -> Option<[SharedImageFormat; CONFIG_COUNT]> {
            self.formats
        }

        fn read_color_spaces(&self) -> Option<[ColorSpace; CONFIG_COUNT]> {
            self.color_spaces
        }

        fn read_primaries(&self) -> Option<SkColorSpacePrimaries> {
            self.primaries_read.then(mojom_primaries)
        }

        fn sdr_max_luminance_nits(&self) -> f32 {
            203.0
        }

        fn hdr_max_luminance_relative(&self) -> f32 {
            4.0
        }

        fn srgb_is_gamma22(&self) -> bool {
            true
        }
    }

    fn mojom_primaries() -> SkColorSpacePrimaries {
        SkColorSpacePrimaries {
            rX: 0.64,
            rY: 0.33,
            gX: 0.3,
            gY: 0.6,
            bX: 0.15,
            bY: 0.06,
            wX: 0.3127,
            wY: 0.329,
        }
    }

    fn valid_data() -> FakeDataView {
        FakeDataView {
            formats: Some([SharedImageFormat::default(); CONFIG_COUNT]),
            color_spaces: Some([ColorSpace::create_srgb(); CONFIG_COUNT]),
            primaries_read: true,
        }
    }

    #[test]
    fn read_sets_every_member() {
        let value: FakeDisplayColorSpaces = read(&valid_data()).expect("valid data reads");
        assert_eq!(value.color_spaces().len(), CONFIG_COUNT);
        assert_eq!(value.formats().len(), CONFIG_COUNT);
        assert_eq!(value.primaries(), primaries_from_mojom(&mojom_primaries()));
        assert_eq!(value.sdr_max_luminance_nits(), 203.0);
        assert_eq!(value.hdr_max_luminance_relative(), 4.0);
        assert!(value.srgb_is_gamma22());
    }

    #[test]
    fn read_fails_when_a_field_does_not_read() {
        let mut data = valid_data();
        data.formats = None;
        assert!(read::<FakeDisplayColorSpaces>(&data).is_none());

        let mut data = valid_data();
        data.color_spaces = None;
        assert!(read::<FakeDisplayColorSpaces>(&data).is_none());

        let mut data = valid_data();
        data.primaries_read = false;
        assert!(read::<FakeDisplayColorSpaces>(&data).is_none());
    }

    #[test]
    fn primaries_round_trip() {
        let primaries = primaries_from_mojom(&mojom_primaries());
        let back = primaries_to_mojom(&primaries);
        assert_eq!(back.rX, 0.64);
        assert_eq!(back.wY, 0.329);
    }

    #[test]
    fn getters_return_the_members_in_order() {
        let value = FakeDisplayColorSpaces {
            color_spaces: [
                ColorSpace::create_srgb(),
                ColorSpace::create_display_p3_d65(),
                ColorSpace::create_srgb(),
                ColorSpace::create_srgb(),
                ColorSpace::create_srgb(),
                ColorSpace::create_srgb(),
            ],
            formats: [SharedImageFormat::default(); CONFIG_COUNT],
            primaries: ColorSpacePrimaries::default(),
            sdr_max_luminance_nits: 80.0,
            hdr_max_luminance_relative: 1.0,
            srgb_is_gamma22: false,
        };
        let spaces = display_color_spaces_color_spaces(&value);
        assert_eq!(spaces.len(), CONFIG_COUNT);
        assert_eq!(
            format!("{:?}", spaces[1]),
            format!("{:?}", ColorSpace::create_display_p3_d65())
        );
        assert_eq!(display_color_spaces_formats(&value).len(), CONFIG_COUNT);
    }
}
