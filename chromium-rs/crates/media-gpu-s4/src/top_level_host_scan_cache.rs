// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/top_level_host_scan_cache.h` and
//! `top_level_host_scan_cache.cc`, with the tests of
//! `top_level_host_scan_cache_unittest.cc`.
//!
//! The C++ class takes raw pointers to the active host, the network cache and
//! the persistent cache. Here they are `Rc` handles to the traits that the
//! C++ types implement: `ActiveHostView`, `HostScanCache` and
//! `PersistentHostScanCache`. Timers come from `TimerFactory`, and the
//! `OneShotTimer` trait is the part of `base::OneShotTimer` that this class
//! calls.
//!
//! The cache is always held in an `Rc`, because its timers call back into it
//! through a `Weak` handle.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::Duration;

use chromeos_ash_s4::timer_factory::TimerFactory;
use chromeos_ash_s9::tether::active_host::{ActiveHost, ActiveHostStatus};
use chromeos_ash_s9::tether::host_scan_cache::{HostScanCache, Observer as HostScanCacheObserver};
use chromeos_ash_s9::tether::host_scan_cache_entry::HostScanCacheEntry;
use chromium_base::observers::ObserverList;

/// The number of minutes that a cache entry is valid before it is removed.
/// `TopLevelHostScanCache::kNumMinutesBeforeCacheEntryExpires`.
pub const NUM_MINUTES_BEFORE_CACHE_ENTRY_EXPIRES: u64 = 120;

/// The part of `ActiveHost` that this cache uses.
pub trait ActiveHostView {
    /// `ActiveHost::GetTetherNetworkGuid()`.
    fn get_tether_network_guid(&self) -> String;

    /// `ActiveHost::GetActiveHostStatus()`.
    fn get_active_host_status(&self) -> ActiveHostStatus;
}

impl ActiveHostView for ActiveHost<'_> {
    fn get_tether_network_guid(&self) -> String {
        ActiveHost::get_tether_network_guid(self)
    }

    fn get_active_host_status(&self) -> ActiveHostStatus {
        ActiveHost::get_active_host_status(self)
    }
}

/// `PersistentHostScanCache`, as far as this class uses it. The persistent
/// cache is in `chromeos-ash-s10`, which is not ported yet, so only the method
/// that this class calls is named here.
pub trait PersistentHostScanCache: HostScanCache {
    /// `GetStoredCacheEntries()`: every entry that the persistent cache holds.
    fn get_stored_cache_entries(&self) -> HashMap<String, HostScanCacheEntry>;
}

/// The part of `base::OneShotTimer` that this class calls.
pub trait OneShotTimer {
    /// `Start()`: runs `callback` after `delay`, unless the timer is stopped.
    fn start(&mut self, delay: Duration, callback: Box<dyn FnOnce()>);

    /// `Stop()`.
    fn stop(&mut self);

    /// `IsRunning()`.
    fn is_running(&self) -> bool;
}

/// `HostScanCache` implementation that talks to the network stack and the
/// persistent cache, and removes each entry after a timeout.
pub struct TopLevelHostScanCache<F>
where
    F: TimerFactory + 'static,
    F::OneShotTimer: OneShotTimer,
{
    timer_factory: RefCell<F>,
    active_host: Rc<dyn ActiveHostView>,
    network_host_scan_cache: Rc<dyn HostScanCache>,
    persistent_host_scan_cache: Rc<dyn PersistentHostScanCache>,
    is_initializing: Cell<bool>,
    is_shutting_down: Cell<bool>,
    // Maps from the Tether network GUID to a timer. While a scan result is in
    // the cache, its timer runs. If it fires, the result is removed, unless it
    // is the result of the active host.
    tether_guid_to_timer_map: RefCell<HashMap<String, Box<F::OneShotTimer>>>,
    observers: ObserverList<dyn HostScanCacheObserver>,
    weak_self: Weak<Self>,
}

