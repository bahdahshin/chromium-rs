// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/manifest/manifest_icon_selector.h`
//! and of `third_party/blink/common/manifest/manifest_icon_selector.cc`.
//!
//! The C++ class `ManifestIconSelector` has two static functions, which are
//! the functions [`find_best_matching_icon`] and [`is_icon_svg`] here. The MIME
//! type helpers that the C++ calls (`blink::IsSupportedImageMimeType`,
//! `blink::IsSupportedNonImageMimeType` and `net::GetWellKnownMimeTypeFromFile`)
//! are in other crates, so they are the trait [`IconMimeTypes`].

use third_party_blink_s1::manifest::ImageResource;
use third_party_blink_s1::manifest_types::ImagePurpose;
use ui_gfx_s1::geometry::size::Size;
use url_parse_s1::{Url, GURL};

/// `blink::ManifestIconSelectorResult`: the icon that was chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManifestIconSelectorResult {
    pub icon_url: GURL,
    pub icon_size: Size,
    pub icon_purpose: ImagePurpose,
}

/// `blink::ManifestIconSelectorParams::AnySizeSvgHandling`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnySizeSvgHandling {
    /// Treat as the second-best match after an exact size match.
    #[default]
    AsSecondPriority,
    /// Only consider SVGs if no suitable raster icon is found.
    AsFallback,
}

/// `blink::ManifestIconSelectorParams`: the constraints of an icon search.
#[derive(Clone, Debug, PartialEq)]
pub struct ManifestIconSelectorParams {
    /// An icon is only eligible if its purpose list includes this `purpose`.
    pub purpose: ImagePurpose,
    /// How to treat SVG icons with `size: "any"`.
    pub svg_handling: AnySizeSvgHandling,
    pub ideal_icon_size_in_px: i32,
    pub minimum_icon_size_in_px: i32,
    pub maximum_icon_size_in_px: i32,
    pub max_width_to_height_ratio: f32,
    /// If true, only icons that can be used for an installed app are
    /// considered: png, svg and webp images.
    pub limited_image_types_for_installable_icon: bool,
    /// If true, icons that have no type, and whose type cannot be inferred from
    /// the URL's file extension, are still considered. Has no effect if
    /// `limited_image_types_for_installable_icon` is true.
    pub allow_icons_with_unknown_type: bool,
}

impl Default for ManifestIconSelectorParams {
    /// The member initializers of the C++ struct.
    fn default() -> Self {
        Self {
            purpose: ImagePurpose::Any,
            svg_handling: AnySizeSvgHandling::AsSecondPriority,
            ideal_icon_size_in_px: 0,
            minimum_icon_size_in_px: 0,
            maximum_icon_size_in_px: i32::MAX,
            max_width_to_height_ratio: 1.0,
            limited_image_types_for_installable_icon: false,
            allow_icons_with_unknown_type: false,
        }
    }
}

/// The MIME type helpers that the icon selection calls.
pub trait IconMimeTypes {
    /// `blink::IsSupportedImageMimeType(mime_type)`.
    fn is_supported_image_mime_type(&self, mime_type: &str) -> bool;
    /// `blink::IsSupportedNonImageMimeType(mime_type)`.
    fn is_supported_non_image_mime_type(&self, mime_type: &str) -> bool;
    /// `net::GetWellKnownMimeTypeFromFile(file_name, &mime_type)`: the MIME type
    /// of a file name, or `None` if the extension is not known.
    fn well_known_mime_type_from_file(&self, file_name: &str) -> Option<String>;
}

/// The types that an installable icon may have, with `limited_image_types`.
const LIMITED_MIME_TYPES: [&str; 3] = ["image/png", "image/svg+xml", "image/webp"];

/// The file name at the end of the icon's URL, as `ExtractFileName()` gives it.
/// A canonical URL is ASCII, so each byte is one character.
fn icon_file_name(icon: &ImageResource) -> String {
    icon.src
        .extract_file_name(&Url::default())
        .into_iter()
        .map(char::from)
        .collect()
}

