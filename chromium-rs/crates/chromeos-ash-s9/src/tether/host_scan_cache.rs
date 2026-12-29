// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/host_scan_cache.h` and `.cc`.
//!
//! `HostScanCache` is an interface: the storage is supplied by the caller. The
//! observers are kept here, as the C++ base class keeps them.

use std::collections::HashSet;
use std::rc::Rc;

use chromium_base::observers::ObserverList;

use super::host_scan_cache_entry::HostScanCacheEntry;

/// `HostScanCache::Observer`.
pub trait Observer {
    /// Called when the last entry is removed. The C++ default does nothing.
    fn on_cache_became_empty(&self) {}
}

/// `HostScanCache`. The C++ methods that take `this` as non-const are `&self`
/// here, and the implementations use interior mutability.
pub trait HostScanCache {
    /// The observers of the cache. The provided methods use this list.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    fn set_host_scan_result(&self, entry: &HostScanCacheEntry);

    fn exists_in_cache(&self, tether_network_guid: &str) -> bool;

    fn get_tether_guids_in_cache(&self) -> HashSet<String>;

    fn does_host_require_setup(&self, tether_network_guid: &str) -> bool;

    /// The implementation of `RemoveHostScanResult()`. It returns true if an
    /// entry was removed.
    fn remove_host_scan_result_impl(&self, tether_network_guid: &str) -> bool;

    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// Removes the entry, and tells the observers if the cache is now empty.
    /// Returns false if there was no such entry.
    fn remove_host_scan_result(&self, tether_network_guid: &str) -> bool {
        if !self.remove_host_scan_result_impl(tether_network_guid) {
            return false;
        }
        if self.get_tether_guids_in_cache().is_empty() {
            self.observers()
                .notify(|observer| observer.on_cache_became_empty());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use chromium_base::observers::ObserverList;

    use super::*;
    use crate::tether::host_scan_cache_entry::Builder;

    /// A cache that keeps its entries in a map, for the tests.
    #[derive(Default)]
    struct FakeHostScanCache {
        entries: RefCell<HashMap<String, HostScanCacheEntry>>,
        observers: ObserverList<dyn Observer>,
    }

    impl HostScanCache for FakeHostScanCache {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }

        fn set_host_scan_result(&self, entry: &HostScanCacheEntry) {
            self.entries
                .borrow_mut()
                .insert(entry.tether_network_guid.clone(), entry.clone());
        }

        fn exists_in_cache(&self, tether_network_guid: &str) -> bool {
            self.entries.borrow().contains_key(tether_network_guid)
        }

        fn get_tether_guids_in_cache(&self) -> HashSet<String> {
            self.entries.borrow().keys().cloned().collect()
        }

        fn does_host_require_setup(&self, tether_network_guid: &str) -> bool {
            self.entries
                .borrow()
                .get(tether_network_guid)
                .is_some_and(|entry| entry.setup_required)
        }

        fn remove_host_scan_result_impl(&self, tether_network_guid: &str) -> bool {
            self.entries
                .borrow_mut()
                .remove(tether_network_guid)
                .is_some()
        }
    }

    #[derive(Default)]
    struct TestObserver {
        empty_cache_count: Cell<u32>,
    }

    impl Observer for TestObserver {
        fn on_cache_became_empty(&self) {
            self.empty_cache_count.set(self.empty_cache_count.get() + 1);
        }
    }

    fn make_entry(guid: &str) -> HostScanCacheEntry {
        Builder::new().set_tether_network_guid(guid).build()
    }

    #[test]
    fn test_set_and_remove() {
        let cache = FakeHostScanCache::default();
        let test_observer = Rc::new(TestObserver::default());
        let observer: Rc<dyn Observer> = test_observer.clone();
        cache.add_observer(&observer);
        let entry0 = make_entry("tetherGuid0");
        let entry1 = make_entry("tetherGuid1");

        // Set and remove a single entry.
        cache.set_host_scan_result(&entry0);
        assert!(!cache.get_tether_guids_in_cache().is_empty());
        assert_eq!(0, test_observer.empty_cache_count.get());
        cache.remove_host_scan_result("tetherGuid0");
        assert!(cache.get_tether_guids_in_cache().is_empty());
        assert_eq!(1, test_observer.empty_cache_count.get());

        // Set and remove multiple entries.
        cache.set_host_scan_result(&entry0);
        assert!(!cache.get_tether_guids_in_cache().is_empty());
        cache.set_host_scan_result(&entry1);
        assert!(!cache.get_tether_guids_in_cache().is_empty());
        cache.remove_host_scan_result("tetherGuid0");
        assert!(!cache.get_tether_guids_in_cache().is_empty());
        assert_eq!(1, test_observer.empty_cache_count.get());
        cache.remove_host_scan_result("tetherGuid1");
        assert!(cache.get_tether_guids_in_cache().is_empty());
        assert_eq!(2, test_observer.empty_cache_count.get());
    }

    #[test]
    fn test_remove_missing_entry_does_not_notify() {
        let cache = FakeHostScanCache::default();
        let test_observer = Rc::new(TestObserver::default());
        let observer: Rc<dyn Observer> = test_observer.clone();
        cache.add_observer(&observer);
        assert!(!cache.remove_host_scan_result("missing"));
        assert_eq!(0, test_observer.empty_cache_count.get());
    }
}
