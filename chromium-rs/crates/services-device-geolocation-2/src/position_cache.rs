// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The cache of recently resolved positions (`position_cache.h`,
//! `position_cache_impl.h`, `position_cache_impl.cc`).
//!
//! The C++ `PositionCacheImpl` is a `NetworkChangeObserver`. Here the caller
//! forwards network change notifications to [`PositionCacheImpl::on_network_changed`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};

use crate::env::Env;
use crate::types::{Geoposition, GeopositionResult, PositionCacheDiagnostics};
use crate::wifi_data::WifiData;

/// `PositionCache`: a cache keyed by the Wi-Fi data of a network query.
///
/// Methods take `&self` so that the cache can be shared by the providers and
/// the manager, as the raw pointer is shared in C++.
pub trait PositionCache {
    /// Caches the position for this set of Wi-Fi data. When the cache is
    /// full, the oldest entry is evicted first (FIFO by insertion).
    fn cache_position(&self, wifi_data: &WifiData, position: &Geoposition);

    /// Returns a copy of the cached position for this Wi-Fi data, or `None`.
    /// C++ returns a pointer into the cache. A copy is returned here, because
    /// the cache is behind a `RefCell`.
    fn find_position(&self, wifi_data: &WifiData) -> Option<Geoposition>;

    /// The number of cached positions.
    fn position_cache_size(&self) -> usize;

    /// The most recently used position, or `None` if none was set.
    fn last_used_network_position(&self) -> Option<GeopositionResult>;

    /// Stores the most recently used position.
    fn set_last_used_network_position(&self, result: &GeopositionResult);

    /// Fills the diagnostics. The default does nothing, as in C++.
    fn fill_diagnostics(&self, _diagnostics: &mut PositionCacheDiagnostics) {}
}

/// `PositionCacheImpl`.
pub struct PositionCacheImpl {
    env: Env,
    inner: Rc<RefCell<Inner>>,
}

/// The maximum number of cached positions (`kMaximumSize`).
pub const MAXIMUM_SIZE: usize = 10;

/// The longest an entry stays in the cache, so that a user's location cannot
/// be tracked far back in history (`kMaximumLifetime`).
pub const MAXIMUM_LIFETIME: TimeDelta = TimeDelta::from_days(1);

struct Inner {
    data: Vec<CacheEntry>,
    last_used_result: Option<GeopositionResult>,
    last_hit: Option<Time>,
    last_miss: Option<Time>,
    hit_count: i32,
    miss_count: i32,
}

struct CacheEntry {
    /// The key made by `make_key`. Entries with the same key are duplicates.
    hash: String,
    position: Geoposition,
    /// The eviction timer. Cancelled when the entry is removed.
    eviction_timer: TaskId,
}

/// Builds the key for a set of Wi-Fi data. Only the MAC addresses are used.
/// Each address is written between `|` separators, in MAC order. Empty data
/// gives the empty key, which is used for wired networks.
fn make_key(wifi_data: &WifiData) -> String {
    let mut key = String::new();
    for access_point in wifi_data.access_points() {
        key.push('|');
        key.push_str(&access_point.mac_address);
        key.push('|');
    }
    key
}

/// Removes every entry with this key and cancels its timer. This is
/// `std::erase(data_, hash)`, so duplicates are all removed.
fn evict_entry(tasks: &TaskQueue, inner: &RefCell<Inner>, hash: &str) {
    let timers: Vec<TaskId> = {
        let mut inner = inner.borrow_mut();
        let mut timers = Vec::new();
        inner.data.retain(|entry| {
            if entry.hash == hash {
                timers.push(entry.eviction_timer);
                false
            } else {
                true
            }
        });
        timers
    };
    for timer in timers {
        tasks.cancel(timer);
    }
}

impl PositionCacheImpl {
    pub fn new(env: &Env) -> Self {
        Self {
            env: env.clone(),
            inner: Rc::new(RefCell::new(Inner {
                data: Vec::new(),
                last_used_result: None,
                last_hit: None,
                last_miss: None,
                hit_count: 0,
                miss_count: 0,
            })),
        }
    }

