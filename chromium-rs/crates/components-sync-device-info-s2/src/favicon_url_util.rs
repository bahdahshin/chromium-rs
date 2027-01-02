// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/favicon/content/favicon_url_util.h` and `.cc`: conversion of
//! the favicon URLs of a `WebContents` to [`FaviconUrl`].

use components_prefs_s2::favicon_types::IconType;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;

use crate::favicon_url::FaviconUrl;

/// `blink::mojom::FaviconIconType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentFaviconIconType {
    /// `kFavicon`.
    Favicon,
    /// `kTouchIcon`.
    TouchIcon,
    /// `kTouchPrecomposedIcon`.
    TouchPrecomposedIcon,
    /// `kInvalid`.
    Invalid,
}

/// `blink::mojom::FaviconURL`, the element of `FaviconURLPtr`: the Blink
/// mojom type is not in the crates, so its fields are stored here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentFaviconUrl {
    /// `icon_url`.
    pub icon_url: GURL,
    /// `icon_type`.
    pub icon_type: ContentFaviconIconType,
    /// `icon_sizes`.
    pub icon_sizes: Vec<Size>,
}

/// `IconTypeFromContentIconType`.
fn icon_type_from_content_icon_type(icon_type: ContentFaviconIconType) -> IconType {
    match icon_type {
        ContentFaviconIconType::Favicon => IconType::Favicon,
        ContentFaviconIconType::TouchIcon => IconType::TouchIcon,
        ContentFaviconIconType::TouchPrecomposedIcon => IconType::TouchPrecomposedIcon,
        ContentFaviconIconType::Invalid => IconType::Invalid,
    }
}

/// `FaviconURLFromContentFaviconURL`.
pub fn favicon_url_from_content_favicon_url(favicon_url: &ContentFaviconUrl) -> FaviconUrl {
    FaviconUrl::new(
        favicon_url.icon_url.clone(),
        icon_type_from_content_icon_type(favicon_url.icon_type),
        favicon_url.icon_sizes.clone(),
    )
}

/// `FaviconURLsFromContentFaviconURLs`: converts each entry, in order.
pub fn favicon_urls_from_content_favicon_urls(
    favicon_urls: &[ContentFaviconUrl],
) -> Vec<FaviconUrl> {
    let mut result = Vec::with_capacity(favicon_urls.len());
    result.extend(
        favicon_urls
            .iter()
            .map(favicon_url_from_content_favicon_url),
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content_url(spec: &str, icon_type: ContentFaviconIconType) -> ContentFaviconUrl {
        ContentFaviconUrl {
            icon_url: url_parse_s1::gurl(spec),
            icon_type,
            icon_sizes: vec![Size::new(16, 16)],
        }
    }

    #[test]
    fn maps_every_icon_type() {
        let cases = [
            (ContentFaviconIconType::Favicon, IconType::Favicon),
            (ContentFaviconIconType::TouchIcon, IconType::TouchIcon),
            (
                ContentFaviconIconType::TouchPrecomposedIcon,
                IconType::TouchPrecomposedIcon,
            ),
            (ContentFaviconIconType::Invalid, IconType::Invalid),
        ];
        for (content, expected) in cases {
            let input = content_url("https://example.com/a.png", content);
            let result = favicon_url_from_content_favicon_url(&input);
            assert_eq!(result.icon_type, expected);
            assert!(result.icon_url == input.icon_url);
            assert_eq!(result.icon_sizes, input.icon_sizes);
        }
    }

    #[test]
    fn converts_list_in_order() {
        let input = vec![
            content_url("https://example.com/1.png", ContentFaviconIconType::Favicon),
            content_url(
                "https://example.com/2.png",
                ContentFaviconIconType::TouchIcon,
            ),
        ];
        let result = favicon_urls_from_content_favicon_urls(&input);
        assert_eq!(result.len(), 2);
        assert!(result[0].icon_url == input[0].icon_url);
        assert_eq!(result[1].icon_type, IconType::TouchIcon);
        assert!(favicon_urls_from_content_favicon_urls(&[]).is_empty());
    }
}
