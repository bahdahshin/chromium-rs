// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/manifest/manifest_icon_selector_unittest.cc`.
//!
//! The C++ tests are `TEST_P` with `::testing::Bool()`: each runs once with
//! `selects_square_only` false and once with true. Here each `#[test]` runs
//! the case in both modes, the false mode first.
//!
//! The C++ `blink::IsSupportedImageMimeType` and the `net` extension table are
//! not ported in this crate. [`TestMime`] holds the image types of the blink
//! list and the extensions that these tests use.

use third_party_blink_s1::manifest::ImageResource;
use third_party_blink_s1::manifest_types::ImagePurpose;
use ui_gfx_s1::geometry::size::Size;
use url_parse_s1::gurl;

use crate::manifest_icon_selector::{
    find_best_matching_icon, IconMimeTypes, ManifestIconSelectorParams, ManifestIconSelectorResult,
};

/// `kIdealIconSize`.
const IDEAL_ICON_SIZE: i32 = 144;
/// `kMinimumIconSize`.
const MINIMUM_ICON_SIZE: i32 = 0;
/// `kMaxWidthToHeightRatio`.
const MAX_WIDTH_TO_HEIGHT_RATIO: i32 = 5;

/// `blink::IsSupportedImageMimeType` for the types of the blink list that
/// are not build-flagged (`image/avif` and `image/jxl` are left out).
const SUPPORTED_IMAGE_TYPES: [&str; 12] = [
    "image/jpeg",
    "image/pjpeg",
    "image/jpg",
    "image/webp",
    "image/png",
    "image/apng",
    "image/gif",
    "image/bmp",
    "image/vnd.microsoft.icon",
    "image/x-icon",
    "image/x-xbitmap",
    "image/x-png",
];

/// The MIME helpers with the table of the blink and `net` lists.
struct TestMime;

impl IconMimeTypes for TestMime {
    fn is_supported_image_mime_type(&self, mime_type: &str) -> bool {
        let lower = mime_type.to_ascii_lowercase();
        SUPPORTED_IMAGE_TYPES.contains(&lower.as_str())
    }

    fn is_supported_non_image_mime_type(&self, mime_type: &str) -> bool {
        // `image/svg+xml` is the only `image/` type of the non-image list that
        // the icon selection can reach.
        mime_type.eq_ignore_ascii_case("image/svg+xml")
    }

    fn well_known_mime_type_from_file(&self, file_name: &str) -> Option<String> {
        let (_, extension) = file_name.rsplit_once('.')?;
        let mime = match extension.to_ascii_lowercase().as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "svg" => "image/svg+xml",
            "bmp" => "image/bmp",
            "ico" => "image/vnd.microsoft.icon",
            "mp4" => "video/mp4",
            _ => return None,
        };
        Some(mime.to_string())
    }
}

/// `width_to_height_ratio()` of the fixture.
fn width_to_height_ratio(square_only: bool) -> i32 {
    if square_only {
        1
    } else {
        MAX_WIDTH_TO_HEIGHT_RATIO
    }
}

/// `gfx::Size(width_to_height_ratio() * side, side)`.
fn size_of(square_only: bool, side: i32) -> Size {
    Size::new(width_to_height_ratio(square_only) * side, side)
}

/// `CreateIcon(url, type, sizes, purpose)`.
fn create_icon(url: &str, mime: &str, sizes: Vec<Size>, purpose: ImagePurpose) -> ImageResource {
    ImageResource {
        src: gurl(url),
        type_: mime.encode_utf16().collect(),
        sizes,
        purpose: vec![purpose],
    }
}

/// `FindBestMatchingIcon(icons, ideal, minimum, purpose)` of the fixture.
fn find(
    icons: &[ImageResource],
    ideal_icon_size_in_px: i32,
    minimum_icon_size_in_px: i32,
    purpose: ImagePurpose,
    square_only: bool,
) -> Option<ManifestIconSelectorResult> {
    let params = ManifestIconSelectorParams {
        ideal_icon_size_in_px,
        minimum_icon_size_in_px,
        purpose,
        max_width_to_height_ratio: width_to_height_ratio(square_only) as f32,
        ..Default::default()
    };
    find_best_matching_icon(icons, &params, &TestMime)
}

