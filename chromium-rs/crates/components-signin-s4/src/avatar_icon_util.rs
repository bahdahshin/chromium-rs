// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/avatar_icon_util.h` and `.cc`.
//!
//! The C++ code matches the size option with the RE2 pattern `s\d+`. Here the
//! match is done by hand: an `s` followed by one or more ASCII digits.
//! The URL is rewritten with the `GURL` of `url-s2`, which needs the
//! [`UrlFunctions`] value `deps` to canonicalize the result.

use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// `signin::AvatarCropType`: the cropping that the avatar service applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AvatarCropType {
    /// Requests the avatar image cropped into a circle.
    Circle,
    /// Requests the avatar image cropped into a square.
    Square,
    /// The default value. Behaves the same as `Square`.
    #[default]
    Default,
}

/// `signin::kAccountInfoImageSize`: the size of an `AccountInfo` image.
pub const ACCOUNT_INFO_IMAGE_SIZE: i32 = 256;

// Separator of URL path components.
const URL_PATH_SEPARATOR: u8 = b'/';

// Constants describing legacy image URL format.
// See https://crbug.com/733306#c3 for details.
const LEGACY_URL_PATH_COMPONENTS_COUNT: usize = 6;
const LEGACY_URL_PATH_COMPONENTS_COUNT_WITH_OPTIONS: usize = 7;
const LEGACY_URL_PATH_OPTIONS_COMPONENT_POSITION: usize = 5;

// Constants describing content image URL format.
// See https://crbug.com/911332#c15 for details.
const CONTENT_URL_PATH_MIN_COMPONENTS_COUNT: usize = 2;
const CONTENT_URL_PATH_MAX_COMPONENTS_COUNT: usize = 3;
const CONTENT_URL_OPTIONS_START_CHAR: u8 = b'=';

// Various options that can be embedded in image URL.
const IMAGE_URL_OPTION_SEPARATOR: u8 = b'-';
const IMAGE_URL_OPTION_SIZE_FORMAT_PREFIX: &str = "s";
const IMAGE_URL_OPTION_SQUARE_CROP: &[u8] = b"c";
const IMAGE_URL_OPTION_CIRCLE_CROP: &[u8] = b"cc";
// Option to disable default avatar if user doesn't have a custom one.
const IMAGE_URL_OPTION_NO_SILHOUETTE: &[u8] = b"ns";
const IMAGE_URL_OPTION_REQUEST_PNG: &[u8] = b"rp";

/// `base::SplitString` with `KEEP_WHITESPACE` and `SPLIT_WANT_ALL`. An empty
/// input gives no pieces, as it does in C++. Otherwise each separator gives a
/// piece, and empty pieces are kept.
fn split_want_all(text: &[u8], separator: u8) -> Vec<&[u8]> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(|&byte| byte == separator).collect()
}

/// `std::erase(vector, value)`: removes every element equal to `value`.
fn erase_all(options: &mut Vec<Vec<u8>>, value: &[u8]) {
    options.retain(|option| option.as_slice() != value);
}

/// Whether `option` is a full match of the RE2 pattern `s\d+`.
fn is_size_option(option: &[u8]) -> bool {
    match option.split_first() {
        Some((&b's', digits)) => !digits.is_empty() && digits.iter().all(u8::is_ascii_digit),
        _ => false,
    }
}

fn build_image_url_options_string(
    image_size: i32,
    no_silhouette: bool,
    existing_options: &[u8],
    crop: AvatarCropType,
) -> Vec<u8> {
    let mut url_options: Vec<Vec<u8>> =
        split_want_all(existing_options, IMAGE_URL_OPTION_SEPARATOR)
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect();

    url_options.retain(|option| !is_size_option(option));
    erase_all(&mut url_options, IMAGE_URL_OPTION_SQUARE_CROP);
    erase_all(&mut url_options, IMAGE_URL_OPTION_CIRCLE_CROP);
    erase_all(&mut url_options, IMAGE_URL_OPTION_NO_SILHOUETTE);

    url_options.push(format!("{IMAGE_URL_OPTION_SIZE_FORMAT_PREFIX}{image_size}").into_bytes());

    match crop {
        AvatarCropType::Circle => {
            url_options.push(IMAGE_URL_OPTION_CIRCLE_CROP.to_vec());
            // If the png option exists, remove it before adding it back. This
            // ensures a predictable order of options.
            erase_all(&mut url_options, IMAGE_URL_OPTION_REQUEST_PNG);
            // Request the image as a PNG so the circle crop leaves a
            // transparent background.
            url_options.push(IMAGE_URL_OPTION_REQUEST_PNG.to_vec());
        }
        AvatarCropType::Square | AvatarCropType::Default => {
            url_options.push(IMAGE_URL_OPTION_SQUARE_CROP.to_vec());
        }
    }

    if no_silhouette {
        url_options.push(IMAGE_URL_OPTION_NO_SILHOUETTE.to_vec());
    }
    url_options.join(&IMAGE_URL_OPTION_SEPARATOR)
}