    /// `NetworkChangeObserver::OnNetworkChanged`. The caller calls this when
    /// the network configuration changes.
    pub fn on_network_changed(&self) {
        // The position for a wired connection, which has empty Wi-Fi data,
        // may be stale now.
        evict_entry(
            &self.env.tasks,
            &self.inner,
            &make_key(&WifiData::default()),
        );
        self.inner.borrow_mut().last_used_result = None;
    }
}

impl Drop for PositionCacheImpl {
    /// The eviction timers belong to the cache, as in C++. Cancelling them
    /// here also releases the closures that hold the task queue.
    fn drop(&mut self) {
        let timers: Vec<TaskId> = self
            .inner
            .borrow_mut()
            .data
            .drain(..)
            .map(|entry| entry.eviction_timer)
            .collect();
        for timer in timers {
            self.env.tasks.cancel(timer);
        }
    }
}

impl PositionCache for PositionCacheImpl {
    fn cache_position(&self, wifi_data: &WifiData, position: &Geoposition) {
        let key = make_key(wifi_data);

        // If the cache is full, remove the oldest entry, and its timer.
        let oldest = {
            let mut inner = self.inner.borrow_mut();
            if inner.data.len() == MAXIMUM_SIZE {
                Some(inner.data.remove(0))
            } else {
                None
            }
        };
        if let Some(oldest) = oldest {
            self.env.tasks.cancel(oldest.eviction_timer);
        }

        // Ensure that the entry being added is evicted after MAXIMUM_LIFETIME.
        // The timer only holds a weak reference, since the cache owns it.
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        let tasks = self.env.tasks.clone();
        let timer_key = key.clone();
        let eviction_timer = self.env.tasks.post_delayed(MAXIMUM_LIFETIME, move || {
            if let Some(inner) = weak.upgrade() {
                evict_entry(&tasks, &inner, &timer_key);
            }
        });

        self.inner.borrow_mut().data.push(CacheEntry {
            hash: key,
            position: position.clone(),
            eviction_timer,
        });
    }

    fn find_position(&self, wifi_data: &WifiData) -> Option<Geoposition> {
        let key = make_key(wifi_data);
        let now = self.env.tasks.now();
        let mut inner = self.inner.borrow_mut();
        let found = inner
            .data
            .iter()
            .find(|entry| entry.hash == key)
            .map(|entry| entry.position.clone());
        if found.is_some() {
            inner.hit_count += 1;
            inner.last_hit = Some(now);
        } else {
            inner.miss_count += 1;
            inner.last_miss = Some(now);
        }
        found
    }

    fn position_cache_size(&self) -> usize {
        self.inner.borrow().data.len()
    }

    fn last_used_network_position(&self) -> Option<GeopositionResult> {
        self.inner.borrow().last_used_result.clone()
    }

    fn set_last_used_network_position(&self, result: &GeopositionResult) {
        self.inner.borrow_mut().last_used_result = Some(result.clone());
    }

