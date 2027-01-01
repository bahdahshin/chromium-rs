// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/image_fetcher/core/cache/proto/cached_image_metadata.proto`.
//!
//! `chromium-proto` does not generate this message, so its accessors are
//! written here with the fields and the defaults of the `.proto`. Every field
//! is `optional` in the file. A getter of an unset field returns the default
//! of the type, and `has_*` tells whether the field was set.

/// `image_fetcher::CacheStrategy`. The default is `BEST_EFFORT`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum CacheStrategy {
    #[default]
    BestEffort = 0,
    HoldUntilExpired = 1,
}

/// `image_fetcher::CachedImageMetadataProto`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CachedImageMetadataProto {
    key: Vec<u8>,
    creation_time: i64,
    last_used_time: i64,
    data_size: i64,
    needs_transcoding: bool,
    cache_strategy: Option<CacheStrategy>,
    expiration_interval: Option<i64>,
}

impl CachedImageMetadataProto {
    /// `key()`. The key is the URL of the source image, which is bytes.
    pub fn key(&self) -> &[u8] {
        &self.key
    }

    /// `set_key()`.
    pub fn set_key(&mut self, key: Vec<u8>) {
        self.key = key;
    }

    /// `creation_time()`, in microseconds since the origin of the database.
    pub fn creation_time(&self) -> i64 {
        self.creation_time
    }

    /// `set_creation_time()`.
    pub fn set_creation_time(&mut self, creation_time: i64) {
        self.creation_time = creation_time;
    }

    /// `last_used_time()`, in microseconds since the origin of the database.
    pub fn last_used_time(&self) -> i64 {
        self.last_used_time
    }

    /// `set_last_used_time()`.
    pub fn set_last_used_time(&mut self, last_used_time: i64) {
        self.last_used_time = last_used_time;
    }

    /// `data_size()`.
    pub fn data_size(&self) -> i64 {
        self.data_size
    }

    /// `set_data_size()`.
    pub fn set_data_size(&mut self, data_size: i64) {
        self.data_size = data_size;
    }

    /// `needs_transcoding()`.
    pub fn needs_transcoding(&self) -> bool {
        self.needs_transcoding
    }

    /// `set_needs_transcoding()`.
    pub fn set_needs_transcoding(&mut self, needs_transcoding: bool) {
        self.needs_transcoding = needs_transcoding;
    }

    /// `cache_strategy()`. An unset strategy reads as `BEST_EFFORT`.
    pub fn cache_strategy(&self) -> CacheStrategy {
        self.cache_strategy.unwrap_or_default()
    }

    /// `has_cache_strategy()`.
    pub fn has_cache_strategy(&self) -> bool {
        self.cache_strategy.is_some()
    }

    /// `set_cache_strategy()`.
    pub fn set_cache_strategy(&mut self, cache_strategy: CacheStrategy) {
        self.cache_strategy = Some(cache_strategy);
    }

    /// `expiration_interval()`, in microseconds. An unset interval reads as 0.
    pub fn expiration_interval(&self) -> i64 {
        self.expiration_interval.unwrap_or(0)
    }

    /// `has_expiration_interval()`.
    pub fn has_expiration_interval(&self) -> bool {
        self.expiration_interval.is_some()
    }

    /// `set_expiration_interval()`, in microseconds.
    pub fn set_expiration_interval(&mut self, expiration_interval: i64) {
        self.expiration_interval = Some(expiration_interval);
    }
}
