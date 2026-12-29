// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/persistent_host_scan_cache.h`: a host scan
//! cache that keeps its results in the user prefs. The implementation is in
//! `persistent_host_scan_cache_impl` (slice 11), which is not in this crate.

use std::collections::HashMap;

use chromeos_ash_s9::tether::host_scan_cache::HostScanCache;
use chromeos_ash_s9::tether::host_scan_cache_entry::HostScanCacheEntry;

/// `tether::PersistentHostScanCache`.
pub trait PersistentHostScanCache: HostScanCache {
    /// Returns the cache entries that are stored in the user prefs, as a map from
    /// the Tether network GUID to the entry.
    fn get_stored_cache_entries(&self) -> HashMap<String, HostScanCacheEntry>;
}