/// Returns an empty vector if `url_components` couldn't be processed as a
/// legacy image URL.
fn try_process_as_legacy_image_url(
    url_components: &[&[u8]],
    image_size: i32,
    no_silhouette: bool,
    crop: AvatarCropType,
) -> Vec<Vec<u8>> {
    let Some(last) = url_components.last() else {
        return Vec::new();
    };
    if last.is_empty() {
        return Vec::new();
    }

    if url_components.len() == LEGACY_URL_PATH_COMPONENTS_COUNT {
        let (before, after) = url_components.split_at(LEGACY_URL_PATH_OPTIONS_COMPONENT_POSITION);
        let mut components: Vec<Vec<u8>> = before.iter().map(|c| c.to_vec()).collect();
        components.push(build_image_url_options_string(
            image_size,
            no_silhouette,
            &[],
            crop,
        ));
        components.extend(after.iter().map(|c| c.to_vec()));
        return components;
    }

    if url_components.len() == LEGACY_URL_PATH_COMPONENTS_COUNT_WITH_OPTIONS {
        let mut components: Vec<Vec<u8>> = url_components.iter().map(|c| c.to_vec()).collect();
        let options = url_components[LEGACY_URL_PATH_OPTIONS_COMPONENT_POSITION];
        components[LEGACY_URL_PATH_OPTIONS_COMPONENT_POSITION] =
            build_image_url_options_string(image_size, no_silhouette, options, crop);
        return components;
    }

    Vec::new()
}

/// Returns an empty vector if `url_components` couldn't be processed as a
/// content image URL.
fn try_process_as_content_image_url(
    url_components: &[&[u8]],
    image_size: i32,
    no_silhouette: bool,
    crop: AvatarCropType,
) -> Vec<Vec<u8>> {
    if url_components.len() < CONTENT_URL_PATH_MIN_COMPONENTS_COUNT
        || url_components.len() > CONTENT_URL_PATH_MAX_COMPONENTS_COUNT
    {
        return Vec::new();
    }
    let Some((options_component, leading)) = url_components.split_last() else {
        return Vec::new();
    };
    if options_component.is_empty() {
        return Vec::new();
    }

    let mut components: Vec<Vec<u8>> = leading.iter().map(|c| c.to_vec()).collect();
    // Extract existing options from `options_component`.
    let (component_without_options, existing_options): (&[u8], &[u8]) = match options_component
        .iter()
        .position(|&byte| byte == CONTENT_URL_OPTIONS_START_CHAR)
    {
        Some(options_pos) => (
            &options_component[..options_pos],
            &options_component[options_pos + 1..],
        ),
        None => (options_component, &[]),
    };
    // Update options in `options_component`.
    let mut updated = component_without_options.to_vec();
    updated.push(CONTENT_URL_OPTIONS_START_CHAR);
    updated.extend(build_image_url_options_string(
        image_size,
        no_silhouette,
        existing_options,
        crop,
    ));
    components.push(updated);
    components
}

