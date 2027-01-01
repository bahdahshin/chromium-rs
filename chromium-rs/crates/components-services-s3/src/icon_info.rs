// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/icon_info.h` and
//! `icon_info.cc`.

use chromium_base::value::{Dict, Value};
use url_s2::gurl::GURL;

/// `IconInfo::SquareSizePx`.
pub type SquareSizePx = i32;

/// Equivalent to `blink::mojom::ManifestImageResource_Purpose`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Purpose {
    #[default]
    Any = 0,
    Monochrome = 1,
    Maskable = 2,
}

/// The purpose names of `kPurposeStrings`, by value.
const PURPOSE_STRINGS: [&str; 3] = ["kAny", "kMonochrome", "kMaskable"];

/// Info about an icon, without the image itself. There is one instance for
/// each combination of URL, size and purpose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconInfo {
    /// The source URL of the icon. Several icons can share one source URL.
    pub url: GURL,
    /// The nominal size of the icon, if known.
    pub square_size_px: Option<SquareSizePx>,
    /// The purpose of this icon.
    pub purpose: Purpose,
}

impl IconInfo {
    /// `IconInfo(const GURL& url, SquareSizePx size)`.
    pub fn new(url: GURL, size: SquareSizePx) -> Self {
        Self {
            url,
            square_size_px: Some(size),
            purpose: Purpose::Any,
        }
    }

    /// `IconInfo::AsDebugValue`: a dictionary with the keys `url`,
    /// `square_size_px` (an int, or null) and `purpose`.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        // GURL specs are canonical ASCII, so the conversion loses nothing.
        root.insert(
            "url".to_owned(),
            Value::String(String::from_utf8_lossy(self.url.spec()).into_owned()),
        );
        root.insert(
            "square_size_px".to_owned(),
            self.square_size_px.map_or(Value::Null, Value::Int),
        );
        root.insert(
            "purpose".to_owned(),
            Value::String(PURPOSE_STRINGS[self.purpose as usize].to_owned()),
        );
        Value::Dict(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_value_has_url_size_and_purpose() {
        let mut info = IconInfo::new(url_parse_s1::gurl("https://a.com/icon.png"), 64);
        info.purpose = Purpose::Maskable;
        let value = info.as_debug_value();
        let dict = value.as_dict();
        assert!(dict.is_some_and(|dict| {
            dict.get("url") == Some(&Value::String("https://a.com/icon.png".to_owned()))
                && dict.get("square_size_px") == Some(&Value::Int(64))
                && dict.get("purpose") == Some(&Value::String("kMaskable".to_owned()))
        }));
    }

    #[test]
    fn default_has_no_size_and_any_purpose() {
        let info = IconInfo::default();
        let value = info.as_debug_value();
        assert!(value.as_dict().is_some_and(|dict| {
            dict.get("square_size_px") == Some(&Value::Null)
                && dict.get("purpose") == Some(&Value::String("kAny".to_owned()))
        }));
        assert_eq!(info, IconInfo::default());
    }
}
