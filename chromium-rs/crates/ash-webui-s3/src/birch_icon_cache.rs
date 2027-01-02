// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/birch/birch_icon_cache.{h,cc}`: an LRU cache of the icons of the birch
//! bar, keyed by URL.
//!
//! The C++ uses `base::LRUCache`. This is a small local version of the part it
//! uses: `Get` makes the entry the most recent one, `Put` replaces or adds the
//! entry as the most recent one and evicts the least recent one when the
//! cache is full.

use std::collections::VecDeque;

use ui_gfx_s1::image_skia::ImageSkia;

/// `BirchIconCache::kMaxCacheSize`: the number of icons kept in memory.
pub const MAX_CACHE_SIZE: usize = 20;

/// `ash::BirchIconCache`.
pub struct BirchIconCache {
    /// Entries from the most recent (front) to the least recent (back).
    cache: VecDeque<(String, ImageSkia)>,
}

impl Default for BirchIconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl BirchIconCache {
    pub fn new() -> Self {
        Self {
            cache: VecDeque::new(),
        }
    }

    /// Gets an icon by URL. If the icon is not in the cache a null image is
    /// returned. A found entry becomes the most recent one.
    pub fn get(&mut self, url: &str) -> ImageSkia {
        match self.cache.iter().position(|(key, _)| key == url) {
            Some(index) => {
                if let Some(entry) = self.cache.remove(index) {
                    let icon = entry.1.clone();
                    self.cache.push_front(entry);
                    icon
                } else {
                    ImageSkia::default()
                }
            }
            None => ImageSkia::default(),
        }
    }

    /// Adds or replaces an image in the cache. The entry becomes the most
    /// recent one.
    pub fn put(&mut self, url: &str, icon: &ImageSkia) {
        if let Some(index) = self.cache.iter().position(|(key, _)| key == url) {
            self.cache.remove(index);
        }
        self.cache.push_front((url.to_owned(), icon.clone()));
        while self.cache.len() > MAX_CACHE_SIZE {
            self.cache.pop_back();
        }
    }

    /// Clears all cached icons.
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// `size_for_test()`.
    pub fn size_for_test(&self) -> usize {
        self.cache.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::skia::{Bitmap, ImageInfo};

    /// `gfx::test::CreateImageSkia`: a new image of `width` by `width` pixels.
    fn create_image_skia(width: i32) -> ImageSkia {
        let bitmap = Bitmap::new(ImageInfo::n32_premul(width, width)).unwrap();
        ImageSkia::create_from_1x_bitmap(bitmap).unwrap()
    }

    fn make_key(index: usize) -> String {
        format!("https://example.com/icon/{index}")
    }

    #[test]
    fn not_found() {
        let mut cache = BirchIconCache::new();
        assert!(cache.get("not-present").is_null());
    }

    #[test]
    fn found() {
        let mut cache = BirchIconCache::new();
        let input_icon = create_image_skia(16);
        cache.put("key", &input_icon);
        let output_icon = cache.get("key");
        assert!(!output_icon.is_null());
        assert!(input_icon.backed_by_same_object_as(&output_icon));
    }

    #[test]
    fn evicts_least_recently_used_icons_beyond_max_capacity() {
        let mut cache = BirchIconCache::new();
        for i in 0..MAX_CACHE_SIZE {
            cache.put(&make_key(i), &create_image_skia(16));
        }
        assert_eq!(cache.size_for_test(), MAX_CACHE_SIZE);
        // Accessing entry 0 promotes it to most-recently-used.
        assert!(!cache.get(&make_key(0)).is_null());
        // Adding one more entry beyond capacity should evict entry 1 (LRU).
        cache.put(&make_key(MAX_CACHE_SIZE), &create_image_skia(16));
        assert_eq!(cache.size_for_test(), MAX_CACHE_SIZE);
        assert!(cache.get(&make_key(1)).is_null());
        assert!(!cache.get(&make_key(0)).is_null());
        assert!(!cache.get(&make_key(MAX_CACHE_SIZE)).is_null());
    }

    #[test]
    fn clear() {
        let mut cache = BirchIconCache::new();
        cache.put("key", &create_image_skia(16));
        assert_eq!(cache.size_for_test(), 1);
        cache.clear();
        assert_eq!(cache.size_for_test(), 0);
        assert!(cache.get("key").is_null());
    }
}
