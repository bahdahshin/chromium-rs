// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/address_map_cache_linux.h` and
//! `net/base/address_map_cache_linux.cc`.
//!
//! The cache is read from any thread. Its lock is a `std::sync::Mutex`. A
//! poisoned lock is used anyway, since the data in it is always complete.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use net_base_s2::address_map_linux::{
    AddressMap, AddressMapDiff, AddressMapOwnerLinux, OnlineLinksDiff,
};

#[derive(Debug, Default)]
struct CachedInfo {
    address_map: AddressMap,
    online_links: HashSet<i32>,
}

/// The cached address map and set of online links, updated by diffs.
#[derive(Debug, Default)]
pub struct AddressMapCacheLinux {
    cache: Mutex<CachedInfo>,
}

impl AddressMapCacheLinux {
    /// Creates an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CachedInfo> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets the cached address map and the set of online links. This should
    /// normally only be used to set the initial values.
    pub fn set_cached_info(&self, address_map: AddressMap, online_links: HashSet<i32>) {
        let mut cache = self.lock();
        cache.address_map = address_map;
        cache.online_links = online_links;
    }

    /// Takes the diffs and applies them, atomically, to the cached address map
    /// and the cached set of online links. Calls to the getters that happen
    /// after this call see the updated data.
    pub fn apply_diffs(&self, addr_diff: &AddressMapDiff, links_diff: &OnlineLinksDiff) {
        let mut cache = self.lock();
        for (address, msg) in addr_diff {
            match msg {
                Some(msg) => {
                    cache.address_map.insert(*address, *msg);
                }
                None => {
                    cache.address_map.remove(address);
                }
            }
        }

        for (if_index, is_now_online) in links_diff {
            if *is_now_online {
                cache.online_links.insert(*if_index);
            } else {
                cache.online_links.remove(if_index);
            }
        }
    }
}

/// `AddressMapCacheLinux::GetAddressMapCacheLinux`: the cache, seen as its
/// owner. The C++ method is a virtual of `AddressMapOwnerLinux` that returns
/// `this`. The trait of `net-base-s2` has no such method, so it is a trait of
/// this crate, which a caller that holds the cache as this trait can use.
pub trait AddressMapCacheLinuxOwner: AddressMapOwnerLinux {
    /// Returns the cache itself.
    fn get_address_map_cache_linux(&self) -> &AddressMapCacheLinux;
}

impl AddressMapCacheLinuxOwner for AddressMapCacheLinux {
    fn get_address_map_cache_linux(&self) -> &AddressMapCacheLinux {
        self
    }
}

impl AddressMapOwnerLinux for AddressMapCacheLinux {
    fn get_address_map(&self) -> AddressMap {
        self.lock().address_map.clone()
    }

    fn get_online_links(&self) -> HashSet<i32> {
        self.lock().online_links.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::address_map_linux::IfAddrMsg;

    fn address(literal: &str) -> IPAddress {
        let mut address = IPAddress::default();
        assert!(address.assign_from_ip_literal(literal));
        address
    }

    fn msg(index: u32) -> IfAddrMsg {
        IfAddrMsg {
            ifa_index: index,
            ..IfAddrMsg::default()
        }
    }

    #[test]
    fn starts_empty() {
        let cache = AddressMapCacheLinux::new();
        assert!(cache.get_address_map().is_empty());
        assert!(cache.get_online_links().is_empty());
    }

    #[test]
    fn set_cached_info_replaces_both_values() {
        let cache = AddressMapCacheLinux::new();
        let mut map = AddressMap::new();
        map.insert(address("10.0.0.1"), msg(2));
        cache.set_cached_info(map.clone(), HashSet::from([2]));
        assert_eq!(cache.get_address_map(), map);
        assert_eq!(cache.get_online_links(), HashSet::from([2]));

        cache.set_cached_info(AddressMap::new(), HashSet::new());
        assert!(cache.get_address_map().is_empty());
        assert!(cache.get_online_links().is_empty());
    }

    #[test]
    fn apply_diffs_adds_updates_and_removes_addresses() {
        let cache = AddressMapCacheLinux::new();
        let mut map = AddressMap::new();
        map.insert(address("10.0.0.1"), msg(1));
        map.insert(address("10.0.0.2"), msg(1));
        cache.set_cached_info(map, HashSet::from([1]));

        let mut addr_diff = AddressMapDiff::new();
        addr_diff.insert(address("10.0.0.1"), Some(msg(5)));
        addr_diff.insert(address("10.0.0.2"), None);
        addr_diff.insert(address("10.0.0.3"), Some(msg(6)));
        let mut links_diff = OnlineLinksDiff::new();
        links_diff.insert(5, true);
        links_diff.insert(1, false);
        cache.apply_diffs(&addr_diff, &links_diff);

        let mut expected = AddressMap::new();
        expected.insert(address("10.0.0.1"), msg(5));
        expected.insert(address("10.0.0.3"), msg(6));
        assert_eq!(cache.get_address_map(), expected);
        assert_eq!(cache.get_online_links(), HashSet::from([5]));
    }

    #[test]
    fn removing_an_absent_address_or_link_is_harmless() {
        let cache = AddressMapCacheLinux::new();
        let mut addr_diff = AddressMapDiff::new();
        addr_diff.insert(address("192.168.1.1"), None);
        let mut links_diff = OnlineLinksDiff::new();
        links_diff.insert(9, false);
        cache.apply_diffs(&addr_diff, &links_diff);
        assert!(cache.get_address_map().is_empty());
        assert!(cache.get_online_links().is_empty());
    }
}

#[cfg(test)]
mod owner_tests {
    use super::{AddressMapCacheLinux, AddressMapCacheLinuxOwner};
    use net_base_s2::address_map_linux::AddressMapOwnerLinux;

    #[test]
    fn get_address_map_cache_linux_returns_the_cache() {
        let cache = AddressMapCacheLinux::new();
        let owner: &dyn AddressMapCacheLinuxOwner = &cache;
        let same = owner.get_address_map_cache_linux();
        assert!(std::ptr::eq(same, &cache));
        assert!(same.get_online_links().is_empty());
    }
}
