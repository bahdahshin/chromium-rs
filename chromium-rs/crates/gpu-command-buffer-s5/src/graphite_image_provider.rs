// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::GraphiteImageProvider`: caches Graphite images of Skia images, up to
//! a size in bytes, and drops the ones that were not used for a while.
//!
//! Skia, `SkTiledImageUtils` and the Graphite recorder are not ported, so
//! [`GraphiteImageBackend`] stands for the calls that this file makes to them.
//! The cache is `base::LRUCache` with no automatic eviction, and it is written
//! here in the part that this file uses.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// The UMA histogram of the cache hits.
pub const HIT_IN_CACHE_HISTOGRAM: &str = "Gpu.Graphite.GraphiteImageProviderAccessHitInCache";

/// `SkImage::RequiredProperties`. This file only uses the mipmap flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RequiredProperties {
    pub mipmapped: bool,
}

/// The calls that the cache makes to Skia and Graphite.
pub trait GraphiteImageBackend {
    /// `skgpu::graphite::Recorder`.
    type Recorder;
    /// The source `SkImage`, which the C++ passes by pointer.
    type SourceImage;
    /// The Graphite image that `sk_sp<SkImage>` holds. Cloning shares it.
    type Image: Clone;

    /// `SkTiledImageUtils::GetImageKeyValues`, which fills
    /// `kNumImageKeyValues` values. Keys are compared as sequences of these
    /// values.
    fn image_key_values(image: &Self::SourceImage) -> Vec<u32>;

    /// `textureSize()` of a Graphite image, in bytes.
    fn texture_size(image: &Self::Image) -> usize;

    /// `SkImages::TextureFromImage`. `None` is a null image.
    fn texture_from_image(
        recorder: &mut Self::Recorder,
        image: &Self::SourceImage,
        required_props: RequiredProperties,
    ) -> Option<Self::Image>;
}

/// `GraphiteImageProvider::ImageKey`: the key values of the source image and
/// the required properties. The derived order compares the values first, as the
/// C++ `std::tie` does.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ImageKey {
    values: Vec<u32>,
    required_properties: RequiredProperties,
}

impl ImageKey {
    /// `ImageKey::ImageKey`.
    fn new<B: GraphiteImageBackend>(
        image: &B::SourceImage,
        required_properties: RequiredProperties,
    ) -> Self {
        Self {
            values: B::image_key_values(image),
            required_properties,
        }
    }
}

/// `GraphiteImageProvider::ImageHolder`: a cached image and when it was last
/// used.
#[derive(Clone, Debug)]
struct ImageHolder<I> {
    image: I,
    last_use_time: TimeTicks,
}

impl<I> ImageHolder<I> {
    /// `ImageHolder::ImageHolder`. The C++ reads the time itself. Here the
    /// caller passes it.
    fn new(image: I, last_use_time: TimeTicks) -> Self {
        Self {
            image,
            last_use_time,
        }
    }
}

/// `base::LRUCache` with `NO_AUTO_EVICT`. `get` makes an entry the most
/// recently used, and `put` adds one there. The least recently used entry is
/// the one that `rbegin()` gives in C++.
#[derive(Debug)]
struct LruCache<K: Ord + Clone, V> {
    entries: BTreeMap<K, (u64, V)>,
    order: BTreeMap<u64, K>,
    next_stamp: u64,
}

