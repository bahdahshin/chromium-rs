// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/icons/extension_icon_set.{h,cc}`.

use std::collections::{BTreeMap, BTreeSet};

/// `ExtensionIconSet::Match`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    /// The icon of exactly this size.
    Exactly,
    /// The smallest icon that is at least this size.
    Bigger,
    /// The largest icon that is at most this size.
    Smaller,
}

/// `ExtensionIconSet::IconMap`: the icon paths by size in pixels.
pub type IconMap = BTreeMap<i32, String>;

/// `ExtensionIconSet`: the icons of an extension.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionIconSet {
    map: IconMap,
    any: String,
}

impl ExtensionIconSet {
    /// `ExtensionIconSet()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `map()`: the icon paths by size.
    pub fn map(&self) -> &IconMap {
        &self.map
    }

    /// `empty()`: no sized icon and no size-independent icon.
    pub fn empty(&self) -> bool {
        self.map.is_empty() && self.any.is_empty()
    }

    /// `any()`: the size-independent icon path, or empty if unset.
    pub fn any(&self) -> &str {
        &self.any
    }

    /// `Clear()`: removes all icons from the set.
    pub fn clear(&mut self) {
        self.map.clear();
        self.any.clear();
    }

    /// `Add(size_in_px, path)`: sets the path for a size. An earlier path for
    /// the same size is replaced.
    ///
    /// The path must not be empty and must not start with `/`, as the C++
    /// `DCHECK` says.
    pub fn add(&mut self, size_in_px: i32, path: &str) {
        debug_assert!(!path.is_empty() && !path.starts_with('/'));
        self.map.insert(size_in_px, path.to_owned());
    }

    /// `SetAny(path)`: sets the size-independent icon path.
    ///
    /// The path must not be empty and must not start with `/`.
    pub fn set_any(&mut self, path: &str) {
        debug_assert!(!path.is_empty() && !path.starts_with('/'));
        self.any = path.to_owned();
    }

    /// `Get(size_in_px, match_type)`: the path of the icon that is found for the
    /// size. `any` is returned when nothing matches, and it is empty if unset.
    pub fn get(&self, size_in_px: i32, match_type: Match) -> &str {
        let found = match match_type {
            Match::Exactly => self.map.get(&size_in_px),
            // The largest size that is at most `size_in_px`.
            Match::Smaller => self
                .map
                .range(..=size_in_px)
                .next_back()
                .map(|(_, path)| path),
            Match::Bigger => self.map.range(size_in_px..).next().map(|(_, path)| path),
        };
        found.map_or(self.any.as_str(), String::as_str)
    }

    /// `ContainsPath(path)`: true if the set has this path, as a sized icon or
    /// as the size-independent icon.
    pub fn contains_path(&self, path: &str) -> bool {
        self.get_icon_size_from_path(path) != 0 || (!path.is_empty() && path == self.any)
    }

    /// `GetIconSizeFromPath(path)`: the size of the icon with this path, or 0
    /// if there is none.
    pub fn get_icon_size_from_path(&self, path: &str) -> i32 {
        if path.is_empty() {
            return 0;
        }
        debug_assert!(!path.starts_with('/'));
        self.map
            .iter()
            .find(|(_, entry)| entry.as_str() == path)
            .map_or(0, |(size, _)| *size)
    }

