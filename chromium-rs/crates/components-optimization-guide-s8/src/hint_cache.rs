// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/optimization_guide/core/hints/hint_cache.h` and `hint_cache.cc`.
//!
//! `HintCache` holds the hints from the component and the fetched hints. The
//! backing store is a [`WeakOptimizationGuideStore`], which may be absent, and
//! the hints that are in memory are kept in two caches: a host-keyed cache, and
//! a URL-keyed cache for full URLs.
//!
//! The store calls back later, so the cache state is shared: it is in an
//! `Rc<RefCell<..>>`, and the callbacks hold a `Weak` to it, as C++ holds a
//! `WeakPtr`. A `RefCell` borrow is never held while the store or a user
//! callback runs.
//!
//! Differences from the C++:
//! - The methods that return a hint return a copy of it. C++ returns a pointer
//!   that is valid until the entry is evicted.
//! - `ProcessAndCacheHints` takes the hints out of the vector. C++ moves only
//!   the hints it uses, and leaves the others in the repeated field. The
//!   caller discards the response afterwards in every case.
//! - The clock that is used when there is no test clock is [`DefaultClock`],
//!   the system clock. `AddHintForTesting` uses the clock of the cache, where
//!   C++ uses `base::Time::Now()`.
//! - `GetURLKeyedHintCacheKey` gives the spec of the URL without its reference,
//!   as bytes, since a URL spec is not text that must be UTF-8.
//! - A URL-keyed hint without an expiry time counts as expired. No hint
//!   is stored without an expiry time.
//! - `UpdateComponentHints` with a store and without update data runs the
//!   callback without writing. C++ `DCHECK`s that the data is given.
//! - `ProcessAndCacheHints` skips a hint whose key representation is hashed host
//!   or unspecified. C++ has `NOTREACHED()` for these.
//! - The `DCHECK`s on the sequence are not checked.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::components::optimization_guide::proto::hints::{
    GetHintsResponse, Hint, KeyRepresentation,
};
use components_omnibox_s1::store_update_data::StoreUpdateData;
use components_optimization_guide_s2::memory_hint::MemoryHint;
use components_optimization_guide_s7::hints_processing_util::is_valid_url_for_url_keyed_hint;
use components_update_client_s1::version::Version;
use url_parse_s1::gurl as parse_gurl;
use url_s2::gurl::GURL;

use crate::hashing_lru_cache::HashingLruCache;
use crate::optimization_guide_store::{OptimizationGuideStore, WeakOptimizationGuideStore};

/// `HintLoadedCallback`: receives the hint, or `None` if there is none.
pub type HintLoadedCallback = Box<dyn FnOnce(Option<&Hint>)>;

/// `kMaxURLKeyedHintCacheSize`.
const MAX_URL_KEYED_HINT_CACHE_SIZE: usize = 50;

/// The cache duration of a hint that does not set one: `base::Hours(1)`.
const DEFAULT_HINT_CACHE_DURATION: TimeDelta = TimeDelta::from_hours(1);

/// The expiry time of the URL-keyed hint that `AddHintForTesting` adds:
/// `base::Days(7)`.
const TEST_HINT_EXPIRY_DURATION: TimeDelta = TimeDelta::from_days(7);

