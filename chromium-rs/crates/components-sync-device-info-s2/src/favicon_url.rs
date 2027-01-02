// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/favicon/core/favicon_url.h` and `.cc`: a favicon URL with its
//! icon type and sizes.

use components_prefs_s2::favicon_types::IconType;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;

/// `favicon::FaviconURL`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaviconUrl {
    /// `icon_url`: the URL of the icon.
    pub icon_url: GURL,
    /// `icon_type`.
    pub icon_type: IconType,
    /// `icon_sizes`: the sizes listed for the icon, in order.
    pub icon_sizes: Vec<Size>,
}

impl FaviconUrl {
    /// `FaviconURL(const GURL& url, IconType type, const std::vector<gfx::Size>& sizes)`.
    pub fn new(url: GURL, icon_type: IconType, icon_sizes: Vec<Size>) -> FaviconUrl {
        FaviconUrl {
            icon_url: url,
            icon_type,
            icon_sizes,
        }
    }
}

/// `FaviconURL()`: an empty URL with type `kInvalid` and no sizes.
impl Default for FaviconUrl {
    fn default() -> FaviconUrl {
        FaviconUrl {
            icon_url: GURL::default(),
            icon_type: IconType::Invalid,
            icon_sizes: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid_and_empty() {
        let url = FaviconUrl::default();
        assert_eq!(url.icon_type, IconType::Invalid);
        assert!(url.icon_sizes.is_empty());
        assert!(url.icon_url.is_empty());
    }

    #[test]
    fn constructor_keeps_fields_in_order() {
        let sizes = vec![Size::new(16, 16), Size::new(32, 32)];
        let url = url_parse_s1::gurl("https://example.com/icon.png");
        let favicon = FaviconUrl::new(url.clone(), IconType::TouchIcon, sizes.clone());
        assert!(favicon.icon_url == url);
        assert_eq!(favicon.icon_type, IconType::TouchIcon);
        assert_eq!(favicon.icon_sizes, sizes);
        let copy = favicon.clone();
        assert_eq!(copy, favicon);
    }
}