    fn fill_diagnostics(&self, diagnostics: &mut PositionCacheDiagnostics) {
        let inner = self.inner.borrow();
        diagnostics.cache_size = u32::try_from(inner.data.len()).unwrap_or(u32::MAX);
        // As in C++, a field is only set when there is a value for it. A value
        // that the caller already put in the diagnostics is kept otherwise.
        if let Some(last_hit) = inner.last_hit {
            diagnostics.last_hit = Some(last_hit);
        }
        if let Some(last_miss) = inner.last_miss {
            diagnostics.last_miss = Some(last_miss);
        }
        if inner.hit_count != 0 || inner.miss_count != 0 {
            // Both counts are non-negative, so the sum is too.
            let total = f64::from(inner.hit_count) + f64::from(inner.miss_count);
            diagnostics.hit_rate = Some(f64::from(inner.hit_count) / total);
        }
        if let Some(result) = &inner.last_used_result {
            diagnostics.last_network_result = Some(result.clone());
        }
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::types::{AccessPointData, Geoposition};
    use crate::wifi_data::WifiData;

    /// `CreateUniqueWifiData`. Each access point has a different MAC address.
    /// The C++ version uses random UUIDs. Here a counter gives the same
    /// property without a random source.
    pub(crate) fn create_unique_wifi_data(number_of_access_points: usize) -> WifiData {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut wifi_data = WifiData::default();
        for _ in 0..number_of_access_points {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            wifi_data.insert(AccessPointData {
                mac_address: format!("{:08x}-0000-4000-8000-{:012x}", n, n),
                channel: 2,
                radio_signal_strength: 4,
                signal_to_noise: 5,
                timestamp: None,
            });
        }
        wifi_data
    }

    pub(crate) fn create_default_unique_wifi_data() -> WifiData {
        create_unique_wifi_data(10)
    }

    /// `CreateGeoposition(offset)`. Latitude and longitude are both `offset`.
    pub(crate) fn create_geoposition(offset: i32) -> Geoposition {
        Geoposition {
            latitude: f64::from(offset),
            longitude: f64::from(offset),
            ..Geoposition::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::{create_default_unique_wifi_data, create_geoposition};
    use super::*;
    use crate::types::GeopositionResult;

    fn setup() -> (Env, PositionCacheImpl) {
        let env = Env::default();
        let cache = PositionCacheImpl::new(&env);
        (env, cache)
    }

    fn diagnostics(cache: &PositionCacheImpl) -> PositionCacheDiagnostics {
        let mut diagnostics = PositionCacheDiagnostics::default();
        cache.fill_diagnostics(&mut diagnostics);
        diagnostics
    }

    #[test]
    fn empty_cache_returns_no_locations() {
        let (_env, cache) = setup();
        assert_eq!(None, cache.find_position(&WifiData::default()));
        assert_eq!(0, cache.position_cache_size());
    }

    #[test]
    fn can_add_empty_wifi_data() {
        let (_env, cache) = setup();
        let geoposition = create_geoposition(1);
        cache.cache_position(&WifiData::default(), &geoposition);
        assert_eq!(Some(geoposition), cache.find_position(&WifiData::default()));
        assert_eq!(1, cache.position_cache_size());
    }

    #[test]
    fn first_added_wifi_data_returned() {
        let (_env, cache) = setup();
        let wifi_data = create_default_unique_wifi_data();
        let geoposition = create_geoposition(1);
        cache.cache_position(&wifi_data, &geoposition);
        assert_eq!(Some(geoposition), cache.find_position(&wifi_data));
        assert_eq!(1, cache.position_cache_size());
    }

    #[test]
    fn last_added_wifi_data_returned() {
        let (_env, cache) = setup();
        cache.cache_position(&create_default_unique_wifi_data(), &create_geoposition(1));
        cache.cache_position(&create_default_unique_wifi_data(), &create_geoposition(2));
        let final_wifi_data = create_default_unique_wifi_data();
        let final_geoposition = create_geoposition(5);
        cache.cache_position(&final_wifi_data, &final_geoposition);
        assert_eq!(
            Some(final_geoposition),
            cache.find_position(&final_wifi_data)
        );
        assert_eq!(3, cache.position_cache_size());
    }

    #[test]
    fn max_positions_found() {
        let (_env, cache) = setup();
        let test_data: Vec<(WifiData, Geoposition)> = (0..MAXIMUM_SIZE)
            .map(|i| {
                (
                    create_default_unique_wifi_data(),
                    create_geoposition(i32::try_from(i).unwrap_or(0)),
                )
            })
            .collect();
        for (wifi_data, geoposition) in &test_data {
            cache.cache_position(wifi_data, geoposition);
        }
        assert_eq!(MAXIMUM_SIZE, cache.position_cache_size());
        for (wifi_data, geoposition) in &test_data {
            assert_eq!(Some(geoposition.clone()), cache.find_position(wifi_data));
        }
    }

    #[test]
    fn eviction() {
        let (_env, cache) = setup();
        let initial_wifi_data = create_default_unique_wifi_data();
        cache.cache_position(&initial_wifi_data, &create_geoposition(1));
        assert_eq!(1, cache.position_cache_size());
        // Adding as many entries as the limit evicts the initial one.
        for i in 0..MAXIMUM_SIZE {
            cache.cache_position(
                &create_default_unique_wifi_data(),
                &create_geoposition(i32::try_from(i).unwrap_or(0)),
            );
        }
        assert_eq!(MAXIMUM_SIZE, cache.position_cache_size());
        assert_eq!(None, cache.find_position(&initial_wifi_data));
    }

    #[test]
    fn last_used_position_remembered() {
        let (_env, cache) = setup();
        assert_eq!(None, cache.last_used_network_position());
        let result = GeopositionResult::Position(create_geoposition(4));
        cache.set_last_used_network_position(&result);
        assert_eq!(Some(result), cache.last_used_network_position());
    }

    #[test]
    fn entry_evicted_after_max_lifetime_reached() {
        let (env, cache) = setup();
        let initial_wifi_data = create_default_unique_wifi_data();
        let initial_geoposition = create_geoposition(1);
        cache.cache_position(&initial_wifi_data, &initial_geoposition);
        assert_eq!(
            Some(initial_geoposition),
            cache.find_position(&initial_wifi_data)
        );
        assert_eq!(1, cache.position_cache_size());
        env.tasks.fast_forward_by(MAXIMUM_LIFETIME);
        assert_eq!(None, cache.find_position(&initial_wifi_data));
        assert_eq!(0, cache.position_cache_size());
    }

    #[test]
    fn only_old_entries_evicted() {
        let (env, cache) = setup();
        let older_wifi_data = create_default_unique_wifi_data();
        let older_geoposition = create_geoposition(1);
        cache.cache_position(&older_wifi_data, &older_geoposition);
        assert_eq!(1, cache.position_cache_size());
        // Less than the lifetime passes.
        env.tasks.fast_forward_by(half(MAXIMUM_LIFETIME));
        assert_eq!(
            Some(older_geoposition.clone()),
            cache.find_position(&older_wifi_data)
        );
        assert_eq!(1, cache.position_cache_size());
        // A newer position is added.
        let newer_wifi_data = create_default_unique_wifi_data();
        let newer_geoposition = create_geoposition(2);
        cache.cache_position(&newer_wifi_data, &newer_geoposition);
        assert_eq!(2, cache.position_cache_size());
        // Enough time passes to evict the older entry, but not the newer one.
        env.tasks.fast_forward_by(three_quarters(MAXIMUM_LIFETIME));
        assert_eq!(None, cache.find_position(&older_wifi_data));
        assert_eq!(
            Some(newer_geoposition),
            cache.find_position(&newer_wifi_data)
        );
        assert_eq!(1, cache.position_cache_size());
    }

    fn half(delta: TimeDelta) -> TimeDelta {
        TimeDelta::from_micros(delta.in_micros() / 2)
    }

    fn three_quarters(delta: TimeDelta) -> TimeDelta {
        TimeDelta::from_micros(delta.in_micros() / 4 * 3)
    }

    #[test]
    fn network_change_clears_empty_wifi_data_position() {
        let (env, cache) = setup();
        let initial_wifi_data = create_default_unique_wifi_data();
        let initial_geoposition = create_geoposition(1);
        cache.cache_position(&initial_wifi_data, &initial_geoposition);
        assert_eq!(1, cache.position_cache_size());
        // A position for empty Wi-Fi data (a wired network).
        let empty_wifi_data = WifiData::default();
        cache.cache_position(&empty_wifi_data, &create_geoposition(2));
        assert_eq!(2, cache.position_cache_size());
        cache.set_last_used_network_position(&GeopositionResult::Position(
            initial_geoposition.clone(),
        ));
        // When the network changes.
        cache.on_network_changed();
        env.tasks.run_until_idle();
        // The last network position is cleared.
        assert_eq!(None, cache.last_used_network_position());
        // The position for empty Wi-Fi data is cleared.
        assert_eq!(None, cache.find_position(&empty_wifi_data));
        // The position for non-empty Wi-Fi data remains.
        assert_eq!(
            Some(initial_geoposition),
            cache.find_position(&initial_wifi_data)
        );
        assert_eq!(1, cache.position_cache_size());
    }

    #[test]
    fn diagnostics_keep_values_the_cache_does_not_have() {
        // C++ sets each diagnostic field only when there is a value for it, so
        // a value that the caller already filled in is kept.
        let (_env, cache) = setup();
        let mut diagnostics = PositionCacheDiagnostics {
            last_hit: Some(Time::from_origin(TimeDelta::from_micros(7))),
            last_network_result: Some(GeopositionResult::Position(create_geoposition(3))),
            ..PositionCacheDiagnostics::default()
        };
        cache.fill_diagnostics(&mut diagnostics);
        assert_eq!(
            Some(Time::from_origin(TimeDelta::from_micros(7))),
            diagnostics.last_hit
        );
        assert_eq!(None, diagnostics.last_miss);
        assert_eq!(
            Some(GeopositionResult::Position(create_geoposition(3))),
            diagnostics.last_network_result
        );
    }

    #[test]
    fn diagnostics_empty() {
        let (_env, cache) = setup();
        let diagnostics = diagnostics(&cache);
        assert_eq!(0, diagnostics.cache_size);
        assert_eq!(None, diagnostics.last_hit);
        assert_eq!(None, diagnostics.last_miss);
        assert_eq!(None, diagnostics.hit_rate);
        assert_eq!(None, diagnostics.last_network_result);
    }

    #[test]
    fn diagnostics_cache_miss() {
        let (env, cache) = setup();
        let miss_time = env.tasks.now();
        assert_eq!(
            None,
            cache.find_position(&create_default_unique_wifi_data())
        );
        let diagnostics = diagnostics(&cache);
        assert_eq!(0, diagnostics.cache_size);
        assert_eq!(None, diagnostics.last_hit);
        assert_eq!(Some(miss_time), diagnostics.last_miss);
        assert_eq!(Some(0.0), diagnostics.hit_rate);
        assert_eq!(None, diagnostics.last_network_result);
    }

    #[test]
    fn diagnostics_cache_hit() {
        let (env, cache) = setup();
        let wifi_data = create_default_unique_wifi_data();
        let position = create_geoposition(1);
        cache.cache_position(&wifi_data, &position);
        {
            let diagnostics = diagnostics(&cache);
            assert_eq!(1, diagnostics.cache_size);
            assert_eq!(None, diagnostics.last_hit);
            assert_eq!(None, diagnostics.last_miss);
            assert_eq!(None, diagnostics.hit_rate);
            assert_eq!(None, diagnostics.last_network_result);
        }
        let hit_time = env.tasks.now();
        assert_eq!(Some(position), cache.find_position(&wifi_data));
        let diagnostics = diagnostics(&cache);
        assert_eq!(1, diagnostics.cache_size);
        assert_eq!(Some(hit_time), diagnostics.last_hit);
        assert_eq!(None, diagnostics.last_miss);
        assert_eq!(Some(1.0), diagnostics.hit_rate);
        assert_eq!(None, diagnostics.last_network_result);
    }

    #[test]
    fn diagnostics_last_network_result() {
        let (_env, cache) = setup();
        let result = GeopositionResult::Position(create_geoposition(1));
        cache.set_last_used_network_position(&result);
        let diagnostics = diagnostics(&cache);
        assert_eq!(0, diagnostics.cache_size);
        assert_eq!(None, diagnostics.last_hit);
        assert_eq!(None, diagnostics.last_miss);
        assert_eq!(None, diagnostics.hit_rate);
        assert_eq!(Some(result), diagnostics.last_network_result);
    }

    #[test]
    fn key_is_mac_addresses_in_order_between_separators() {
        let mut wifi_data = WifiData::default();
        for mac in ["b", "a"] {
            wifi_data.insert(crate::types::AccessPointData {
                mac_address: mac.to_owned(),
                ..Default::default()
            });
        }
        assert_eq!("|a||b|", make_key(&wifi_data));
        assert_eq!("", make_key(&WifiData::default()));
    }
}