/// `base::DefaultClock`: the system clock.
#[derive(Debug)]
struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_unix_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO);
        let micros = i64::try_from(since_unix_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// The state of a `HintCache`.
struct Inner {
    /// `optimization_guide_store_`: the backing store, which is not owned.
    /// `None` is a null `WeakPtr`.
    store: Option<WeakOptimizationGuideStore>,
    /// The hints for hosts, keyed by host. `None` is a host for which a hint
    /// was requested but none was returned.
    host_keyed_cache: HashingLruCache<String, Option<MemoryHint>>,
    /// The hints for full URLs, keyed by the URL without its reference. `None`
    /// is a URL for which a hint was requested but none was returned.
    url_keyed_hint_cache: HashingLruCache<Vec<u8>, Option<MemoryHint>>,
    /// The clock that determines whether hints have expired.
    clock: Rc<dyn Clock>,
}

/// Contains a set of optimization hints. They come from the component and from
/// the fetched hints. The hints are kept in a backing store, which loads them
/// asynchronously, and in two in-memory caches: one keyed by host, which keeps
/// the hints that were loaded recently, and one keyed by URL.
pub struct HintCache {
    inner: Rc<RefCell<Inner>>,
}

impl HintCache {
    /// `HintCache(WeakPtr<OptimizationGuideStore>, int)`. With no store, all
    /// hints are kept in memory only.
    pub fn new(
        optimization_guide_store: Option<WeakOptimizationGuideStore>,
        max_memory_cache_host_keyed_hints: usize,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                store: optimization_guide_store,
                host_keyed_cache: HashingLruCache::new(max_memory_cache_host_keyed_hints),
                url_keyed_hint_cache: HashingLruCache::new(MAX_URL_KEYED_HINT_CACHE_SIZE),
                clock: Rc::new(DefaultClock),
            })),
        }
    }

    /// The store, if it still exists.
    fn store(&self) -> Option<OptimizationGuideStore> {
        let weak = self.inner.borrow().store.clone()?;
        weak.upgrade()
    }

    /// The clock of the cache.
    fn clock(&self) -> Rc<dyn Clock> {
        self.inner.borrow().clock.clone()
    }

    /// A `Weak` to the state, for the callbacks.
    fn downgrade(&self) -> Weak<RefCell<Inner>> {
        Rc::downgrade(&self.inner)
    }

    /// `Initialize`: initializes the backing store, if there is one, and then
    /// runs `callback`. With `purge_existing_data`, the store starts clean.
    pub fn initialize(&self, purge_existing_data: bool, callback: Box<dyn FnOnce()>) {
        let Some(store) = self.store() else {
            callback();
            return;
        };
        let weak = self.downgrade();
        store.initialize(
            purge_existing_data,
            Box::new(move || on_store_initialized(&weak, callback)),
        );
    }

    /// `MaybeCreateUpdateDataForComponentHints`: the update data for a component
    /// version, or `None` if there is no store or the store does not need it.
    pub fn maybe_create_update_data_for_component_hints(
        &self,
        version: &Version,
    ) -> Option<Box<StoreUpdateData>> {
        self.store()?
            .maybe_create_update_data_for_component_hints(version)
    }

    /// `CreateUpdateDataForFetchedHints`: the update data for the fetched hints,
    /// or `None` if there is no store.
    pub fn create_update_data_for_fetched_hints(
        &self,
        update_time: Time,
    ) -> Option<Box<StoreUpdateData>> {
        Some(
            self.store()?
                .create_update_data_for_fetched_hints(update_time),
        )
    }

    /// `UpdateComponentHints`: writes the component data to the store, and then
    /// runs `callback`. Without a store, `callback` runs at once.
    pub fn update_component_hints(
        &self,
        component_data: Option<Box<StoreUpdateData>>,
        callback: Box<dyn FnOnce()>,
    ) {
        match (self.store(), component_data) {
            (Some(store), Some(data)) => store.update_component_hints(data, callback),
            (Some(_), None) | (None, _) => callback(),
        }
    }

    /// `UpdateFetchedHints`: processes the hints of a fetch, and writes them to
    /// the store, and then runs `callback`. Every URL in `urls_fetched` gets an
    /// entry, even if no hint came back for it. Without a store, every host in
    /// `hosts_fetched` gets an entry too, so that it is not fetched again.
    pub fn update_fetched_hints(
        &self,
        mut get_hints_response: GetHintsResponse,
        update_time: Time,
        hosts_fetched: &BTreeSet<String>,
        urls_fetched: &BTreeSet<GURL>,
        callback: Box<dyn FnOnce()>,
    ) {
        let store = self.store();
        let mut fetched_hints_update_data = self.create_update_data_for_fetched_hints(update_time);

        {
            let mut inner = self.inner.borrow_mut();
            for url in urls_fetched {
                if is_valid_url_for_url_keyed_hint(url) {
                    inner
                        .url_keyed_hint_cache
                        .put(get_url_keyed_hint_cache_key(url), None);
                }
            }
            if store.is_none() {
                // Add a null entry for each host that is not cached, so that a
                // host without a hint is not fetched again.
                for host in hosts_fetched {
                    if inner.host_keyed_cache.peek(host.as_str()).is_none() {
                        inner.host_keyed_cache.put(host.clone(), None);
                    }
                }
            }
        }

        self.process_and_cache_hints(
            &mut get_hints_response.hints,
            fetched_hints_update_data.as_deref_mut(),
        );

        match (store, fetched_hints_update_data) {
            (Some(store), Some(data)) => store.update_fetched_hints(data, callback),
            (Some(_), None) | (None, _) => callback(),
        }
    }

    /// `RemoveHintsForURLs`: removes the URL-keyed hints of `urls`.
    pub fn remove_hints_for_urls(&self, urls: &BTreeSet<GURL>) {
        let mut inner = self.inner.borrow_mut();
        for url in urls {
            inner
                .url_keyed_hint_cache
                .erase(&get_url_keyed_hint_cache_key(url));
        }
    }

    /// `RemoveHintsForHosts`: removes the host-keyed hints of `hosts`, and the
    /// persisted ones. `on_success` runs when that is done. It is not run if the
    /// store fails.
    pub fn remove_hints_for_hosts(&self, on_success: Box<dyn FnOnce()>, hosts: &BTreeSet<String>) {
        {
            let mut inner = self.inner.borrow_mut();
            for host in hosts {
                inner.host_keyed_cache.erase(host.as_str());
            }
        }

        match self.store() {
            Some(store) => store.remove_fetched_hints_by_key(on_success, hosts),
            None => on_success(),
        }
    }

    /// `PurgeExpiredFetchedHints`: purges the expired fetched hints in the store.
    pub fn purge_expired_fetched_hints(&self) {
        if let Some(store) = self.store() {
            store.purge_expired_fetched_hints();
        }
    }

    /// `ClearFetchedHints`: clears both in-memory caches, and the fetched hints
    /// in the store.
    pub fn clear_fetched_hints(&self) {
        self.inner.borrow_mut().url_keyed_hint_cache.clear();
        self.clear_host_keyed_hints();
    }

    /// `ClearHostKeyedHints`: clears the host-keyed cache, and the fetched hints
    /// in the store.
    pub fn clear_host_keyed_hints(&self) {
        self.inner.borrow_mut().host_keyed_cache.clear();
        if let Some(store) = self.store() {
            store.clear_fetched_hints_from_database();
        }
    }

    /// `HasHint`: whether there is hint data for `host`, in memory or in the
    /// store. An expired hint in memory is removed.
    pub fn has_hint(&self, host: &str) -> bool {
        {
            let mut inner = self.inner.borrow_mut();
            let now = inner.clock.now();
            match inner.host_keyed_cache.get(host) {
                // The hint for `host` was requested but no hint was returned.
                Some(None) => return true,
                Some(Some(hint)) => {
                    if hint.expiry_time().is_none_or(|expiry| expiry > now) {
                        return true;
                    }
                    // The hint is expired, so remove it from the cache.
                    inner.host_keyed_cache.erase(host);
                    return false;
                }
                None => {}
            }
        }

        // If it is not in memory, check the store.
        self.store()
            .is_some_and(|store| store.find_hint_entry_key(host).is_some())
    }

    /// `LoadHint`: passes the hint for `host` to `callback`, loading it from the
    /// store if it is not in memory. `callback` gets `None` if there is no hint.
    pub fn load_hint(&self, host: &str, callback: HintLoadedCallback) {
        let cached = {
            let mut inner = self.inner.borrow_mut();
            inner
                .host_keyed_cache
                .get(host)
                .map(|slot| slot.as_ref().and_then(|hint| hint.hint().cloned()))
        };
        if let Some(hint) = cached {
            // Run the callback with the hint from the host-keyed cache.
            callback(hint.as_ref());
            return;
        }

        let Some(store) = self.store() else {
            callback(None);
            return;
        };
        let Some(hint_entry_key) = store.find_hint_entry_key(host) else {
            callback(None);
            return;
        };
        let weak = self.downgrade();
        let host = host.to_owned();
        store.load_hint(
            &hint_entry_key,
            Box::new(move |_entry_key, hint| on_load_store_hint(&weak, &host, callback, hint)),
        );
    }

    /// `GetFetchedHintsUpdateTime`: when the fetched hints in the store are next
    /// updated. The null time if there is no store.
    pub fn get_fetched_hints_update_time(&self) -> Time {
        self.store()
            .map_or_else(Time::default, |store| store.get_fetched_hints_update_time())
    }

    /// `GetHostKeyedHintIfLoaded`: the hint for `host` if it is in the
    /// host-keyed cache and not expired. An expired hint is removed.
    pub fn get_host_keyed_hint_if_loaded(&self, host: &str) -> Option<Hint> {
        let mut inner = self.inner.borrow_mut();
        let now = inner.clock.now();
        let slot = inner.host_keyed_cache.get(host)?;
        // A null entry is a host without a hint.
        let memory_hint = slot.as_ref()?;
        match memory_hint.expiry_time() {
            // The hint is expired, so remove it from the cache.
            Some(expiry) if expiry < now => {
                inner.host_keyed_cache.erase(host);
                None
            }
            _ => memory_hint.hint().cloned(),
        }
    }

    /// `GetURLKeyedHint`: the hint for `url` if it is in the URL-keyed cache and
    /// not expired. An expired hint is removed. Only HTTP and HTTPS URLs without
    /// a username or password have a URL-keyed hint.
    pub fn get_url_keyed_hint(&self, url: &GURL) -> Option<Hint> {
        let key = get_url_keyed_hint_cache_key(url);
        let mut inner = self.inner.borrow_mut();
        let now = inner.clock.now();
        let slot = inner.url_keyed_hint_cache.get(&key)?;
        // A null entry is a URL without a hint.
        let memory_hint = slot.as_ref()?;
        if memory_hint.expiry_time().is_some_and(|expiry| expiry > now) {
            return memory_hint.hint().cloned();
        }
        // The hint is expired, so remove it from the cache.
        inner.url_keyed_hint_cache.erase(&key);
        None
    }

    /// `HasURLKeyedEntryForURL`: whether the URL-keyed cache has an entry for
    /// `url`, even an empty one. An expired hint is removed, and then there is
    /// no entry.
    pub fn has_url_keyed_entry_for_url(&self, url: &GURL) -> bool {
        if !is_valid_url_for_url_keyed_hint(url) {
            return false;
        }
        let key = get_url_keyed_hint_cache_key(url);
        let mut inner = self.inner.borrow_mut();
        let now = inner.clock.now();
        let Some(slot) = inner.url_keyed_hint_cache.get(&key) else {
            return false;
        };
        // The hint was requested but no hint was returned.
        let Some(memory_hint) = slot.as_ref() else {
            return true;
        };
        if memory_hint.expiry_time().is_some_and(|expiry| expiry > now) {
            return true;
        }
        // The hint is expired, so remove it from the cache.
        inner.url_keyed_hint_cache.erase(&key);
        false
    }

    /// `ProcessAndCacheHints`: moves the hints that the cache supports into
    /// `update_data`, and caches the valid URL-keyed hints. Returns whether at
    /// least one hint was moved into `update_data`.
    ///
    /// With a store, nothing is done without update data.
    pub fn process_and_cache_hints(
        &self,
        hints: &mut Vec<Hint>,
        mut update_data: Option<&mut StoreUpdateData>,
    ) -> bool {
        if self.store().is_some() && update_data.is_none() {
            // If there's no update data, then there's nothing to do.
            return false;
        }

        let clock = self.clock();
        let mut processed_hints_to_store = false;
        // Each hint is moved out of the vector. The C++ moves only the hints it
        // uses, and the other hints are not kept by the caller.
        for hint in std::mem::take(hints) {
            let hint_key = hint.key().to_owned();
            // Validate configuration keys.
            if hint_key.is_empty() {
                continue;
            }

            if hint.page_hints.is_empty() && hint.allowlisted_optimizations.is_empty() {
                continue;
            }

            let cache_duration = if hint.has_max_cache_duration() {
                TimeDelta::from_secs(hint.max_cache_duration().seconds())
            } else {
                DEFAULT_HINT_CACHE_DURATION
            };
            let expiry_time = clock.now() + cache_duration;
            match hint.key_representation() {
                KeyRepresentation::HOST => {
                    let memory_hint =
                        MemoryHint::new(Some(expiry_time), Some(Box::new(hint.clone())));
                    self.inner
                        .borrow_mut()
                        .host_keyed_cache
                        .put(hint_key, Some(memory_hint));
                    if let Some(data) = update_data.as_deref_mut() {
                        data.move_hint_into_update_data(hint, clock.as_ref());
                    }
                    processed_hints_to_store = true;
                }
                KeyRepresentation::FULL_URL => {
                    let url = parse_gurl(&hint_key);
                    if is_valid_url_for_url_keyed_hint(&url) {
                        self.inner.borrow_mut().url_keyed_hint_cache.put(
                            get_url_keyed_hint_cache_key(&url),
                            Some(MemoryHint::from_hint(expiry_time, hint)),
                        );
                    }
                }
                // Old component versions, if not updated, could have HOST_SUFFIX
                // hints. They are skipped.
                KeyRepresentation::HOST_SUFFIX => {}
                // The server does not send hashed host keys, and the
                // representation is never unspecified in a valid hint. Hashed,
                // unspecified and unknown representations are skipped.
                _ => {}
            }
        }
        processed_hints_to_store
    }

    /// `SetClockForTesting`: the clock that decides whether hints have expired.
    pub fn set_clock_for_testing(&self, clock: Rc<dyn Clock>) {
        self.inner.borrow_mut().clock = clock;
    }

    /// `AddHintForTesting`: adds `hint` to the URL-keyed cache for `url`, which
    /// expires in seven days.
    pub fn add_hint_for_testing(&self, url: &GURL, hint: Hint) {
        let mut inner = self.inner.borrow_mut();
        let expiry_time = inner.clock.now() + TEST_HINT_EXPIRY_DURATION;
        inner.url_keyed_hint_cache.put(
            get_url_keyed_hint_cache_key(url),
            Some(MemoryHint::from_hint(expiry_time, hint)),
        );
    }

    /// `IsHintStoreAvailable`: whether the store exists and is available.
    pub fn is_hint_store_available(&self) -> bool {
        self.store().is_some_and(|store| store.is_available())
    }

    /// `hint_store`: the store of this cache. `None` is a null `WeakPtr`.
    pub fn hint_store(&self) -> Option<WeakOptimizationGuideStore> {
        self.inner.borrow().store.clone()
    }
}

