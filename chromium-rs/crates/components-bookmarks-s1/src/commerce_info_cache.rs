// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/commerce_info_cache.{h,cc}`.
//!
//! The C++ keys are `url.spec()`, a `std::string` that can hold any bytes, so the
//! keys here are the bytes of the spec.

use std::collections::HashMap;

use chromium_base::time::Time;
use url_s2::gurl::GURL;

use crate::commerce_types::{PriceInsightsInfo, ProductInfo};

/// `base::CancelableOnceClosure`, which the cache only cancels. The caller
/// supplies the implementation, because the closure belongs to the caller's task
/// system.
///
/// A cancelled closure must not run. The C++ destructor also keeps the closure
/// from running, so an implementation must not run it after it is dropped either:
/// the cache drops the entry when the last reference is removed.
pub trait CancelableOnceClosure {
    /// `Cancel()`.
    fn cancel(&self);
}

/// `commerce::CommerceInfoCache::CacheEntry`: the information cached for one URL.
pub struct CacheEntry {
    /// Whether the fallback local extraction needs to run for the page.
    pub needs_local_extraction_run: bool,

    /// The time that the local extraction execution started. This is mainly used
    /// for metrics.
    pub local_extraction_execution_start_time: Time,

    /// The task that runs the local extraction, if any.
    pub run_local_extraction_task: Option<Box<dyn CancelableOnceClosure>>,

    /// The product info of the URL, or `None` if it is not available.
    pub product_info: Option<Box<ProductInfo>>,

    /// Whether the product info should be checked on demand. This is used to
    /// prevent repeated attempts.
    pub run_product_info_on_demand: bool,

    /// The price insights info of the URL, or `None` if it is not available.
    pub price_insights_info: Option<Box<PriceInsightsInfo>>,
}

impl Default for CacheEntry {
    fn default() -> Self {
        Self {
            needs_local_extraction_run: false,
            local_extraction_execution_start_time: Time::default(),
            run_local_extraction_task: None,
            product_info: None,
            run_product_info_on_demand: true,
            price_insights_info: None,
        }
    }
}

/// `commerce::CommerceInfoCache`: keeps the information about the URLs that are in
/// use, and drops it when no system refers to the URL any more.
#[derive(Default)]
pub struct CommerceInfoCache {
    /// A map of URLs to the number of times that URL is being used or is open.
    referenced_urls: HashMap<Vec<u8>, usize>,
    cache: HashMap<Vec<u8>, Box<CacheEntry>>,
}

impl CommerceInfoCache {
    /// Notifies the cache that a URL is referenced by a system. This is called once
    /// per instance: if two tabs have the same URL open, it is called once for each.
    pub fn add_ref(&mut self, url: &GURL) {
        let url_string = url.spec().to_vec();
        if !self.referenced_urls.contains_key(&url_string) {
            self.referenced_urls.insert(url_string.clone(), 0);

            // `emplace` does not replace an entry that is already there.
            self.cache
                .entry(url_string.clone())
                .or_insert_with(|| Box::new(CacheEntry::default()));
        }
        let count = self.referenced_urls.entry(url_string).or_insert(0);
        *count = count.wrapping_add(1);
    }

    /// Notifies the cache that a system no longer uses the URL. This is called 1:1
    /// with `add_ref`. The entry is removed when all references to the URL have
    /// been removed.
    pub fn remove_ref(&mut self, url: &GURL) {
        let url_string = url.spec().to_vec();
        let Some(count) = self.referenced_urls.get_mut(&url_string) else {
            return;
        };
        *count = count.wrapping_sub(1);
        if *count != 0 {
            return;
        }

        // No other system maintains the URL, so the cache entry is cleared.
        self.referenced_urls.remove(&url_string);
        if let Some(mut entry) = self.cache.remove(&url_string) {
            if let Some(task) = entry.run_local_extraction_task.take() {
                task.cancel();
            }
        }
    }