/// `base::EqualsASCII(icon.type, ...)`: the type is the ASCII text, exactly.
fn type_equals_ascii(icon: &ImageResource, text: &str) -> bool {
    icon.type_.len() == text.len() && icon.type_.iter().copied().eq(text.encode_utf16())
}

/// `ManifestIconSelector::IsIconSvg`: whether the icon is an SVG, by its MIME
/// type or, if it has no type, by the file extension.
pub fn is_icon_svg(icon: &ImageResource) -> bool {
    if type_equals_ascii(icon, "image/svg+xml") {
        return true;
    }
    icon.type_.is_empty() && icon_file_name(icon).to_ascii_lowercase().ends_with(".svg")
}

/// `IsIconTypeSupported` of the C++ anonymous namespace.
fn is_icon_type_supported(
    icon: &ImageResource,
    limited_image_types_for_installable_icon: bool,
    allow_icons_with_unknown_type: bool,
    mime: &impl IconMimeTypes,
) -> bool {
    // The type field is optional. If it is not present, the file extension is
    // used. `base::UTF16ToUTF8` replaces unpaired surrogates with U+FFFD.
    let mut mime_type = String::from_utf16_lossy(&icon.type_);
    if mime_type.is_empty() {
        mime_type = mime
            .well_known_mime_type_from_file(&icon_file_name(icon))
            .unwrap_or_default();
        if mime_type.is_empty() {
            // The type is unknown. Installable icons must have a known type;
            // otherwise the caller validates the icon if it opted in.
            return allow_icons_with_unknown_type && !limited_image_types_for_installable_icon;
        }
    }

    if limited_image_types_for_installable_icon {
        return LIMITED_MIME_TYPES.contains(&mime_type.as_str());
    }

    mime.is_supported_image_mime_type(&mime_type)
        || (mime_type.starts_with("image/") && mime.is_supported_non_image_mime_type(&mime_type))
}

/// `ManifestIconSelector::FindBestMatchingIcon`: selects the icon whose size
/// best matches `params`, or `None` if no icon is eligible.
///
/// The C++ `DCHECK` on the ratio is a `debug_assert` here.
pub fn find_best_matching_icon(
    icons: &[ImageResource],
    params: &ManifestIconSelectorParams,
    mime: &impl IconMimeTypes,
) -> Option<ManifestIconSelectorResult> {
    debug_assert!(params.max_width_to_height_ratio >= 1.0);

    let mut best_raster_icon: Option<ManifestIconSelectorResult> = None;
    let mut best_svg_icon: Option<ManifestIconSelectorResult> = None;
    let mut fallback_any_icon: Option<ManifestIconSelectorResult> = None;
    let mut best_delta = i32::MIN;

    for icon in icons {
        if !icon.purpose.contains(&params.purpose)
            || !is_icon_type_supported(
                icon,
                params.limited_image_types_for_installable_icon,
                params.allow_icons_with_unknown_type,
                mime,
            )
        {
            continue;
        }

        for &size in &icon.sizes {
            if size.is_empty() {
                // Handle "any" size icons.
                let result = ManifestIconSelectorResult {
                    icon_url: icon.src.clone(),
                    icon_size: Size::new(0, 0),
                    icon_purpose: params.purpose,
                };
                if is_icon_svg(icon) {
                    best_svg_icon = Some(result);
                } else {
                    fallback_any_icon = Some(result);
                }
                continue;
            }
            // Skip icons with a single dimension of 0.
            if size.width() == 0 || size.height() == 0 {
                continue;
            }

            // Check for minimum size.
            if size.height() < params.minimum_icon_size_in_px {
                continue;
            }

            if size.width() > params.maximum_icon_size_in_px
                || size.height() > params.maximum_icon_size_in_px
            {
                continue;
            }

            let width = size.width() as f32;
            let height = size.height() as f32;
            debug_assert!(height > 0.0);
            debug_assert!(width > 0.0);
            // Calculate the ratio in an orientation-agnostic way.
            let ratio = if width > height {
                width / height
            } else {
                height / width
            };
            if ratio > params.max_width_to_height_ratio {
                continue;
            }

            // The difference is computed with saturation, so that an extreme
            // size does not overflow.
            let delta = size.height().saturating_sub(params.ideal_icon_size_in_px);
            if delta < 0 && best_delta > 0 {
                continue;
            }
            if best_delta == i32::MIN
                || (delta > 0 && best_delta < 0)
                || delta.unsigned_abs() <= best_delta.unsigned_abs()
            {
                best_delta = delta;
                best_raster_icon = Some(ManifestIconSelectorResult {
                    icon_url: icon.src.clone(),
                    icon_size: size,
                    icon_purpose: params.purpose,
                });
            }
        }
    }

    // Now determine which icon to return, based on the SVG handling policy.
    if best_delta == 0 && best_raster_icon.is_some() {
        return best_raster_icon;
    }
    if params.svg_handling == AnySizeSvgHandling::AsSecondPriority {
        if best_svg_icon.is_some() {
            return best_svg_icon;
        }
        if fallback_any_icon.is_some() {
            return fallback_any_icon;
        }
    }
    if best_raster_icon.is_some() {
        return best_raster_icon;
    }
    if best_svg_icon.is_some() {
        debug_assert_eq!(params.svg_handling, AnySizeSvgHandling::AsFallback);
        return best_svg_icon;
    }
    fallback_any_icon
}