/// The key of `url` in the URL-keyed cache: the URL without its reference.
fn get_url_keyed_hint_cache_key(url: &GURL) -> Vec<u8> {
    url.get_without_ref(&url_parse_s1::Url::default())
        .spec()
        .to_vec()
}

/// `OnStoreInitialized`: runs the callback of `Initialize`, unless the cache is
/// gone.
fn on_store_initialized(weak: &Weak<RefCell<Inner>>, callback: Box<dyn FnOnce()>) {
    if weak.upgrade().is_some() {
        callback();
    }
}

/// `OnLoadStoreHint`: adds the hint that the store loaded for `host` to the
/// host-keyed cache, unless it is already there, and then runs `callback`.
fn on_load_store_hint(
    weak: &Weak<RefCell<Inner>>,
    host: &str,
    callback: HintLoadedCallback,
    hint: Option<MemoryHint>,
) {
    let Some(inner) = weak.upgrade() else {
        // The cache is gone, and C++ does not run the callback then.
        return;
    };
    let Some(hint) = hint else {
        callback(None);
        return;
    };

    let loaded = {
        let mut inner = inner.borrow_mut();
        // The hint may have been cached after the load was asked for, when
        // several loads for the same entry key were started one after another.
        let cached = inner
            .host_keyed_cache
            .get(host)
            .map(|slot| slot.as_ref().and_then(|cached| cached.hint().cloned()));
        match cached {
            Some(existing) => existing,
            None => {
                let loaded = hint.hint().cloned();
                inner.host_keyed_cache.put(host.to_owned(), Some(hint));
                loaded
            }
        }
    };
    callback(loaded.as_ref());
}

#[cfg(test)]
mod tests;