/// `signin::GetAvatarImageURLWithOptions`.
///
/// Given an image URL, builds a new URL that has the `image_size` and
/// `no_silhouette` options, as described in the C++ header. `old_url` must be
/// valid. If the path matches neither the content nor the legacy format, the
/// URL is returned unchanged.
pub fn get_avatar_image_url_with_options<D: UrlFunctions>(
    deps: &D,
    old_url: &GURL,
    image_size: i32,
    no_silhouette: bool,
    crop: AvatarCropType,
) -> GURL {
    debug_assert!(old_url.is_valid());

    let components = split_want_all(old_url.path(), URL_PATH_SEPARATOR);

    let mut new_components =
        try_process_as_content_image_url(&components, image_size, no_silhouette, crop);
    if new_components.is_empty() {
        new_components =
            try_process_as_legacy_image_url(&components, image_size, no_silhouette, crop);
    }
    if new_components.is_empty() {
        // URL doesn't match any known patterns, so return unchanged.
        return old_url.clone();
    }

    let new_path = new_components.join(&URL_PATH_SEPARATOR);
    let mut replacement = Replacements::<u8>::default();
    replacement.set_path_str(&new_path);
    old_url.replace_components(deps, &replacement)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `get_avatar_image_url_with_options` and returns the URL as text.
    fn run(url: &str, image_size: i32, no_silhouette: bool, crop: AvatarCropType) -> String {
        let deps = url_parse_s1::Url::default();
        let old_url = url_parse_s1::gurl(url);
        let result =
            get_avatar_image_url_with_options(&deps, &old_url, image_size, no_silhouette, crop);
        String::from_utf8_lossy(result.spec()).into_owned()
    }

    #[test]
    fn no_initial_size_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/photo.jpg",
                128,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-c/photo.jpg"
        );
    }

    #[test]
    fn size_already_specified_legacy_url() {
        // If there's already a size specified in the URL, it should be changed
        // to the specified size in the resulting URL.
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c/photo.jpg",
                128,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-c/photo.jpg"
        );
    }

    #[test]
    fn other_size_specified_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-c/photo.jpg",
                64,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c/photo.jpg"
        );
    }

    #[test]
    fn same_size_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c/photo.jpg",
                64,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c/photo.jpg"
        );
    }

    #[test]
    fn no_file_name_in_path_legacy_url() {
        // If there is no file path component in the URL path, the input URL is
        // returned.
        let input = "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/";
        assert_eq!(run(input, 128, false, AvatarCropType::Default), input);
    }

    #[test]
    fn no_silhouette_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/photo.jpg",
                64,
                true,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c-ns/photo.jpg"
        );
    }

    #[test]
    fn size_replace_no_silhouette_legacy_url() {
        // If there's already a no_silhouette option specified in the URL, it
        // should be removed if necessary.
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c-ns/photo.jpg",
                128,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-c/photo.jpg"
        );
    }

    #[test]
    fn unknown_should_be_preserved_legacy_url() {
        // Unknown options encoded in the URL are preserved.
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-mo-k/photo.jpg",
                128,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/mo-k-s128-c/photo.jpg"
        );
    }

    #[test]
    fn size_replace_circle_crop_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-cc-ns/photo.jpg",
                128,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-c/photo.jpg"
        );
    }

    #[test]
    fn size_replace_circle_crop_explicit_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-cc-ns/photo.jpg",
                128,
                false,
                AvatarCropType::Square
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-c/photo.jpg"
        );
    }

    #[test]
    fn size_replace_circle_crop_and_preserves_png_explicit_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-cc-rp-ns/photo.jpg",
                128,
                false,
                AvatarCropType::Square
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/rp-s128-c/photo.jpg"
        );
    }

    #[test]
    fn size_replace_square_crop_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c-ns/photo.jpg",
                128,
                false,
                AvatarCropType::Circle
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-cc-rp/photo.jpg"
        );
    }

    #[test]
    fn size_replace_square_crop_and_preserves_png_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-c-rp-ns/photo.jpg",
                128,
                false,
                AvatarCropType::Circle
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-cc-rp/photo.jpg"
        );
    }

    #[test]
    fn size_preserves_circle_crop_legacy_url() {
        assert_eq!(
            run(
                "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s64-cc-ns/photo.jpg",
                128,
                false,
                AvatarCropType::Circle
            ),
            "http://example.com/-A/AAAAAAAAAAI/AAAAAAAAACQ/B/s128-cc-rp/photo.jpg"
        );
    }

    #[test]
    fn existing_options_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3=s256",
                128,
                false,
                AvatarCropType::Default
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=s128-c"
        );
    }

    #[test]
    fn no_existing_options_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3",
                128,
                true,
                AvatarCropType::Default
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=s128-c-ns"
        );
    }

    #[test]
    fn replaces_circle_crop_option_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3=cc",
                128,
                true,
                AvatarCropType::Default
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=s128-c-ns"
        );
    }

    #[test]
    fn replaces_circle_crop_option_explicit_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3=cc",
                128,
                true,
                AvatarCropType::Square
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=s128-c-ns"
        );
    }

    #[test]
    fn replaces_circle_crop_option_and_preserves_png_option_explicit_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3=cc-rp",
                128,
                true,
                AvatarCropType::Square
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=rp-s128-c-ns"
        );
    }

    #[test]
    fn replaces_square_crop_option_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3=c",
                128,
                true,
                AvatarCropType::Circle
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=s128-cc-rp-ns"
        );
    }

    #[test]
    fn replaces_square_crop_option_and_preserves_png_option_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3=c-rp",
                128,
                true,
                AvatarCropType::Circle
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=s128-cc-rp-ns"
        );
    }

    #[test]
    fn preserves_circle_crop_option_content_url() {
        assert_eq!(
            run(
                "http://example.com/-A/ABcdefghijk1l2mN3=cc",
                128,
                true,
                AvatarCropType::Circle
            ),
            "http://example.com/-A/ABcdefghijk1l2mN3=s128-cc-rp-ns"
        );
    }

    #[test]
    fn account_info_image_size_is_256() {
        assert_eq!(ACCOUNT_INFO_IMAGE_SIZE, 256);
    }

    #[test]
    fn size_option_matches_only_s_then_digits() {
        assert!(is_size_option(b"s64"));
        assert!(!is_size_option(b"s"));
        assert!(!is_size_option(b"s6a"));
        assert!(!is_size_option(b"64"));
        assert!(!is_size_option(b"cc"));
    }
}
