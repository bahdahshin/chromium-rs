// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/themes/common/image_url_options.h` and `.cc`.
//!
//! The C++ chooses the option values with `BUILDFLAG`s. The Linux and ChromeOS
//! values are used by the functions. The iOS and Android values are named
//! constants, so that a build for those systems can use them.

use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `kThumbnailImageOptions` on Linux and ChromeOS.
const THUMBNAIL_IMAGE_OPTIONS: &str = "=w156-h117-p-k-no-nd-mv";

/// `kImageOptions` on Linux and ChromeOS.
const IMAGE_OPTIONS: &str = "=w3840-h2160-p-k-no-nd-mv";

/// `kThumbnailImageOptions` on iOS.
pub const IOS_THUMBNAIL_IMAGE_OPTIONS: &str = "=s639-k-no-nd";

/// `kImageOptions` on iOS.
pub const IOS_IMAGE_OPTIONS: &str = "=s2556-k-no-nd";

/// `kThumbnailImageOptions` on Android.
pub const ANDROID_THUMBNAIL_IMAGE_OPTIONS: &str = "=w156-h117-p-k-no-nd-mv";

/// `kImageOptions` on Android.
pub const ANDROID_IMAGE_OPTIONS: &str = "=s2556-k-no-nd";

/// `GetThumbnailImageOptions()`.
pub fn get_thumbnail_image_options() -> String {
    THUMBNAIL_IMAGE_OPTIONS.to_string()
}

/// `GetImageOptions()`.
pub fn get_image_options() -> String {
    IMAGE_OPTIONS.to_string()
}

/// `AddOptionsToImageURL(image_url, image_options)`. The options are added only
/// if the URL has no `=` yet. An empty URL is returned if the result is not HTTP
/// or HTTPS.
pub fn add_options_to_image_url(image_url: &str, image_options: &str) -> GURL {
    let spec = if image_url.contains('=') {
        image_url.to_string()
    } else {
        format!("{image_url}{image_options}")
    };
    let url = gurl(&spec);
    if !url.scheme_is_http_or_https() {
        return GURL::default();
    }
    url
}

/// `RemoveOptionsFromImageURL(image_url)`: cuts the URL at its last `=`.
pub fn remove_options_from_image_url(image_url: &str) -> GURL {
    match image_url.rfind('=') {
        None => gurl(image_url),
        Some(index) => gurl(image_url.get(..index).unwrap_or(image_url)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_the_linux_values() {
        assert_eq!("=w156-h117-p-k-no-nd-mv", get_thumbnail_image_options());
        assert_eq!("=w3840-h2160-p-k-no-nd-mv", get_image_options());
    }

    #[test]
    fn adds_options_only_without_an_equals_sign() {
        let added = add_options_to_image_url("https://a.com/image", &get_image_options());
        assert_eq!(
            b"https://a.com/image=w3840-h2160-p-k-no-nd-mv".as_slice(),
            added.spec()
        );

        let unchanged = add_options_to_image_url("https://a.com/i=s10", &get_image_options());
        assert_eq!(b"https://a.com/i=s10".as_slice(), unchanged.spec());
    }

    #[test]
    fn non_http_urls_become_empty() {
        let url = add_options_to_image_url("ftp://a.com/image", &get_image_options());
        assert!(!url.is_valid());
        let url = add_options_to_image_url("chrome://a", "");
        assert!(!url.is_valid());
    }

    #[test]
    fn removes_options_from_the_last_equals_sign() {
        let removed = remove_options_from_image_url("https://a.com/i=s10=w20");
        assert_eq!(b"https://a.com/i=s10".as_slice(), removed.spec());

        let unchanged = remove_options_from_image_url("https://a.com/image");
        assert_eq!(b"https://a.com/image".as_slice(), unchanged.spec());
    }
}
