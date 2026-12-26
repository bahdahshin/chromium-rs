// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/http_auth_cache_proxy_copier.{h,cc}`.
//!
//! The C++ `DLOG(ERROR)` for an unknown key is left out.

use std::collections::BTreeMap;

use chromium_base::token::{SystemRandom, UnguessableToken};
use net_http_s8::http_auth_cache::HttpAuthCache;

/// `network::HttpAuthCacheProxyCopier`: keeps the proxy entries of an
/// `HttpAuthCache` between two uses, so that they can be copied into another
/// cache.
#[derive(Default)]
pub struct HttpAuthCacheProxyCopier {
    caches: BTreeMap<UnguessableToken, HttpAuthCache>,
}

impl HttpAuthCacheProxyCopier {
    /// `SaveHttpAuthCache`: saves the proxy entries of `cache` and returns the
    /// key that `load_http_auth_cache` takes.
    pub fn save_http_auth_cache(&mut self, cache: &HttpAuthCache) -> UnguessableToken {
        let key = UnguessableToken::create(&SystemRandom);
        let is_new = !self.caches.contains_key(&key);
        // It does not matter what value is passed here, because these caches
        // are only used for copying proxy entries, not server entries.
        let saved = self
            .caches
            .entry(key)
            .or_insert_with(|| HttpAuthCache::new(true));
        debug_assert!(is_new, "the key of a saved HttpAuthCache is not unique");
        saved.copy_proxy_entries_from(cache);
        key
    }

    /// `LoadHttpAuthCache`: copies the proxy entries that were saved under
    /// `key` into `cache`, and deletes the saved cache. An unknown key does
    /// nothing.
    pub fn load_http_auth_cache(&mut self, key: &UnguessableToken, cache: &mut HttpAuthCache) {
        if let Some(saved) = self.caches.remove(key) {
            cache.copy_proxy_entries_from(&saved);
        }
    }
}