impl<F> TopLevelHostScanCache<F>
where
    F: TimerFactory + 'static,
    F::OneShotTimer: OneShotTimer,
{
    /// Creates the cache and restores the entries of the persistent cache.
    pub fn new(
        timer_factory: F,
        active_host: Rc<dyn ActiveHostView>,
        network_host_scan_cache: Rc<dyn HostScanCache>,
        persistent_host_scan_cache: Rc<dyn PersistentHostScanCache>,
    ) -> Rc<Self> {
        let cache = Rc::new_cyclic(|weak| Self {
            timer_factory: RefCell::new(timer_factory),
            active_host,
            network_host_scan_cache,
            persistent_host_scan_cache,
            is_initializing: Cell::new(false),
            is_shutting_down: Cell::new(false),
            tether_guid_to_timer_map: RefCell::new(HashMap::new()),
            observers: ObserverList::default(),
            weak_self: weak.clone(),
        });
        cache.initialize_from_persistent_cache();
        cache
    }

    /// `InitializeFromPersistentCache()`. The entries are restored in the
    /// order of their GUIDs. The C++ uses the order of an unordered_map, which
    /// is unspecified; the timers are created in this order here, so that the
    /// tests can name them in advance.
    fn initialize_from_persistent_cache(&self) {
        self.is_initializing.set(true);

        let persisted_entries = self.persistent_host_scan_cache.get_stored_cache_entries();
        let mut guids: Vec<&String> = persisted_entries.keys().collect();
        guids.sort();
        for guid in guids {
            if let Some(entry) = persisted_entries.get(guid) {
                self.set_host_scan_result(entry);
            }
        }

        self.is_initializing.set(false);
    }

    /// `StartTimer()`.
    fn start_timer(&self, tether_network_guid: &str) {
        let weak = self.weak_self.clone();
        let guid = tether_network_guid.to_string();
        let mut timers = self.tether_guid_to_timer_map.borrow_mut();
        debug_assert!(timers.contains_key(tether_network_guid));
        let Some(timer) = timers.get_mut(tether_network_guid) else {
            return;
        };
        debug_assert!(!timer.is_running());
        timer.start(
            Duration::from_secs(60 * NUM_MINUTES_BEFORE_CACHE_ENTRY_EXPIRES),
            Box::new(move || {
                if let Some(cache) = weak.upgrade() {
                    cache.on_timer_fired(&guid);
                }
            }),
        );
    }

    /// `OnTimerFired()`.
    fn on_timer_fired(&self, tether_network_guid: &str) {
        if self.active_host.get_tether_network_guid() == tether_network_guid {
            // The active host must stay in the cache, so the timer runs again.
            self.start_timer(tether_network_guid);
            return;
        }

        self.remove_host_scan_result(tether_network_guid);
    }
}

impl<F> Drop for TopLevelHostScanCache<F>
where
    F: TimerFactory + 'static,
    F::OneShotTimer: OneShotTimer,
{
    fn drop(&mut self) {
        debug_assert!(self.active_host.get_active_host_status() == ActiveHostStatus::Disconnected);
        self.is_shutting_down.set(true);
        for tether_guid in self.get_tether_guids_in_cache() {
            self.remove_host_scan_result(&tether_guid);
        }
    }
}

