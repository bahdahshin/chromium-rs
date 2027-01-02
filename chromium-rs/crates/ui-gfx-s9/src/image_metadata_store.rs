// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/image_fetcher/core/cache/image_metadata_store.h`: the interface
//! of the store of image metadata. The C++ class is pure virtual apart from
//! `EvictImageMetadata` without a byte limit, so it is a trait with a default
//! method for that overload.
//!
//! `M` is the metadata type that the store loads, as in `ImageMetadataCallback`.

use chromium_base::time::Time;
use components_download_s2::image_store_types::{
    CacheOption, ExpirationInterval, ImageMetadataCallback, KeysCallback, StoreKeysCallback,
};

/// `image_fetcher::ImageMetadataStore`.
pub trait ImageMetadataStore<M> {
    /// `Initialize(callback)`. Calls made before the initialization has
    /// completed are ignored, as the C++ says.
    fn initialize(&mut self, callback: Box<dyn FnOnce()>);

    /// `IsInitialized()`: true if the initialization finished successfully.
    fn is_initialized(&mut self) -> bool;

    /// `LoadImageMetadata(key, callback)`.
    fn load_image_metadata(&mut self, key: &[u8], callback: ImageMetadataCallback<M>);

    /// `SaveImageMetadata(key, data_size, needs_transcoding, expiration_interval)`.
    fn save_image_metadata(
        &mut self,
        key: &[u8],
        data_size: usize,
        needs_transcoding: bool,
        expiration_interval: ExpirationInterval,
    );

    /// `DeleteImageMetadata(key)`.
    fn delete_image_metadata(&mut self, key: &[u8]);

    /// `UpdateImageMetadata(key)`: updates `last_used_time` if the key exists.
    fn update_image_metadata(&mut self, key: &[u8]);

    /// `GetAllKeys(callback)`. The callback gets no list if enumeration fails.
    fn get_all_keys(&mut self, callback: StoreKeysCallback);

    /// `GetEstimatedSize(cache_option)`: the total size of the metadata for a
    /// cache option, possibly incorrect.
    fn get_estimated_size(&mut self, cache_option: CacheOption) -> i64;

    /// `EvictImageMetadata(expiration_time, bytes_left, callback)`.
    fn evict_image_metadata(
        &mut self,
        expiration_time: Time,
        bytes_left: usize,
        callback: KeysCallback,
    );

    /// `EvictImageMetadata(expiration_time, callback)`: evicts without a byte
    /// limit, which is `size_t` maximum in the C++.
    fn evict_image_metadata_without_limit(
        &mut self,
        expiration_time: Time,
        callback: KeysCallback,
    ) {
        self.evict_image_metadata(expiration_time, usize::MAX, callback);
    }
}