#[cfg(test)]
mod unittest;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_defaults_match_the_header() {
        let params = ManifestIconSelectorParams::default();
        assert_eq!(ImagePurpose::Any, params.purpose);
        assert_eq!(AnySizeSvgHandling::AsSecondPriority, params.svg_handling);
        assert_eq!(0, params.ideal_icon_size_in_px);
        assert_eq!(0, params.minimum_icon_size_in_px);
        assert_eq!(i32::MAX, params.maximum_icon_size_in_px);
        assert_eq!(1.0, params.max_width_to_height_ratio);
        assert!(!params.limited_image_types_for_installable_icon);
        assert!(!params.allow_icons_with_unknown_type);
    }

    #[test]
    fn result_holds_the_chosen_icon() {
        let result = ManifestIconSelectorResult {
            icon_url: url_parse_s1::gurl("https://a.com/icon.png"),
            icon_size: Size::new(192, 192),
            icon_purpose: ImagePurpose::Maskable,
        };
        assert_eq!(
            url_parse_s1::gurl("https://a.com/icon.png"),
            result.icon_url
        );
        assert_eq!(Size::new(192, 192), result.icon_size);
        assert_eq!(ImagePurpose::Maskable, result.icon_purpose);
    }

    /// A fake of the MIME helpers with a small table.
    struct FakeMime;

    impl IconMimeTypes for FakeMime {
        fn is_supported_image_mime_type(&self, mime_type: &str) -> bool {
            matches!(
                mime_type,
                "image/png" | "image/jpeg" | "image/webp" | "image/svg+xml" | "image/gif"
            )
        }
        fn is_supported_non_image_mime_type(&self, mime_type: &str) -> bool {
            mime_type == "application/ogg"
        }
        fn well_known_mime_type_from_file(&self, file_name: &str) -> Option<String> {
            let (_, extension) = file_name.rsplit_once('.')?;
            let mime = match extension {
                "png" => "image/png",
                "jpg" => "image/jpeg",
                "webp" => "image/webp",
                "svg" => "image/svg+xml",
                _ => return None,
            };
            Some(mime.to_string())
        }
    }

    fn icon(
        src: &str,
        mime: &str,
        sizes: &[(i32, i32)],
        purpose: &[ImagePurpose],
    ) -> ImageResource {
        ImageResource {
            src: url_parse_s1::gurl(src),
            type_: mime.encode_utf16().collect(),
            sizes: sizes.iter().map(|&(w, h)| Size::new(w, h)).collect(),
            purpose: purpose.to_vec(),
        }
    }

    fn any() -> &'static [ImagePurpose] {
        &[ImagePurpose::Any]
    }

    fn params_with_ideal(ideal: i32) -> ManifestIconSelectorParams {
        ManifestIconSelectorParams {
            ideal_icon_size_in_px: ideal,
            ..Default::default()
        }
    }

    #[test]
    fn svg_is_recognized_by_type_or_by_extension() {
        assert!(is_icon_svg(&icon(
            "https://a.com/x",
            "image/svg+xml",
            &[],
            any()
        )));
        assert!(is_icon_svg(&icon("https://a.com/ICON.SVG", "", &[], any())));
        assert!(!is_icon_svg(&icon(
            "https://a.com/icon.svg",
            "image/png",
            &[],
            any()
        )));
        assert!(!is_icon_svg(&icon(
            "https://a.com/icon.png",
            "",
            &[],
            any()
        )));
    }

    #[test]
    fn an_exact_size_wins() {
        let icons = [
            icon("https://a.com/96.png", "image/png", &[(96, 96)], any()),
            icon("https://a.com/192.png", "image/png", &[(192, 192)], any()),
            icon("https://a.com/512.png", "image/png", &[(512, 512)], any()),
        ];
        let best = find_best_matching_icon(&icons, &params_with_ideal(192), &FakeMime);
        assert_eq!(
            url_parse_s1::gurl("https://a.com/192.png"),
            best.unwrap().icon_url
        );
    }

    #[test]
    fn a_larger_icon_beats_a_smaller_one_without_an_exact_match() {
        let icons = [
            icon("https://a.com/96.png", "image/png", &[(96, 96)], any()),
            icon("https://a.com/256.png", "image/png", &[(256, 256)], any()),
            icon("https://a.com/512.png", "image/png", &[(512, 512)], any()),
        ];
        let best = find_best_matching_icon(&icons, &params_with_ideal(192), &FakeMime).unwrap();
        assert_eq!(url_parse_s1::gurl("https://a.com/256.png"), best.icon_url);
        assert_eq!(Size::new(256, 256), best.icon_size);
    }

    #[test]
    fn minimum_and_maximum_sizes_exclude_icons() {
        let icons = [
            icon("https://a.com/96.png", "image/png", &[(96, 96)], any()),
            icon("https://a.com/256.png", "image/png", &[(256, 256)], any()),
        ];
        let params = ManifestIconSelectorParams {
            ideal_icon_size_in_px: 192,
            minimum_icon_size_in_px: 128,
            ..Default::default()
        };
        let best = find_best_matching_icon(&icons, &params, &FakeMime).unwrap();
        assert_eq!(url_parse_s1::gurl("https://a.com/256.png"), best.icon_url);

        let params = ManifestIconSelectorParams {
            ideal_icon_size_in_px: 192,
            maximum_icon_size_in_px: 200,
            ..Default::default()
        };
        let best = find_best_matching_icon(&icons, &params, &FakeMime).unwrap();
        assert_eq!(url_parse_s1::gurl("https://a.com/96.png"), best.icon_url);
    }

    #[test]
    fn the_aspect_ratio_limit_excludes_wide_icons() {
        let icons = [icon(
            "https://a.com/wide.png",
            "image/png",
            &[(200, 100)],
            any(),
        )];
        assert!(find_best_matching_icon(&icons, &params_with_ideal(0), &FakeMime).is_none());

        let params = ManifestIconSelectorParams {
            max_width_to_height_ratio: 2.0,
            ..Default::default()
        };
        assert!(find_best_matching_icon(&icons, &params, &FakeMime).is_some());
    }

    #[test]
    fn only_icons_with_the_purpose_are_eligible() {
        let icons = [icon(
            "https://a.com/maskable.png",
            "image/png",
            &[(192, 192)],
            &[ImagePurpose::Maskable],
        )];
        assert!(find_best_matching_icon(&icons, &params_with_ideal(192), &FakeMime).is_none());

        let params = ManifestIconSelectorParams {
            purpose: ImagePurpose::Maskable,
            ideal_icon_size_in_px: 192,
            ..Default::default()
        };
        assert!(find_best_matching_icon(&icons, &params, &FakeMime).is_some());
    }

    #[test]
    fn an_svg_of_any_size_is_the_second_choice_by_default() {
        let icons = [
            icon("https://a.com/any.svg", "image/svg+xml", &[(0, 0)], any()),
            icon("https://a.com/96.png", "image/png", &[(96, 96)], any()),
        ];
        let best = find_best_matching_icon(&icons, &params_with_ideal(192), &FakeMime).unwrap();
        assert_eq!(url_parse_s1::gurl("https://a.com/any.svg"), best.icon_url);
        assert_eq!(Size::new(0, 0), best.icon_size);

        let params = ManifestIconSelectorParams {
            svg_handling: AnySizeSvgHandling::AsFallback,
            ideal_icon_size_in_px: 192,
            ..Default::default()
        };
        let best = find_best_matching_icon(&icons, &params, &FakeMime).unwrap();
        assert_eq!(url_parse_s1::gurl("https://a.com/96.png"), best.icon_url);
    }

    #[test]
    fn an_any_size_raster_icon_is_the_fallback() {
        let icons = [icon("https://a.com/any.png", "image/png", &[(0, 0)], any())];
        for svg_handling in [
            AnySizeSvgHandling::AsSecondPriority,
            AnySizeSvgHandling::AsFallback,
        ] {
            let params = ManifestIconSelectorParams {
                svg_handling,
                ..Default::default()
            };
            let best = find_best_matching_icon(&icons, &params, &FakeMime).unwrap();
            assert_eq!(url_parse_s1::gurl("https://a.com/any.png"), best.icon_url);
        }
    }

    #[test]
    fn an_icon_without_a_known_type_needs_the_opt_in() {
        let icons = [icon(
            "https://cdn.example/abc=s40",
            "",
            &[(192, 192)],
            any(),
        )];
        assert!(find_best_matching_icon(&icons, &params_with_ideal(192), &FakeMime).is_none());

        let params = ManifestIconSelectorParams {
            ideal_icon_size_in_px: 192,
            allow_icons_with_unknown_type: true,
            ..Default::default()
        };
        assert!(find_best_matching_icon(&icons, &params, &FakeMime).is_some());

        // The opt-in has no effect when only installable types are allowed.
        let params = ManifestIconSelectorParams {
            ideal_icon_size_in_px: 192,
            allow_icons_with_unknown_type: true,
            limited_image_types_for_installable_icon: true,
            ..Default::default()
        };
        assert!(find_best_matching_icon(&icons, &params, &FakeMime).is_none());
    }

    #[test]
    fn the_type_is_taken_from_the_file_name_when_it_is_missing() {
        let icons = [icon("https://a.com/192.png", "", &[(192, 192)], any())];
        assert!(find_best_matching_icon(&icons, &params_with_ideal(192), &FakeMime).is_some());
    }

    #[test]
    fn installable_icons_must_be_png_svg_or_webp() {
        let icons = [
            icon("https://a.com/a.jpg", "image/jpeg", &[(192, 192)], any()),
            icon("https://a.com/b.webp", "image/webp", &[(96, 96)], any()),
        ];
        let params = ManifestIconSelectorParams {
            ideal_icon_size_in_px: 192,
            limited_image_types_for_installable_icon: true,
            ..Default::default()
        };
        let best = find_best_matching_icon(&icons, &params, &FakeMime).unwrap();
        assert_eq!(url_parse_s1::gurl("https://a.com/b.webp"), best.icon_url);
    }

    #[test]
    fn no_eligible_icon_gives_none() {
        let icons = [icon("https://a.com/a.bmp", "image/bmp", &[(0, 0)], any())];
        assert!(find_best_matching_icon(&icons, &params_with_ideal(192), &FakeMime).is_none());
    }
}
