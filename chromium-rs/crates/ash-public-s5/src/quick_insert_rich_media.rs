// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_insert/quick_insert_rich_media.h` and `.cc`: the media that a
//! Quick Insert item carries.

use std::path::PathBuf;

use chromium_base::strings::base64_encode;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;

/// `ash::QuickInsertTextMedia`. The text is UTF-16, as `std::u16string`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickInsertTextMedia {
    pub text: Vec<u16>,
}

impl QuickInsertTextMedia {
    /// `QuickInsertTextMedia(std::u16string text)`.
    pub fn from_utf16(text: Vec<u16>) -> Self {
        Self { text }
    }

    /// `QuickInsertTextMedia(std::string_view text)`: the UTF-8 text is
    /// converted to UTF-16. A `&str` cannot hold invalid UTF-8, so the caller
    /// converts such bytes before the call.
    pub fn from_utf8(text: &str) -> Self {
        Self {
            text: text.encode_utf16().collect(),
        }
    }
}

/// `ash::QuickInsertImageMedia`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickInsertImageMedia {
    pub url: GURL,
    /// `None` if the dimensions are unknown.
    pub dimensions: Option<Size>,
    pub content_description: Vec<u16>,
}

impl QuickInsertImageMedia {
    /// `QuickInsertImageMedia(base::span<const uint8_t> png)`: the image is
    /// given as a `data:` URL of the base64 of the PNG bytes.
    pub fn from_png(png: &[u8]) -> Self {
        let spec = format!("data:image/png;base64,{}", base64_encode(png));
        Self {
            url: url_parse_s1::gurl(&spec),
            dimensions: None,
            content_description: Vec::new(),
        }
    }

    /// `QuickInsertImageMedia(GURL url, dimensions, content_description)`.
    pub fn new(url: GURL, dimensions: Option<Size>, content_description: Vec<u16>) -> Self {
        Self {
            url,
            dimensions,
            content_description,
        }
    }
}

/// `ash::QuickInsertLinkMedia`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickInsertLinkMedia {
    pub url: GURL,
    pub title: String,
}

impl QuickInsertLinkMedia {
    pub fn new(url: GURL, title: String) -> Self {
        Self { url, title }
    }
}

/// `ash::QuickInsertLocalFileMedia`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickInsertLocalFileMedia {
    pub path: PathBuf,
}

impl QuickInsertLocalFileMedia {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

/// `ash::QuickInsertRichMedia`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickInsertRichMedia {
    Text(QuickInsertTextMedia),
    Image(QuickInsertImageMedia),
    Link(QuickInsertLinkMedia),
    LocalFile(QuickInsertLocalFileMedia),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_utf8_is_utf16() {
        let text = QuickInsertTextMedia::from_utf8("a\u{1F600}");
        assert_eq!(text.text, "a\u{1F600}".encode_utf16().collect::<Vec<u16>>());
    }

    #[test]
    fn png_becomes_a_data_url() {
        let image = QuickInsertImageMedia::from_png(&[0x89, 0x50]);
        assert_eq!(image.url.spec(), &b"data:image/png;base64,iVA="[..]);
        assert_eq!(image.dimensions, None);
        assert!(image.content_description.is_empty());
    }
}