    /// `GetPaths(paths)`: adds the paths of all icons to `paths`.
    ///
    /// A `base::FilePath` is a byte string on POSIX, so the paths are added as
    /// their UTF-8 bytes. The paths are not checked, as in the C++.
    pub fn get_paths(&self, paths: &mut BTreeSet<Vec<u8>>) {
        for path in self.map.values() {
            paths.insert(path.as_bytes().to_vec());
        }
        if !self.any.is_empty() {
            paths.insert(self.any.as_bytes().to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use extensions_common_s1::constants::extension_misc::{
        EXTENSION_ICON_BITTY, EXTENSION_ICON_EXTRA_LARGE, EXTENSION_ICON_GIGANTOR,
        EXTENSION_ICON_INVALID, EXTENSION_ICON_LARGE, EXTENSION_ICON_MEDIUM, EXTENSION_ICON_SMALL,
        EXTENSION_ICON_SMALLISH,
    };

    #[test]
    fn basic() {
        let mut icons = ExtensionIconSet::new();
        assert_eq!("", icons.get(EXTENSION_ICON_LARGE, Match::Exactly));
        assert_eq!("", icons.get(EXTENSION_ICON_LARGE, Match::Bigger));
        assert_eq!("", icons.get(EXTENSION_ICON_LARGE, Match::Smaller));
        assert!(icons.map().is_empty());
        icons.add(EXTENSION_ICON_LARGE, "large.png");
        assert_eq!("large.png", icons.get(EXTENSION_ICON_LARGE, Match::Exactly));
        assert_eq!("large.png", icons.get(EXTENSION_ICON_LARGE, Match::Bigger));
        assert_eq!("large.png", icons.get(EXTENSION_ICON_LARGE, Match::Smaller));
        assert_eq!("large.png", icons.get(EXTENSION_ICON_MEDIUM, Match::Bigger));
        assert_eq!(
            "large.png",
            icons.get(EXTENSION_ICON_EXTRA_LARGE, Match::Smaller)
        );
        assert_eq!("large.png", icons.get(0, Match::Bigger));
        assert_eq!("", icons.get(EXTENSION_ICON_MEDIUM, Match::Smaller));
        assert_eq!("", icons.get(EXTENSION_ICON_EXTRA_LARGE, Match::Bigger));
        icons.add(EXTENSION_ICON_SMALLISH, "smallish.png");
        icons.add(EXTENSION_ICON_SMALL, "small.png");
        icons.add(EXTENSION_ICON_EXTRA_LARGE, "extra_large.png");
        assert_eq!("", icons.get(EXTENSION_ICON_MEDIUM, Match::Exactly));
        assert_eq!(
            "small.png",
            icons.get(EXTENSION_ICON_MEDIUM, Match::Smaller)
        );
        assert_eq!("large.png", icons.get(EXTENSION_ICON_MEDIUM, Match::Bigger));
        assert_eq!("", icons.get(EXTENSION_ICON_BITTY, Match::Smaller));
        assert_eq!("", icons.get(EXTENSION_ICON_GIGANTOR, Match::Bigger));
    }

    #[test]
    fn values() {
        let mut icons = ExtensionIconSet::new();
        assert!(!icons.contains_path("foo"));
        icons.add(EXTENSION_ICON_BITTY, "foo");
        icons.add(EXTENSION_ICON_GIGANTOR, "bar");
        assert!(icons.contains_path("foo"));
        assert!(icons.contains_path("bar"));
        assert!(!icons.contains_path("baz"));
        assert!(!icons.contains_path(""));
        icons.clear();
        assert!(!icons.contains_path("foo"));
    }

    #[test]
    fn find_size() {
        let mut icons = ExtensionIconSet::new();
        assert_eq!(EXTENSION_ICON_INVALID, icons.get_icon_size_from_path("foo"));
        icons.add(EXTENSION_ICON_BITTY, "foo");
        icons.add(EXTENSION_ICON_GIGANTOR, "bar");
        assert_eq!(EXTENSION_ICON_BITTY, icons.get_icon_size_from_path("foo"));
        assert_eq!(
            EXTENSION_ICON_GIGANTOR,
            icons.get_icon_size_from_path("bar")
        );
        assert_eq!(EXTENSION_ICON_INVALID, icons.get_icon_size_from_path("baz"));
        assert_eq!(EXTENSION_ICON_INVALID, icons.get_icon_size_from_path(""));
        icons.clear();
        assert_eq!(EXTENSION_ICON_INVALID, icons.get_icon_size_from_path("foo"));
    }

    // Tests that the "any" icon is used as a fallback for all match types.
    #[test]
    fn any_size() {
        let mut icons = ExtensionIconSet::new();
        icons.set_any("any.svg");
        assert!(!icons.empty());
        assert!(icons.map().is_empty());
        assert!(icons.contains_path("any.svg"));
        assert_eq!("any.svg", icons.get(EXTENSION_ICON_MEDIUM, Match::Exactly));
        assert_eq!("any.svg", icons.get(EXTENSION_ICON_MEDIUM, Match::Smaller));
        assert_eq!("any.svg", icons.get(EXTENSION_ICON_MEDIUM, Match::Bigger));
        icons.add(EXTENSION_ICON_LARGE, "large.svg");
        // A sized icon is preferred over "any" when it satisfies the query.
        assert_eq!("large.svg", icons.get(EXTENSION_ICON_LARGE, Match::Exactly));
        assert_eq!(
            "large.svg",
            icons.get(EXTENSION_ICON_EXTRA_LARGE, Match::Smaller)
        );
        // No sized icon is <= medium, so kSmaller falls back to "any".
        assert_eq!("any.svg", icons.get(EXTENSION_ICON_MEDIUM, Match::Smaller));
        let mut paths = BTreeSet::new();
        icons.get_paths(&mut paths);
        assert_eq!(2, paths.len());
        assert!(paths.contains("any.svg".as_bytes()));
        icons.clear();
        assert!(icons.empty());
        assert_eq!("", icons.get(EXTENSION_ICON_MEDIUM, Match::Exactly));
    }

    // Tests that a regular 512px icon isn't treated as an "any" fallback.
    #[test]
    fn gigantor_is_not_any() {
        let mut icons = ExtensionIconSet::new();
        icons.add(EXTENSION_ICON_GIGANTOR, "512.png");
        assert_eq!("", icons.get(EXTENSION_ICON_MEDIUM, Match::Exactly));
        assert_eq!("", icons.get(EXTENSION_ICON_MEDIUM, Match::Smaller));
        assert_eq!("512.png", icons.get(EXTENSION_ICON_MEDIUM, Match::Bigger));
    }
}