/// `result->icon_url.spec()`.
fn url_of(result: &Option<ManifestIconSelectorResult>) -> String {
    let result = result.as_ref().expect("an icon is selected");
    String::from_utf8(result.icon_url.spec().to_vec()).expect("the spec is ASCII")
}

/// Runs a case in both modes of the C++ `TEST_P`.
macro_rules! param_test {
    ($($name:ident),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                cases::$name(false);
                cases::$name(true);
            }
        )*
    };
}

param_test!(
    no_icons,
    no_sizes,
    mime_type_filtering,
    unknown_type_filtering,
    purpose_filtering,
    ideal_size_is_used_first,
    first_icon_with_ideal_size_is_used_first,
    fallback_to_smallest_larger_icon,
    fallback_to_largest_icon_larger_than_minimum,
    ideal_very_close_to_minimum_matches,
    size_very_close_to_minimum_matches,
    icons_with_invalid_dimensions_are_ignored,
    closest_icon_to_ideal,
    use_any_if_no_ideal_size,
);

/// The bodies of the C++ tests. `square_only` is `GetParam()`.
mod cases {
    use super::*;

    pub(super) fn no_icons(square_only: bool) {
        // No icons should return the empty URL.
        let icons: Vec<ImageResource> = Vec::new();
        let result = find(
            &icons,
            IDEAL_ICON_SIZE,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert!(result.is_none());
    }

    pub(super) fn no_sizes(square_only: bool) {
        // Icon with no sizes are ignored.
        let icons = vec![create_icon(
            "http://foo.com/icon.png",
            "",
            Vec::new(),
            ImagePurpose::Any,
        )];
        let result = find(
            &icons,
            IDEAL_ICON_SIZE,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert!(result.is_none());
    }

    pub(super) fn mime_type_filtering(square_only: bool) {
        // Icons with type specified to a MIME type that isn't a valid image MIME
        // type are ignored.
        let sizes = vec![size_of(square_only, 1024)];
        let mut icons = vec![
            create_icon(
                "http://foo.com/icon.png",
                "image/foo_bar",
                sizes.clone(),
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon.png",
                "image/",
                sizes.clone(),
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon.png",
                "image/",
                sizes.clone(),
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon.png",
                "video/mp4",
                sizes.clone(),
                ImagePurpose::Any,
            ),
        ];
        let result = find(
            &icons,
            IDEAL_ICON_SIZE,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert!(result.is_none());

        for mime in ["image/png", "image/gif", "image/jpeg"] {
            icons = vec![create_icon(
                "http://foo.com/icon.png",
                mime,
                sizes.clone(),
                ImagePurpose::Any,
            )];
            let result = find(
                &icons,
                IDEAL_ICON_SIZE,
                MINIMUM_ICON_SIZE,
                ImagePurpose::Any,
                square_only,
            );
            assert_eq!("http://foo.com/icon.png", url_of(&result));
        }
    }

    pub(super) fn unknown_type_filtering(square_only: bool) {
        // An icon with no `type` and no file extension has an unknown type.
        const URL: &str = "http://foo.com/icon=s40";
        let sizes = vec![size_of(square_only, 1024)];
        let mut icons = vec![create_icon(URL, "", sizes.clone(), ImagePurpose::Any)];

        let mut params = ManifestIconSelectorParams {
            ideal_icon_size_in_px: IDEAL_ICON_SIZE,
            minimum_icon_size_in_px: MINIMUM_ICON_SIZE,
            purpose: ImagePurpose::Any,
            max_width_to_height_ratio: width_to_height_ratio(square_only) as f32,
            ..Default::default()
        };

        // Rejected by default.
        assert!(find_best_matching_icon(&icons, &params, &TestMime).is_none());

        // Accepted when the caller opts in.
        params.allow_icons_with_unknown_type = true;
        let result = find_best_matching_icon(&icons, &params, &TestMime);
        assert!(result.is_some());
        assert_eq!(URL, url_of(&result));

        // Still rejected for installable icons.
        params.limited_image_types_for_installable_icon = true;
        assert!(find_best_matching_icon(&icons, &params, &TestMime).is_none());
        params.limited_image_types_for_installable_icon = false;

        // An explicit unsupported type is still rejected.
        icons = vec![create_icon(
            URL,
            "video/mp4",
            sizes.clone(),
            ImagePurpose::Any,
        )];
        assert!(find_best_matching_icon(&icons, &params, &TestMime).is_none());

        // An unsupported type inferred from the extension is still rejected.
        icons = vec![create_icon(
            "http://foo.com/icon.mp4",
            "",
            sizes,
            ImagePurpose::Any,
        )];
        assert!(find_best_matching_icon(&icons, &params, &TestMime).is_none());
    }

    pub(super) fn purpose_filtering(square_only: bool) {
        // Icons with purpose specified to non-matching purpose are ignored.
        let sizes_48 = vec![size_of(square_only, 48)];
        let sizes_96 = vec![size_of(square_only, 96)];
        let sizes_144 = vec![size_of(square_only, 144)];
        let icons = vec![
            create_icon(
                "http://foo.com/icon_48.png",
                "",
                sizes_48,
                ImagePurpose::Monochrome,
            ),
            create_icon(
                "http://foo.com/icon_96.png",
                "",
                sizes_96,
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon_144.png",
                "",
                sizes_144,
                ImagePurpose::Any,
            ),
        ];

        let result = find(
            &icons,
            48,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Monochrome,
            square_only,
        );
        assert_eq!("http://foo.com/icon_48.png", url_of(&result));
        let result = find(
            &icons,
            48,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_96.png", url_of(&result));
        let result = find(
            &icons,
            96,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Monochrome,
            square_only,
        );
        assert_eq!("http://foo.com/icon_48.png", url_of(&result));
        let result = find(&icons, 96, 96, ImagePurpose::Monochrome, square_only);
        assert!(result.is_none());
        let result = find(
            &icons,
            144,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_144.png", url_of(&result));
    }

    pub(super) fn ideal_size_is_used_first(square_only: bool) {
        // Each icon is marked with sizes that match the ideal icon size.
        let icons = vec![
            create_icon(
                "http://foo.com/icon_48.png",
                "",
                vec![size_of(square_only, 48)],
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon_96.png",
                "",
                vec![size_of(square_only, 96)],
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon_144.png",
                "",
                vec![size_of(square_only, 144)],
                ImagePurpose::Any,
            ),
        ];

        let result = find(
            &icons,
            48,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_48.png", url_of(&result));
        let result = find(
            &icons,
            96,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_96.png", url_of(&result));
        let result = find(
            &icons,
            144,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_144.png", url_of(&result));
    }

    pub(super) fn first_icon_with_ideal_size_is_used_first(square_only: bool) {
        // This test has three icons. The first icon is going to be used because it
        // contains the ideal size.
        let sizes_1 = vec![
            size_of(square_only, IDEAL_ICON_SIZE),
            size_of(square_only, IDEAL_ICON_SIZE * 2),
            size_of(square_only, IDEAL_ICON_SIZE * 3),
        ];
        let sizes_2 = vec![size_of(square_only, 1024)];
        let sizes_3 = vec![size_of(square_only, 1024)];
        let icons = vec![
            create_icon("http://foo.com/icon_x1.png", "", sizes_1, ImagePurpose::Any),
            create_icon("http://foo.com/icon_x2.png", "", sizes_2, ImagePurpose::Any),
            create_icon("http://foo.com/icon_x3.png", "", sizes_3, ImagePurpose::Any),
        ];

        let result = find(
            &icons,
            IDEAL_ICON_SIZE,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_x1.png", url_of(&result));
        let result = find(
            &icons,
            IDEAL_ICON_SIZE * 2,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_x1.png", url_of(&result));
        let result = find(
            &icons,
            IDEAL_ICON_SIZE * 3,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_x1.png", url_of(&result));
    }

    pub(super) fn fallback_to_smallest_larger_icon(square_only: bool) {
        // If there is no perfect icon, the smallest larger icon will be chosen.
        let icons = vec![
            create_icon(
                "http://foo.com/icon_x1.png",
                "",
                vec![size_of(square_only, 90)],
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon_x2.png",
                "",
                vec![size_of(square_only, 128)],
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon_x3.png",
                "",
                vec![size_of(square_only, 192)],
                ImagePurpose::Any,
            ),
        ];

        let result = find(
            &icons,
            48,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_x1.png", url_of(&result));
        let result = find(
            &icons,
            96,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_x2.png", url_of(&result));
        let result = find(
            &icons,
            144,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert_eq!("http://foo.com/icon_x3.png", url_of(&result));
    }

    pub(super) fn fallback_to_largest_icon_larger_than_minimum(square_only: bool) {
        // When an icon of the correct size has not been found, we fall back to the
        // closest non-matching sizes. Make sure that the minimum passed is enforced.
        let sizes_1_2 = vec![size_of(square_only, 47)];
        let sizes_3 = vec![size_of(square_only, 95)];
        let icons = vec![
            create_icon(
                "http://foo.com/icon_x1.png",
                "",
                sizes_1_2.clone(),
                ImagePurpose::Any,
            ),
            create_icon(
                "http://foo.com/icon_x2.png",
                "",
                sizes_1_2,
                ImagePurpose::Any,
            ),
            create_icon("http://foo.com/icon_x3.png", "", sizes_3, ImagePurpose::Any),
        ];

        // Icon 3 should match.
        let result = find(&icons, 1024, 48, ImagePurpose::Any, square_only);
        assert_eq!("http://foo.com/icon_x3.png", url_of(&result));

        // Nothing matches here as the minimum is 96.
        let result = find(&icons, 1024, 96, ImagePurpose::Any, square_only);
        assert!(result.is_none());
    }

    pub(super) fn ideal_very_close_to_minimum_matches(square_only: bool) {
        let icons = vec![create_icon(
            "http://foo.com/icon_x1.png",
            "",
            vec![size_of(square_only, 2)],
            ImagePurpose::Any,
        )];
        let result = find(&icons, 2, 1, ImagePurpose::Any, square_only);
        assert_eq!("http://foo.com/icon_x1.png", url_of(&result));
    }

    pub(super) fn size_very_close_to_minimum_matches(square_only: bool) {
        let icons = vec![create_icon(
            "http://foo.com/icon_x1.png",
            "",
            vec![size_of(square_only, 2)],
            ImagePurpose::Any,
        )];
        let result = find(&icons, 200, 1, ImagePurpose::Any, square_only);
        assert_eq!("http://foo.com/icon_x1.png", url_of(&result));
    }

    pub(super) fn icons_with_invalid_dimensions_are_ignored(square_only: bool) {
        let sizes = if square_only {
            // Square selector should ignore non-square icons.
            vec![Size::new(1024, 1023)]
        } else {
            // Ignore icons with improper width/height ratio.
            vec![Size::new((MAX_WIDTH_TO_HEIGHT_RATIO + 1) * 1023, 1023)]
        };
        let icons = vec![create_icon(
            "http://foo.com/icon.png",
            "",
            sizes,
            ImagePurpose::Any,
        )];
        let result = find(
            &icons,
            IDEAL_ICON_SIZE,
            MINIMUM_ICON_SIZE,
            ImagePurpose::Any,
            square_only,
        );
        assert!(result.is_none());
    }

    pub(super) fn closest_icon_to_ideal(square_only: bool) {
        // Ensure ManifestIconSelector::FindBestMatchingSquareIcon selects the closest
        // icon to the ideal size when presented with a number of options.
        let very_small = IDEAL_ICON_SIZE / 4;
        let small_size = IDEAL_ICON_SIZE / 2;
        let bit_small = IDEAL_ICON_SIZE - 1;
        let bit_big = IDEAL_ICON_SIZE + 1;
        let big = IDEAL_ICON_SIZE * 2;
        let very_big = IDEAL_ICON_SIZE * 4;
        let any = ImagePurpose::Any;
        let ideal = |icons: &[ImageResource]| {
            find(icons, IDEAL_ICON_SIZE, MINIMUM_ICON_SIZE, any, square_only)
        };

        // (very_small, bit_small) => bit_small
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, very_small)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, bit_small)],
                    any,
                ),
            ];
            assert_eq!("http://foo.com/icon.png", url_of(&ideal(&icons)));
        }

        // (very_small, bit_small, small_size) => bit_small
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no_1.png",
                    "",
                    vec![size_of(square_only, very_small)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, bit_small)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon_no_2.png",
                    "",
                    vec![size_of(square_only, small_size)],
                    any,
                ),
            ];
            assert_eq!("http://foo.com/icon.png", url_of(&ideal(&icons)));
        }

        // (very_big, big) => big
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, very_big)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, big)],
                    any,
                ),
            ];
            assert_eq!("http://foo.com/icon.png", url_of(&ideal(&icons)));
        }

