// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the types of `net/nqe/network_quality_store.h`.
//!
//! The class `NetworkQualityStore` has its methods in
//! `net/nqe/network_quality_store.cc`, which no crate has. Only its observer
//! interface, its size limit and its container type are ported here.

use std::collections::BTreeMap;

use crate::cached_network_quality::CachedNetworkQuality;
use crate::network_id::NetworkID;

/// `kMaximumNetworkQualityCacheSize`: the maximum number of entries in the
/// store. A smaller size may reduce the cache hit rate, and a larger size may
/// affect performance. This is a private constant of the C++ class.
pub const MAXIMUM_NETWORK_QUALITY_CACHE_SIZE: usize = 20;

/// `NetworkQualityStore::CachedNetworkQualities`: the entries of the store, in
/// key order. The C++ `std::map` is a sorted map, and the key only needs
/// `operator<`, so this is a `BTreeMap`.
pub type CachedNetworkQualities = BTreeMap<NetworkID, CachedNetworkQuality>;

/// `NetworkQualityStore::NetworkQualitiesCacheObserver`: observes changes in
/// the cached network qualities.
pub trait NetworkQualitiesCacheObserver {
    /// Notifies the observer of a change in the cached network quality, for the
    /// network `network_id`.
    fn on_change_in_cached_network_quality(
        &self,
        network_id: &NetworkID,
        cached_network_quality: &CachedNetworkQuality,
    );
}