impl<K: Ord + Clone, V> LruCache<K, V> {
    fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            order: BTreeMap::new(),
            next_stamp: 0,
        }
    }

    fn stamp(&mut self) -> u64 {
        let stamp = self.next_stamp;
        self.next_stamp += 1;
        stamp
    }

    /// `Get`: moves the entry to the front, and returns it.
    fn get(&mut self, key: &K) -> Option<&mut V> {
        let stamp = self.stamp();
        let (old_stamp, _) = self.entries.get(key)?;
        let old_stamp = *old_stamp;
        self.order.remove(&old_stamp);
        self.order.insert(stamp, key.clone());
        let entry = self.entries.get_mut(key)?;
        entry.0 = stamp;
        Some(&mut entry.1)
    }

    /// `Put`: adds the entry at the front, or replaces the value of an entry
    /// that has the same key.
    fn put(&mut self, key: K, value: V) {
        let stamp = self.stamp();
        if let Some((old_stamp, old_value)) = self.entries.get_mut(&key) {
            self.order.remove(old_stamp);
            *old_value = value;
            *old_stamp = stamp;
        } else {
            self.entries.insert(key.clone(), (stamp, value));
        }
        self.order.insert(stamp, key);
    }

    /// The least recently used entry, which `rbegin()` gives in C++.
    fn least_recent(&self) -> Option<(&K, &V)> {
        let (_, key) = self.order.iter().next()?;
        let (_, value) = self.entries.get(key)?;
        Some((key, value))
    }

    /// `Erase` of the least recently used entry, given its key.
    fn erase(&mut self, key: &K) {
        if let Some((stamp, _)) = self.entries.remove(key) {
            self.order.remove(&stamp);
        }
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// `gpu::GraphiteImageProvider`.
pub struct GraphiteImageProvider<B: GraphiteImageBackend> {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    cache: LruCache<ImageKey, ImageHolder<B::Image>>,
    /// The current size of the cache in bytes.
    current_cache_bytes: usize,
    /// The preferred maximum size of the cache in bytes. A single image larger
    /// than this is kept in the cache alone.
    preferred_max_cache_bytes: usize,
}

impl<B: GraphiteImageBackend> GraphiteImageProvider<B> {
    /// `GraphiteImageProvider::GraphiteImageProvider`.
    ///
    /// The clock stands for `base::TimeTicks::Now()`, and `histograms` for the
    /// UMA histograms.
    ///
    /// # Panics
    ///
    /// Panics if `max_cache_bytes` is zero, as the C++ `CHECK` does.
    pub fn new(max_cache_bytes: usize, clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        assert!(max_cache_bytes != 0, "the cache must have a size");
        Self {
            clock,
            histograms,
            cache: LruCache::new(),
            current_cache_bytes: 0,
            preferred_max_cache_bytes: max_cache_bytes,
        }
    }

    /// `GraphiteImageProvider::findOrCreate`. Returns the cached image, or a
    /// new one, or `None` when Skia cannot make the image.
    ///
    /// # Panics
    ///
    /// Panics if the cache is larger than its maximum after an insert, which
    /// the C++ `CHECK` reports.
    pub fn find_or_create(
        &mut self,
        recorder: &mut B::Recorder,
        image: &B::SourceImage,
        required_props: RequiredProperties,
    ) -> Option<B::Image> {
        // A mipmapped image can be used when no mipmaps are required.
        if !required_props.mipmapped {
            let mipmapped_props = RequiredProperties { mipmapped: true };
            let mipmapped_key = ImageKey::new::<B>(image, mipmapped_props);
            let now = self.clock.now_ticks();
            if let Some(result) = self.cache.get(&mipmapped_key) {
                result.last_use_time = now;
                return Some(result.image.clone());
            }
        }

        let key = ImageKey::new::<B>(image, required_props);

        // Return the entry when it is in the cache.
        let now = self.clock.now_ticks();
        let cached = self.cache.get(&key).map(|entry| {
            entry.last_use_time = now;
            entry.image.clone()
        });
        self.histograms
            .record(HIT_IN_CACHE_HISTOGRAM, i64::from(cached.is_some()));
        if let Some(image) = cached {
            return Some(image);
        }

        // Make a Graphite image of `image`.
        let new_image = B::texture_from_image(recorder, image, required_props)?;

        // Add the new image to the cache.
        let new_image_bytes = B::texture_size(&new_image);
        self.purge_cache_if_necessary_to_allow_for_new_image(new_image_bytes);
        let now = self.clock.now_ticks();
        self.cache
            .put(key, ImageHolder::new(new_image.clone(), now));

        // The cache must not be over its maximum, unless the new image is alone
        // in it.
        self.current_cache_bytes = self.current_cache_bytes.wrapping_add(new_image_bytes);
        assert!(
            self.current_cache_bytes <= self.preferred_max_cache_bytes
                || self.current_cache_bytes == new_image_bytes
        );

        Some(new_image)
    }

    /// `PurgeCacheIfNecessaryToAllowForNewImage`: makes room for `new_bytes`.
    fn purge_cache_if_necessary_to_allow_for_new_image(&mut self, new_bytes: usize) {
        // An image larger than the maximum empties the cache.
        if new_bytes > self.preferred_max_cache_bytes {
            self.clear_image_cache();
            return;
        }

        // Remove the least recently used entries until the new image fits.
        while self.current_cache_bytes.wrapping_add(new_bytes) > self.preferred_max_cache_bytes {
            assert!(
                !self.cache.is_empty(),
                "the image cache is empty but still too large"
            );
            let Some((key, holder)) = self.cache.least_recent() else {
                break;
            };
            let key = key.clone();
            let size = B::texture_size(&holder.image);
            self.current_cache_bytes = self.current_cache_bytes.wrapping_sub(size);
            self.cache.erase(&key);
        }
    }

    /// `PurgeImagesNotUsedSince`: removes the least recently used images that
    /// were last used more than `last_use_delta` ago.
    pub fn purge_images_not_used_since(&mut self, last_use_delta: TimeDelta) {
        let now = self.clock.now_ticks();
        while let Some((key, holder)) = self.cache.least_recent() {
            if holder.last_use_time + last_use_delta >= now {
                break;
            }
            let key = key.clone();
            let size = B::texture_size(&holder.image);
            self.current_cache_bytes = self.current_cache_bytes.wrapping_sub(size);
            self.cache.erase(&key);
        }
    }

    /// `ClearImageCache`.
    pub fn clear_image_cache(&mut self) {
        self.cache.clear();
        self.current_cache_bytes = 0;
    }

    /// `CurrentSizeInBytes`.
    pub fn current_size_in_bytes(&self) -> usize {
        self.current_cache_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// A source image with a key and a size.
    #[derive(Clone, Debug)]
    struct Source {
        key: u32,
        bytes: usize,
    }

    /// A Graphite image: its size is the size of the source.
    #[derive(Clone, Debug)]
    struct Graphite(usize);

    struct Fake;

    impl GraphiteImageBackend for Fake {
        type Recorder = u32;
        type SourceImage = Source;
        type Image = Rc<Graphite>;

        fn image_key_values(image: &Source) -> Vec<u32> {
            vec![image.key, 0, 0]
        }

        fn texture_size(image: &Rc<Graphite>) -> usize {
            image.0
        }

        fn texture_from_image(
            recorder: &mut u32,
            image: &Source,
            _required_props: RequiredProperties,
        ) -> Option<Rc<Graphite>> {
            *recorder += 1;
            Some(Rc::new(Graphite(image.bytes)))
        }
    }

    impl GraphiteImageProvider<Fake> {
        /// Whether the cache holds no images.
        fn is_empty(&self) -> bool {
            self.cache.is_empty()
        }
    }

    fn source(key: u32, bytes: usize) -> Source {
        Source { key, bytes }
    }

    fn make_provider(max: usize) -> (GraphiteImageProvider<Fake>, TestClock, Histograms) {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let provider = GraphiteImageProvider::new(max, Rc::new(clock.clone()), histograms.clone());
        (provider, clock, histograms)
    }

    #[test]
    fn creates_once_then_hits_the_cache() {
        let (mut provider, _, histograms) = make_provider(100);
        let mut recorder = 0;
        let image = source(1, 10);
        let props = RequiredProperties::default();
        let first = provider.find_or_create(&mut recorder, &image, props);
        let second = provider.find_or_create(&mut recorder, &image, props);
        assert!(first.is_some() && second.is_some());
        assert_eq!(recorder, 1);
        assert_eq!(provider.current_size_in_bytes(), 10);
        assert_eq!(histograms.count(HIT_IN_CACHE_HISTOGRAM, 0), 1);
        assert_eq!(histograms.count(HIT_IN_CACHE_HISTOGRAM, 1), 1);
    }

    #[test]
    fn mipmapped_image_serves_a_request_without_mipmaps() {
        let (mut provider, _, _) = make_provider(100);
        let mut recorder = 0;
        let image = source(2, 10);
        let mipmapped = RequiredProperties { mipmapped: true };
        provider.find_or_create(&mut recorder, &image, mipmapped);
        provider.find_or_create(&mut recorder, &image, RequiredProperties::default());
        assert_eq!(recorder, 1);
    }

    #[test]
    fn evicts_least_recently_used_to_fit() {
        let (mut provider, _, _) = make_provider(30);
        let mut recorder = 0;
        let props = RequiredProperties::default();
        provider.find_or_create(&mut recorder, &source(1, 10), props);
        provider.find_or_create(&mut recorder, &source(2, 10), props);
        provider.find_or_create(&mut recorder, &source(3, 10), props);
        // Use image 1 again, so image 2 is the least recently used.
        provider.find_or_create(&mut recorder, &source(1, 10), props);
        provider.find_or_create(&mut recorder, &source(4, 10), props);
        assert_eq!(provider.current_size_in_bytes(), 30);
        assert_eq!(recorder, 4);
        // Image 2 was evicted, so it is created again.
        provider.find_or_create(&mut recorder, &source(2, 10), props);
        assert_eq!(recorder, 5);
    }

    #[test]
    fn oversized_image_empties_the_cache_and_is_kept_alone() {
        let (mut provider, _, _) = make_provider(20);
        let mut recorder = 0;
        let props = RequiredProperties::default();
        provider.find_or_create(&mut recorder, &source(1, 5), props);
        provider.find_or_create(&mut recorder, &source(2, 50), props);
        assert_eq!(provider.current_size_in_bytes(), 50);
        provider.find_or_create(&mut recorder, &source(2, 50), props);
        assert_eq!(recorder, 2);
    }

    #[test]
    fn purges_images_not_used_since_a_delta() {
        let (mut provider, clock, _) = make_provider(100);
        let mut recorder = 0;
        let props = RequiredProperties::default();
        provider.find_or_create(&mut recorder, &source(1, 10), props);
        clock.advance(TimeDelta::from_secs(10));
        provider.find_or_create(&mut recorder, &source(2, 10), props);
        clock.advance(TimeDelta::from_secs(10));
        provider.purge_images_not_used_since(TimeDelta::from_secs(15));
        // Image 1 was last used 20 seconds ago, image 2 10 seconds ago.
        assert_eq!(provider.current_size_in_bytes(), 10);
        provider.purge_images_not_used_since(TimeDelta::from_secs(5));
        assert_eq!(provider.current_size_in_bytes(), 0);
        assert!(provider.is_empty());
    }

    #[test]
    fn clear_image_cache_resets_the_size() {
        let (mut provider, _, _) = make_provider(100);
        let mut recorder = 0;
        provider.find_or_create(&mut recorder, &source(1, 10), RequiredProperties::default());
        provider.clear_image_cache();
        assert_eq!(provider.current_size_in_bytes(), 0);
        assert!(provider.is_empty());
    }

    #[test]
    #[should_panic]
    fn zero_maximum_is_a_check_failure() {
        let _ = make_provider(0);
    }
}
