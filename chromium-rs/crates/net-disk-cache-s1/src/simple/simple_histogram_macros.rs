// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_histogram_macros.h`.
//!
//! The C++ macros pick the histogram name from the cache type, so that each
//! type of cache has its own histograms. The name is chosen here. The kind of
//! histogram (`UMA`, `LOCAL`, and so on) is the caller's choice in Rust.

use chromium_base::metrics::Histograms;
use net_base_s4::cache_type::CacheType;

/// The name of the histogram for `uma_name` and `cache_type`, as
/// `SIMPLE_CACHE_HISTO` chooses it. Returns `None` for the cache types that
/// have no histogram.
///
/// `MemoryCache` and `RemovedMediaCache` are `NOTREACHED()` in C++. They return
/// `None` here, and the caller records nothing.
pub fn simple_cache_histogram_name(uma_name: &str, cache_type: CacheType) -> Option<String> {
    let prefix = match cache_type {
        CacheType::DiskCache => "SimpleCache.Http.",
        CacheType::AppCache => "SimpleCache.App.",
        CacheType::GeneratedByteCodeCache => "SimpleCache.Code.",
        CacheType::GeneratedNativeCodeCache
        | CacheType::GeneratedWebuiByteCodeCache
        | CacheType::ShaderCache
        | CacheType::MemoryCache
        | CacheType::RemovedMediaCache => return None,
    };
    Some(format!("{prefix}{uma_name}"))
}

/// `SIMPLE_CACHE_UMA(uma_type, uma_name, cache_type, ...)` for one sample: records
/// `sample` in the histogram of `uma_name` for `cache_type`. Nothing is recorded
/// for the cache types that have no histogram.
pub fn record_simple_cache_histogram(
    histograms: &Histograms,
    uma_name: &str,
    cache_type: CacheType,
    sample: i64,
) {
    if let Some(name) = simple_cache_histogram_name(uma_name, cache_type) {
        histograms.record(&name, sample);
    }
}
