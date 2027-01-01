// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/file_system_provider/icon_set.{h,cc}`.

use std::collections::BTreeMap;

use url_s2::gurl::GURL;

/// `IconSet::IconSize`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IconSize {
    Size16x16,
    Size32x32,
}

impl IconSize {
    /// `IconSize::kMaxValue`.
    pub const MAX_VALUE: IconSize = IconSize::Size32x32;

    /// Every size, from the smallest to `MAX_VALUE`.
    pub const ALL: [IconSize; 2] = [IconSize::Size16x16, IconSize::Size32x32];
}

/// A set of icon URLs, one per size.
#[derive(Clone, Debug, Default)]
pub struct IconSet {
    icons: BTreeMap<IconSize, GURL>,
}

impl IconSet {
    /// Sets an icon URL. If already set, it is replaced.
    pub fn set_icon(&mut self, size: IconSize, icon_url: GURL) {
        self.icons.insert(size, icon_url);
    }

    /// Checks if the set contains an icon of the specified size.
    pub fn has_icon(&self, size: IconSize) -> bool {
        self.icons.contains_key(&size)
    }

    /// Gets the icon URL for the exact size, or the empty URL.
    pub fn get_icon(&self, size: IconSize) -> &GURL {
        match self.icons.get(&size) {
            Some(icon) => icon,
            None => GURL::empty_gurl(),
        }
    }
}

impl PartialEq for IconSet {
    /// Each size exists in both sets or in neither, and the URLs are equal.
    /// `GURL` equality compares the spec.
    fn eq(&self, other: &Self) -> bool {
        IconSize::ALL.iter().all(|&size| {
            self.has_icon(size) == other.has_icon(size)
                && (!self.has_icon(size)
                    || self.get_icon(size).spec() == other.get_icon(size).spec())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> GURL {
        url_parse_s1::gurl(text)
    }

    #[test]
    fn set_get_and_has() {
        let mut set = IconSet::default();
        assert!(!set.has_icon(IconSize::Size16x16));
        assert!(!set.get_icon(IconSize::Size16x16).is_valid());
        set.set_icon(IconSize::Size16x16, url("https://a.com/16.png"));
        assert!(set.has_icon(IconSize::Size16x16));
        assert!(!set.has_icon(IconSize::Size32x32));
        assert_eq!(
            set.get_icon(IconSize::Size16x16).spec(),
            b"https://a.com/16.png"
        );
        set.set_icon(IconSize::Size16x16, url("https://a.com/other.png"));
        assert_eq!(
            set.get_icon(IconSize::Size16x16).spec(),
            b"https://a.com/other.png"
        );
    }

    #[test]
    fn equality() {
        let mut a = IconSet::default();
        let mut b = IconSet::default();
        assert!(a == b);
        a.set_icon(IconSize::Size32x32, url("https://a.com/32.png"));
        assert!(a != b);
        b.set_icon(IconSize::Size32x32, url("https://a.com/32.png"));
        assert!(a == b);
        b.set_icon(IconSize::Size32x32, url("https://b.com/32.png"));
        assert!(a != b);
        assert!(a != IconSet::default());
    }
}