    /// Returns whether the cache keeps the URL. `true` does not mean that there is
    /// information cached, only that there can be.
    pub fn is_url_referenced(&self, url: &GURL) -> bool {
        self.referenced_urls.contains_key(url.spec())
    }

    /// Returns the entry of the URL, or `None` if there is none. The client must
    /// not keep the reference.
    pub fn get_entry_for_url(&mut self, url: &GURL) -> Option<&mut CacheEntry> {
        self.cache.get_mut(url.spec()).map(|entry| entry.as_mut())
    }

    /// Returns the number of times the URL is referenced in the cache.
    pub fn get_url_ref_count(&self, url: &GURL) -> usize {
        self.referenced_urls.get(url.spec()).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL1: &str = "http://example.com/product";
    const URL2: &str = "http://example.com/product/green";

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn cache_entry_maintained() {
        let mut cache = CommerceInfoCache::default();

        assert!(!cache.is_url_referenced(&gurl(URL1)));
        assert!(cache.get_entry_for_url(&gurl(URL1)).is_none());

        cache.add_ref(&gurl(URL1));

        assert!(cache.is_url_referenced(&gurl(URL1)));
        assert!(cache.get_entry_for_url(&gurl(URL1)).is_some());

        cache.remove_ref(&gurl(URL1));

        assert!(cache.get_entry_for_url(&gurl(URL1)).is_none());
    }

    #[test]
    fn cache_entry_maintained_multiple_url_instances() {
        let mut cache = CommerceInfoCache::default();

        assert!(!cache.is_url_referenced(&gurl(URL1)));
        assert!(cache.get_entry_for_url(&gurl(URL1)).is_none());

        cache.add_ref(&gurl(URL1));
        let entry_before: *const CacheEntry = cache
            .get_entry_for_url(&gurl(URL1))
            .map(|entry| entry as *const CacheEntry)
            .expect("the entry exists after add_ref");

        assert!(cache.is_url_referenced(&gurl(URL1)));

        // Add another instance of the URL.
        cache.add_ref(&gurl(URL1));
        assert_eq!(cache.get_url_ref_count(&gurl(URL1)), 2);

        // The original pointer should match the current.
        assert!(std::ptr::eq(
            entry_before,
            cache
                .get_entry_for_url(&gurl(URL1))
                .map_or(std::ptr::null(), |entry| entry as *const CacheEntry)
        ));

        // Removing one instance should not affect the cache entry.
        cache.remove_ref(&gurl(URL1));
        assert!(std::ptr::eq(
            entry_before,
            cache
                .get_entry_for_url(&gurl(URL1))
                .map_or(std::ptr::null(), |entry| entry as *const CacheEntry)
        ));

        // Clear the last instance.
        cache.remove_ref(&gurl(URL1));

        assert!(cache.get_entry_for_url(&gurl(URL1)).is_none());
    }

    #[test]
    fn cache_entry_maintained_multiple_urls() {
        let mut cache = CommerceInfoCache::default();

        assert!(!cache.is_url_referenced(&gurl(URL1)));
        assert!(!cache.is_url_referenced(&gurl(URL2)));

        cache.add_ref(&gurl(URL1));

        assert!(cache.get_entry_for_url(&gurl(URL1)).is_some());
        assert!(cache.get_entry_for_url(&gurl(URL2)).is_none());

        cache.add_ref(&gurl(URL2));

        assert!(cache.get_entry_for_url(&gurl(URL1)).is_some());
        assert!(cache.get_entry_for_url(&gurl(URL2)).is_some());

        cache.remove_ref(&gurl(URL1));

        assert!(cache.get_entry_for_url(&gurl(URL1)).is_none());
        assert!(cache.get_entry_for_url(&gurl(URL2)).is_some());

        cache.remove_ref(&gurl(URL2));

        assert!(cache.get_entry_for_url(&gurl(URL1)).is_none());
        assert!(cache.get_entry_for_url(&gurl(URL2)).is_none());
    }
}