        // (very_big, big, bit_big) => bit_big
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, very_big)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, big)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, bit_big)],
                    any,
                ),
            ];
            assert_eq!("http://foo.com/icon.png", url_of(&ideal(&icons)));
        }

        // (bit_small, very_big) => very_big
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, bit_small)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, very_big)],
                    any,
                ),
            ];
            assert_eq!("http://foo.com/icon.png", url_of(&ideal(&icons)));
        }

        // (bit_small, bit_big) => bit_big
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, bit_small)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, bit_big)],
                    any,
                ),
            ];
            assert_eq!("http://foo.com/icon.png", url_of(&ideal(&icons)));
        }
    }

    pub(super) fn use_any_if_no_ideal_size(square_only: bool) {
        // 'any' (ie. gfx::Size(0,0)) should be used if there is no icon of a
        // ideal size.
        let any = ImagePurpose::Any;
        let ideal = |icons: &[ImageResource], ideal_size: i32| {
            find(icons, ideal_size, MINIMUM_ICON_SIZE, any, square_only)
        };

        // Icon with 'any' and icon with ideal size => ideal size is chosen.
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, IDEAL_ICON_SIZE)],
                    any,
                ),
                create_icon("http://foo.com/icon_no.png", "", vec![Size::new(0, 0)], any),
            ];
            assert_eq!(
                "http://foo.com/icon.png",
                url_of(&ideal(&icons, IDEAL_ICON_SIZE))
            );
        }

        // Icon with 'any' and icon larger than ideal size => any is chosen.
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, IDEAL_ICON_SIZE + 1)],
                    any,
                ),
                create_icon("http://foo.com/icon.png", "", vec![Size::new(0, 0)], any),
            ];
            assert_eq!(
                "http://foo.com/icon.png",
                url_of(&ideal(&icons, IDEAL_ICON_SIZE))
            );
        }

        // Multiple icons with 'any' => the last one is chosen.
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon_no1.png",
                    "",
                    vec![Size::new(0, 0)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon_no2.png",
                    "",
                    vec![Size::new(0, 0)],
                    any,
                ),
                create_icon("http://foo.com/icon.png", "", vec![Size::new(0, 0)], any),
            ];
            assert_eq!(
                "http://foo.com/icon.png",
                url_of(&ideal(&icons, IDEAL_ICON_SIZE * 3))
            );
        }

        // Multiple icons with ideal size => the last one is chosen.
        {
            let icons = vec![
                create_icon(
                    "http://foo.com/icon.png",
                    "",
                    vec![size_of(square_only, IDEAL_ICON_SIZE)],
                    any,
                ),
                create_icon(
                    "http://foo.com/icon_no.png",
                    "",
                    vec![size_of(square_only, IDEAL_ICON_SIZE)],
                    any,
                ),
            ];
            assert_eq!(
                "http://foo.com/icon_no.png",
                url_of(&ideal(&icons, IDEAL_ICON_SIZE))
            );
        }
    }
}