impl<F> HostScanCache for TopLevelHostScanCache<F>
where
    F: TimerFactory + 'static,
    F::OneShotTimer: OneShotTimer,
{
    fn observers(&self) -> &ObserverList<dyn HostScanCacheObserver> {
        &self.observers
    }

    fn set_host_scan_result(&self, entry: &HostScanCacheEntry) {
        let guid = entry.tether_network_guid.as_str();
        let has_timer = self.tether_guid_to_timer_map.borrow().contains_key(guid);
        if has_timer {
            debug_assert!(self.exists_in_cache(guid));
            // A timer is already running for this entry. It is stopped here,
            // and started again below, since the entry has fresh data.
            if let Some(timer) = self.tether_guid_to_timer_map.borrow_mut().get_mut(guid) {
                timer.stop();
            }
        } else {
            // Before initialization completes, the persistent cache may hold
            // entries that the other caches do not hold yet.
            debug_assert!(self.is_initializing.get() || !self.exists_in_cache(guid));
            let timer = self.timer_factory.borrow_mut().create_one_shot_timer();
            self.tether_guid_to_timer_map
                .borrow_mut()
                .insert(guid.to_string(), timer);
        }

        self.network_host_scan_cache.set_host_scan_result(entry);
        self.persistent_host_scan_cache.set_host_scan_result(entry);

        self.start_timer(guid);
    }

    fn exists_in_cache(&self, tether_network_guid: &str) -> bool {
        let exists_in_network_cache = self
            .network_host_scan_cache
            .exists_in_cache(tether_network_guid);
        let exists_in_persistent_cache = self
            .persistent_host_scan_cache
            .exists_in_cache(tether_network_guid);
        let exists_in_timer_map = self
            .tether_guid_to_timer_map
            .borrow()
            .contains_key(tether_network_guid);

        // The caches are expected to remain in sync.
        debug_assert!(
            exists_in_network_cache == exists_in_persistent_cache
                && exists_in_persistent_cache == exists_in_timer_map
        );

        exists_in_network_cache && exists_in_persistent_cache && exists_in_timer_map
    }

    /// The C++ CHECKs that the three caches hold the same GUIDs. The network
    /// cache is not checked during shutdown, when it may already be empty.
    ///
    /// # Panics
    ///
    /// Panics if the caches do not hold the same GUIDs.
    fn get_tether_guids_in_cache(&self) -> HashSet<String> {
        let tether_guids: HashSet<String> = self
            .tether_guid_to_timer_map
            .borrow()
            .keys()
            .cloned()
            .collect();

        assert!(tether_guids == self.persistent_host_scan_cache.get_tether_guids_in_cache());
        if !self.is_shutting_down.get() {
            assert!(tether_guids == self.network_host_scan_cache.get_tether_guids_in_cache());
        }

        tether_guids
    }

    fn does_host_require_setup(&self, tether_network_guid: &str) -> bool {
        // The networking stack does not store this value, so the persistent
        // cache answers.
        self.persistent_host_scan_cache
            .does_host_require_setup(tether_network_guid)
    }

    fn remove_host_scan_result_impl(&self, tether_network_guid: &str) -> bool {
        debug_assert!(!tether_network_guid.is_empty());

        if self.active_host.get_tether_network_guid() == tether_network_guid {
            // The active host must stay in the cache.
            debug_assert!(self.exists_in_cache(tether_network_guid));
            return false;
        }

        if !self.exists_in_cache(tether_network_guid) {
            return false;
        }

        let removed_from_network = self
            .network_host_scan_cache
            .remove_host_scan_result(tether_network_guid);
        let removed_from_persistent = self
            .persistent_host_scan_cache
            .remove_host_scan_result(tether_network_guid);
        // Dropping the timer removes it from the map, and stops it.
        let removed_timer = self
            .tether_guid_to_timer_map
            .borrow_mut()
            .remove(tether_network_guid);
        let removed_from_timer_map = removed_timer.is_some();
        drop(removed_timer);

        // The caches are expected to remain in sync.
        debug_assert!(removed_from_network && removed_from_persistent && removed_from_timer_map);

        removed_from_network && removed_from_persistent && removed_from_timer_map
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use chromeos_ash_s9::tether::host_scan_cache_entry::Builder;
    use chromium_base::observers::ObserverList;

    use super::*;

    // The values of `host_scan_test_util.h`.
    const TETHER_GUID_0: &str = "kTetherGuid0";
    const TETHER_GUID_1: &str = "kTetherGuid1";
    const TETHER_GUID_2: &str = "kTetherGuid2";
    const TETHER_GUID_3: &str = "kTetherGuid3";

    const TETHER_DEVICE_NAME_0: &str = "kDeviceName0";
    const TETHER_DEVICE_NAME_1: &str = "kDeviceName1";
    const TETHER_DEVICE_NAME_2: &str = "kDeviceName2";
    const TETHER_DEVICE_NAME_3: &str = "kDeviceName3";

    const TETHER_CARRIER_0: &str = "kTetherCarrier0";
    const TETHER_CARRIER_1: &str = "kTetherCarrier1";
    const TETHER_CARRIER_2: &str = "kTetherCarrier2";
    const TETHER_CARRIER_3: &str = "kTetherCarrier3";

    const TETHER_BATTERY_PERCENTAGE_0: i32 = 20;
    const TETHER_BATTERY_PERCENTAGE_1: i32 = 40;
    const TETHER_BATTERY_PERCENTAGE_2: i32 = 60;
    const TETHER_BATTERY_PERCENTAGE_3: i32 = 80;

    const TETHER_SIGNAL_STRENGTH_0: i32 = 25;
    const TETHER_SIGNAL_STRENGTH_1: i32 = 50;
    const TETHER_SIGNAL_STRENGTH_2: i32 = 75;
    const TETHER_SIGNAL_STRENGTH_3: i32 = 100;

    const TETHER_SETUP_REQUIRED_0: bool = true;
    const TETHER_SETUP_REQUIRED_1: bool = false;
    const TETHER_SETUP_REQUIRED_2: bool = true;
    const TETHER_SETUP_REQUIRED_3: bool = false;

    /// `host_scan_test_util::CreateTestEntries()`.
    fn create_test_entries() -> HashMap<String, HostScanCacheEntry> {
        let entries = [
            (
                TETHER_GUID_0,
                TETHER_DEVICE_NAME_0,
                TETHER_CARRIER_0,
                TETHER_BATTERY_PERCENTAGE_0,
                TETHER_SIGNAL_STRENGTH_0,
                TETHER_SETUP_REQUIRED_0,
            ),
            (
                TETHER_GUID_1,
                TETHER_DEVICE_NAME_1,
                TETHER_CARRIER_1,
                TETHER_BATTERY_PERCENTAGE_1,
                TETHER_SIGNAL_STRENGTH_1,
                TETHER_SETUP_REQUIRED_1,
            ),
            (
                TETHER_GUID_2,
                TETHER_DEVICE_NAME_2,
                TETHER_CARRIER_2,
                TETHER_BATTERY_PERCENTAGE_2,
                TETHER_SIGNAL_STRENGTH_2,
                TETHER_SETUP_REQUIRED_2,
            ),
            (
                TETHER_GUID_3,
                TETHER_DEVICE_NAME_3,
                TETHER_CARRIER_3,
                TETHER_BATTERY_PERCENTAGE_3,
                TETHER_SIGNAL_STRENGTH_3,
                TETHER_SETUP_REQUIRED_3,
            ),
        ];
        entries
            .into_iter()
            .map(|(guid, name, carrier, battery, signal, setup)| {
                let entry = Builder::new()
                    .set_tether_network_guid(guid)
                    .set_device_name(name)
                    .set_carrier(carrier)
                    .set_battery_percentage(battery)
                    .set_signal_strength(signal)
                    .set_setup_required(setup)
                    .build();
                (guid.to_string(), entry)
            })
            .collect()
    }

    /// `FakeActiveHost`, with the fields that the cache reads.
    #[derive(Default)]
    struct FakeActiveHost {
        status: Cell<ActiveHostStatus>,
        tether_network_guid: RefCell<String>,
    }

    impl FakeActiveHost {
        fn set_active_host_disconnected(&self) {
            self.status.set(ActiveHostStatus::Disconnected);
            self.tether_network_guid.borrow_mut().clear();
        }

        /// The device ID is the GUID, as in `DeviceIdTetherNetworkGuidMap`.
        fn set_active_host_connected(&self, tether_network_guid: &str) {
            self.status.set(ActiveHostStatus::Connected);
            *self.tether_network_guid.borrow_mut() = tether_network_guid.to_string();
        }
    }

    impl ActiveHostView for FakeActiveHost {
        fn get_tether_network_guid(&self) -> String {
            self.tether_network_guid.borrow().clone()
        }

        fn get_active_host_status(&self) -> ActiveHostStatus {
            self.status.get()
        }
    }

    /// `FakeHostScanCache`. It is also the persistent cache of the tests.
    #[derive(Default)]
    struct FakeHostScanCache {
        cache: RefCell<HashMap<String, HostScanCacheEntry>>,
        observers: ObserverList<dyn HostScanCacheObserver>,
    }

    impl FakeHostScanCache {
        fn size(&self) -> usize {
            self.cache.borrow().len()
        }

        fn empty(&self) -> bool {
            self.cache.borrow().is_empty()
        }

        fn get_cache_entry(&self, tether_network_guid: &str) -> Option<HostScanCacheEntry> {
            self.cache.borrow().get(tether_network_guid).cloned()
        }

        fn snapshot(&self) -> HashMap<String, HostScanCacheEntry> {
            self.cache.borrow().clone()
        }
    }

    impl HostScanCache for FakeHostScanCache {
        fn observers(&self) -> &ObserverList<dyn HostScanCacheObserver> {
            &self.observers
        }

        fn set_host_scan_result(&self, entry: &HostScanCacheEntry) {
            self.cache
                .borrow_mut()
                .insert(entry.tether_network_guid.clone(), entry.clone());
        }

        fn exists_in_cache(&self, tether_network_guid: &str) -> bool {
            self.cache.borrow().contains_key(tether_network_guid)
        }

        fn get_tether_guids_in_cache(&self) -> HashSet<String> {
            self.cache.borrow().keys().cloned().collect()
        }

        fn does_host_require_setup(&self, tether_network_guid: &str) -> bool {
            self.cache
                .borrow()
                .get(tether_network_guid)
                .is_some_and(|entry| entry.setup_required)
        }

        fn remove_host_scan_result_impl(&self, tether_network_guid: &str) -> bool {
            self.cache
                .borrow_mut()
                .remove(tether_network_guid)
                .is_some()
        }
    }

    impl PersistentHostScanCache for FakeHostScanCache {
        fn get_stored_cache_entries(&self) -> HashMap<String, HostScanCacheEntry> {
            self.snapshot()
        }
    }

    #[derive(Default)]
    struct MockTimerState {
        running: bool,
        delay: Option<Duration>,
        callback: Option<Box<dyn FnOnce()>>,
    }

    #[derive(Default)]
    struct TimerFactoryState {
        // The GUIDs for the timers that are created next, in order.
        guids_for_upcoming_timers: VecDeque<String>,
        // The timers that exist, by GUID.
        timers: HashMap<String, Rc<RefCell<MockTimerState>>>,
    }

    /// `ExtendedMockTimer`. Dropping it removes it from the factory's map.
    struct MockTimer {
        guid: String,
        state: Rc<RefCell<MockTimerState>>,
        factory: Rc<RefCell<TimerFactoryState>>,
    }

    impl OneShotTimer for MockTimer {
        fn start(&mut self, delay: Duration, callback: Box<dyn FnOnce()>) {
            let mut state = self.state.borrow_mut();
            state.running = true;
            state.delay = Some(delay);
            state.callback = Some(callback);
        }

        fn stop(&mut self) {
            let callback = {
                let mut state = self.state.borrow_mut();
                state.running = false;
                state.callback.take()
            };
            drop(callback);
        }

        fn is_running(&self) -> bool {
            self.state.borrow().running
        }
    }

    impl Drop for MockTimer {
        fn drop(&mut self) {
            let removed = self.factory.borrow_mut().timers.remove(&self.guid);
            drop(removed);
        }
    }

    /// `TestTimerFactory`. It is a handle: the cache owns one clone, and the
    /// tests keep another to fire the timers.
    #[derive(Clone, Default)]
    struct TestTimerFactory {
        state: Rc<RefCell<TimerFactoryState>>,
    }

    impl TestTimerFactory {
        fn set_tether_network_guid_for_next_timer(&self, tether_network_guid: &str) {
            self.state
                .borrow_mut()
                .guids_for_upcoming_timers
                .push_back(tether_network_guid.to_string());
        }

        fn timer_state(&self, tether_network_guid: &str) -> Option<Rc<RefCell<MockTimerState>>> {
            self.state.borrow().timers.get(tether_network_guid).cloned()
        }
    }

    impl TimerFactory for TestTimerFactory {
        type OneShotTimer = MockTimer;

        fn create_one_shot_timer(&mut self) -> Box<MockTimer> {
            let guid = self
                .state
                .borrow_mut()
                .guids_for_upcoming_timers
                .pop_front()
                .expect("a GUID for the next timer");
            assert!(!guid.is_empty());

            let state = Rc::new(RefCell::new(MockTimerState::default()));
            self.state
                .borrow_mut()
                .timers
                .insert(guid.clone(), state.clone());
            Box::new(MockTimer {
                guid,
                state,
                factory: self.state.clone(),
            })
        }
    }

    /// Fires a timer, as `MockOneShotTimer::Fire()` does. The callback runs
    /// with no borrow held, because it may use the timer again.
    fn fire(state: &Rc<RefCell<MockTimerState>>) {
        let callback = {
            let mut state = state.borrow_mut();
            assert!(state.running);
            state.running = false;
            state.callback.take()
        };
        if let Some(callback) = callback {
            callback();
        }
    }

    struct TopLevelHostScanCacheTest {
        test_entries: HashMap<String, HostScanCacheEntry>,
        timer_factory: TestTimerFactory,
        fake_active_host: Rc<FakeActiveHost>,
        fake_network_host_scan_cache: Rc<FakeHostScanCache>,
        fake_persistent_host_scan_cache: Rc<FakeHostScanCache>,
        // Tracks what the cache should hold.
        expected_cache: FakeHostScanCache,
        host_scan_cache: Option<Rc<TopLevelHostScanCache<TestTimerFactory>>>,
    }

    impl TopLevelHostScanCacheTest {
        /// `SetUp()`.
        fn new() -> Self {
            let timer_factory = TestTimerFactory::default();
            let fake_active_host = Rc::new(FakeActiveHost::default());
            let fake_network_host_scan_cache = Rc::new(FakeHostScanCache::default());
            let fake_persistent_host_scan_cache = Rc::new(FakeHostScanCache::default());
            let host_scan_cache = TopLevelHostScanCache::new(
                timer_factory.clone(),
                fake_active_host.clone(),
                fake_network_host_scan_cache.clone(),
                fake_persistent_host_scan_cache.clone(),
            );
            Self {
                test_entries: create_test_entries(),
                timer_factory,
                fake_active_host,
                fake_network_host_scan_cache,
                fake_persistent_host_scan_cache,
                expected_cache: FakeHostScanCache::default(),
                host_scan_cache: Some(host_scan_cache),
            }
        }

        fn cache(&self) -> &Rc<TopLevelHostScanCache<TestTimerFactory>> {
            self.host_scan_cache.as_ref().expect("a cache")
        }

        fn test_entry(&self, guid: &str) -> HostScanCacheEntry {
            self.test_entries.get(guid).expect("a test entry").clone()
        }

        fn fire_timer(&mut self, tether_network_guid: &str) {
            let state = self
                .timer_factory
                .timer_state(tether_network_guid)
                .expect("a timer");
            fire(&state);

            // If the device whose timer fired is not the active host, it is
            // removed from the cache.
            if self.fake_active_host.get_tether_network_guid() != tether_network_guid {
                self.expected_cache
                    .remove_host_scan_result(tether_network_guid);
            }
        }

        fn set_active_host(&self, tether_network_guid: &str) {
            if tether_network_guid.is_empty() {
                self.fake_active_host.set_active_host_disconnected();
            } else {
                self.fake_active_host
                    .set_active_host_connected(tether_network_guid);
            }
        }

        fn set_host_scan_result(&mut self, entry: &HostScanCacheEntry) {
            self.timer_factory
                .set_tether_network_guid_for_next_timer(&entry.tether_network_guid);
            self.cache().set_host_scan_result(entry);
            self.expected_cache.set_host_scan_result(entry);
        }

        fn remove_host_scan_result(&mut self, tether_network_guid: &str) {
            self.cache().remove_host_scan_result(tether_network_guid);
            if self.fake_active_host.get_tether_network_guid() != tether_network_guid {
                self.expected_cache
                    .remove_host_scan_result(tether_network_guid);
            }
        }

        /// `VerifyCacheContainsExpectedContents()`.
        fn verify_cache_contains_expected_contents(&self, expected_size: usize) {
            assert_eq!(expected_size, self.expected_cache.size());
            assert_eq!(expected_size, self.fake_network_host_scan_cache.size());
            assert_eq!(expected_size, self.fake_persistent_host_scan_cache.size());
            assert_eq!(
                self.expected_cache.get_tether_guids_in_cache(),
                self.cache().get_tether_guids_in_cache()
            );

            for (tether_network_guid, expected_entry) in self.expected_cache.snapshot() {
                let network_entry = self
                    .fake_network_host_scan_cache
                    .get_cache_entry(&tether_network_guid)
                    .expect("an entry in the network cache");
                let persistent_entry = self
                    .fake_persistent_host_scan_cache
                    .get_cache_entry(&tether_network_guid)
                    .expect("an entry in the persistent cache");

                assert_eq!(expected_entry.device_name, network_entry.device_name);
                assert_eq!(expected_entry.device_name, persistent_entry.device_name);
                assert_eq!(expected_entry.carrier, network_entry.carrier);
                assert_eq!(expected_entry.carrier, persistent_entry.carrier);
                assert_eq!(
                    expected_entry.battery_percentage,
                    network_entry.battery_percentage
                );
                assert_eq!(
                    expected_entry.battery_percentage,
                    persistent_entry.battery_percentage
                );
                assert_eq!(
                    expected_entry.signal_strength,
                    network_entry.signal_strength
                );
                assert_eq!(
                    expected_entry.signal_strength,
                    persistent_entry.signal_strength
                );
                assert_eq!(expected_entry.setup_required, network_entry.setup_required);
                assert_eq!(
                    expected_entry.setup_required,
                    persistent_entry.setup_required
                );

                // Each entry has a running timer.
                let timer = self
                    .timer_factory
                    .timer_state(&tether_network_guid)
                    .expect("a timer for the entry");
                assert!(timer.borrow().running);
            }
        }
    }

    #[test]
    fn test_set_scan_results_and_let_them_expire() {
        let mut test = TopLevelHostScanCacheTest::new();
        let entry_0 = test.test_entry(TETHER_GUID_0);
        let entry_1 = test.test_entry(TETHER_GUID_1);
        let entry_2 = test.test_entry(TETHER_GUID_2);
        let entry_3 = test.test_entry(TETHER_GUID_3);

        test.set_host_scan_result(&entry_0);
        test.verify_cache_contains_expected_contents(1);
        test.set_host_scan_result(&entry_1);
        test.verify_cache_contains_expected_contents(2);
        test.set_host_scan_result(&entry_2);
        test.verify_cache_contains_expected_contents(3);
        test.set_host_scan_result(&entry_3);
        test.verify_cache_contains_expected_contents(4);

        test.fire_timer(TETHER_GUID_0);
        test.verify_cache_contains_expected_contents(3);
        test.fire_timer(TETHER_GUID_1);
        test.verify_cache_contains_expected_contents(2);
        test.fire_timer(TETHER_GUID_2);
        test.verify_cache_contains_expected_contents(1);
        test.fire_timer(TETHER_GUID_3);
        test.verify_cache_contains_expected_contents(0);
    }

    #[test]
    fn test_set_scan_result_then_update_and_remove() {
        let mut test = TopLevelHostScanCacheTest::new();
        let entry_0 = test.test_entry(TETHER_GUID_0);
        test.set_host_scan_result(&entry_0);
        test.verify_cache_contains_expected_contents(1);

        // Change the fields of the GUID 0 entry to those of GUID 1.
        let updated_entry = Builder::new()
            .set_tether_network_guid(TETHER_GUID_0)
            .set_device_name(TETHER_DEVICE_NAME_0)
            .set_carrier(TETHER_CARRIER_1)
            .set_battery_percentage(TETHER_BATTERY_PERCENTAGE_1)
            .set_signal_strength(TETHER_SIGNAL_STRENGTH_1)
            .set_setup_required(TETHER_SETUP_REQUIRED_1)
            .build();
        test.set_host_scan_result(&updated_entry);
        test.verify_cache_contains_expected_contents(1);

        test.remove_host_scan_result(TETHER_GUID_0);
        test.verify_cache_contains_expected_contents(0);
    }

    #[test]
    fn test_set_scan_result_set_active_host() {
        let mut test = TopLevelHostScanCacheTest::new();
        let entry_0 = test.test_entry(TETHER_GUID_0);
        test.set_host_scan_result(&entry_0);
        test.verify_cache_contains_expected_contents(1);

        // Make GUID 0 the active host.
        test.set_active_host(TETHER_GUID_0);

        // The active host cannot be removed.
        test.remove_host_scan_result(TETHER_GUID_0);
        test.verify_cache_contains_expected_contents(1);

        // Its timer firing does not remove it either.
        test.fire_timer(TETHER_GUID_0);
        test.verify_cache_contains_expected_contents(1);

        // Without an active host, the removal succeeds.
        test.set_active_host("");
        test.remove_host_scan_result(TETHER_GUID_0);
        assert!(test.expected_cache.empty());
        test.verify_cache_contains_expected_contents(0);
    }

    #[test]
    fn test_recovers_from_crash_and_cleans_up_when_deleted() {
        let mut test = TopLevelHostScanCacheTest::new();
        // Delete the cache from `new()`: this test starts it again.
        test.host_scan_cache = None;

        // Put GUIDs 0 and 1 into the persistent cache.
        let entry_0 = test.test_entry(TETHER_GUID_0);
        let entry_1 = test.test_entry(TETHER_GUID_1);
        test.fake_persistent_host_scan_cache
            .set_host_scan_result(&entry_0);
        test.fake_persistent_host_scan_cache
            .set_host_scan_result(&entry_1);

        // They are expected in the cache after it is created.
        test.expected_cache.set_host_scan_result(&entry_0);
        test.expected_cache.set_host_scan_result(&entry_1);

        // Name the GUIDs of the timers in the order that the cache creates
        // them.
        test.timer_factory = TestTimerFactory::default();
        let persisted_entries = test
            .fake_persistent_host_scan_cache
            .get_stored_cache_entries();
        let mut guids: Vec<&String> = persisted_entries.keys().collect();
        guids.sort();
        for guid in guids {
            test.timer_factory
                .set_tether_network_guid_for_next_timer(guid);
        }

        // The new cache takes in the persisted results without being told.
        test.host_scan_cache = Some(TopLevelHostScanCache::new(
            test.timer_factory.clone(),
            test.fake_active_host.clone(),
            test.fake_network_host_scan_cache.clone(),
            test.fake_persistent_host_scan_cache.clone(),
        ));
        test.verify_cache_contains_expected_contents(2);

        // The timers of the restored results work: GUID 0 fires.
        test.fire_timer(TETHER_GUID_0);
        test.verify_cache_contains_expected_contents(1);
        assert!(test.cache().exists_in_cache(TETHER_GUID_1));

        // Deleting the cache empties both sub-caches, as on logout.
        test.host_scan_cache = None;
        assert!(test.fake_network_host_scan_cache.empty());
        assert!(test.fake_persistent_host_scan_cache.empty());
    }
}
