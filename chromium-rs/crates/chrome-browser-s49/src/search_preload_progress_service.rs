// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/preloading/prerender/search_preload_progress_service.{h,cc}`.
//!
//! `SearchPreloadProgressService` is a keyed service that tracks the progress of
//! ongoing search preloads. The `KeyedService` base is not ported.
//!
//! Differences from the C++:
//! - `base::FeatureList::IsEnabled()` and the feature parameters read the
//!   [`FeatureList`] that the caller passes in, as the other crates do.
//! - `base::TimeTicks::Now()` reads the [`Clock`] that the service is given.
//! - The set and the blackout time are in `RefCell` and `Cell`, so that a
//!   callback of [`SearchPreloadProgressService::register_search_prewarm_finished_callback`]
//!   can call the service again. The callbacks run after the set is updated.
//! - `base::WeakPtr` is [`std::rc::Weak`]: the service is shared through an `Rc`.
//! - `base::RepeatingClosureList` is [`CallbackList`] of `()`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chrome_browser_s7::preloading_features::{
    MAX_BLACKOUT_DURATION_SECONDS, PREWARM, PREWARM_THROTTLE_PREFETCH,
};
use chromium_base::feature::FeatureList;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use content_browser_s9::prerender_handle::PrerenderLifecycleStatus;
use content_public_s2::prerender_host_id::PrerenderHostId;

/// Tracks the search preloads that have not yet received their headers.
pub struct SearchPreloadProgressService {
    ongoing_prewarms: RefCell<BTreeSet<PrerenderHostId>>,
    callbacks: CallbackList<()>,
    disabled_until: Cell<TimeTicks>,
    clock: Rc<dyn Clock>,
    weak_self: Weak<SearchPreloadProgressService>,
}

impl SearchPreloadProgressService {
    /// Creates the service. `clock` is read for the blackout period. The service
    /// is shared through an `Rc`, so that [`Self::get_weak_ptr`] can give out
    /// weak references to it.
    pub fn new(clock: Rc<dyn Clock>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            ongoing_prewarms: RefCell::new(BTreeSet::new()),
            callbacks: CallbackList::default(),
            disabled_until: Cell::new(TimeTicks::default()),
            clock,
            weak_self: weak_self.clone(),
        })
    }

    /// Returns true if there is any ongoing search prewarm that has not received
    /// its response headers.
    pub fn has_on_going_search_prewarm(&self) -> bool {
        !self.ongoing_prewarms.borrow().is_empty()
    }

    /// Returns true if the given [`PrerenderHostId`] is tracked by this service.
    pub fn is_on_going_search_prewarm(&self, host_id: PrerenderHostId) -> bool {
        self.ongoing_prewarms.borrow().contains(&host_id)
    }

    /// Returns true if the search preloads should be throttled by an ongoing
    /// search prewarm.
    pub fn should_throttle_search_preloads(&self, features: &FeatureList) -> bool {
        if !features.is_enabled(&PREWARM) {
            return false;
        }
        if !PREWARM_THROTTLE_PREFETCH.get(features) {
            return false;
        }
        self.has_on_going_search_prewarm()
    }

    /// Registers a callback to be called when all ongoing search prewarms have
    /// finished. The callback runs until the returned subscription is dropped.
    pub fn register_search_prewarm_finished_callback(
        &self,
        callback: impl Fn() + 'static,
    ) -> Subscription {
        self.callbacks.add(move |_| callback())
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<SearchPreloadProgressService> {
        self.weak_self.clone()
    }

    /// Called when a search prewarm request starts.
    pub fn on_search_prewarm_started(&self, host_id: PrerenderHostId) {
        self.ongoing_prewarms.borrow_mut().insert(host_id);
    }

    /// Called when a search prewarm request finishes, that is when it receives
    /// its headers, or fails or is cancelled. If there are no more ongoing
    /// prewarms, the finished callbacks run.
    ///
    /// # Panics
    ///
    /// Panics if `host_id` is not an ongoing search prewarm, as the C++ `CHECK`
    /// does.
    pub fn on_search_prewarm_finished(
        &self,
        host_id: PrerenderHostId,
        status: PrerenderLifecycleStatus,
        features: &FeatureList,
    ) {
        assert!(
            self.is_on_going_search_prewarm(host_id),
            "CHECK(IsOnGoingSearchPrewarm(host_id)) failed"
        );
        self.ongoing_prewarms.borrow_mut().remove(&host_id);

        if status == PrerenderLifecycleStatus::HttpBadResponse {
            self.enter_blackout_period(features);
        }

        if self.has_on_going_search_prewarm() {
            return;
        }

        self.callbacks.notify(&());
    }

    /// Disables the feature for the duration that the feature parameter gives.
    pub fn enter_blackout_period(&self, features: &FeatureList) {
        let seconds = i64::from(MAX_BLACKOUT_DURATION_SECONDS.get(features));
        self.disabled_until
            .set(self.clock.now_ticks() + TimeDelta::from_secs(seconds));
    }

    /// Returns true if prewarm should be blocked, for example after a bad HTTP
    /// response.
    pub fn should_block_prewarm(&self) -> bool {
        self.clock.now_ticks() < self.disabled_until.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    /// `SearchPreloadProgressTestObserver`. It records that the callback ran. The
    /// C++ `WaitForNotification()` is not ported, since no test here waits.
    struct TestObserver {
        was_notified: Rc<Cell<bool>>,
        _subscription: Subscription,
    }

    impl TestObserver {
        fn new(service: &SearchPreloadProgressService) -> Self {
            let was_notified = Rc::new(Cell::new(false));
            let flag = Rc::clone(&was_notified);
            let subscription =
                service.register_search_prewarm_finished_callback(move || flag.set(true));
            Self {
                was_notified,
                _subscription: subscription,
            }
        }

        fn was_notified(&self) -> bool {
            self.was_notified.get()
        }
    }

    fn service_with_clock() -> (Rc<SearchPreloadProgressService>, TestClock) {
        let clock = TestClock::default();
        let service = SearchPreloadProgressService::new(Rc::new(clock.clone()));
        (service, clock)
    }

    const SUCCESS: PrerenderLifecycleStatus = PrerenderLifecycleStatus::HTTPSuccessResponse;

    #[test]
    fn initial_state() {
        let (service, _clock) = service_with_clock();
        assert!(!service.has_on_going_search_prewarm());
    }

    #[test]
    fn start_and_finish() {
        let (service, _clock) = service_with_clock();
        let features = FeatureList::default();
        let host_id = PrerenderHostId::from_unsafe_value(1);

        service.on_search_prewarm_started(host_id);
        assert!(service.has_on_going_search_prewarm());
        assert!(service.is_on_going_search_prewarm(host_id));

        service.on_search_prewarm_finished(host_id, SUCCESS, &features);
        assert!(!service.has_on_going_search_prewarm());
        assert!(!service.is_on_going_search_prewarm(host_id));
    }

    #[test]
    fn multiple_prewarms() {
        let (service, _clock) = service_with_clock();
        let features = FeatureList::default();
        let host_id1 = PrerenderHostId::from_unsafe_value(1);
        let host_id2 = PrerenderHostId::from_unsafe_value(2);

        service.on_search_prewarm_started(host_id1);
        service.on_search_prewarm_started(host_id2);
        assert!(service.has_on_going_search_prewarm());
        assert!(service.is_on_going_search_prewarm(host_id1));
        assert!(service.is_on_going_search_prewarm(host_id2));

        service.on_search_prewarm_finished(host_id1, SUCCESS, &features);
        assert!(service.has_on_going_search_prewarm());
        assert!(!service.is_on_going_search_prewarm(host_id1));
        assert!(service.is_on_going_search_prewarm(host_id2));

        service.on_search_prewarm_finished(host_id2, SUCCESS, &features);
        assert!(!service.has_on_going_search_prewarm());
        assert!(!service.is_on_going_search_prewarm(host_id1));
        assert!(!service.is_on_going_search_prewarm(host_id2));
    }

    #[test]
    fn callbacks_notified_on_finish() {
        let (service, _clock) = service_with_clock();
        let features = FeatureList::default();
        let host_id1 = PrerenderHostId::from_unsafe_value(1);
        let host_id2 = PrerenderHostId::from_unsafe_value(2);

        service.on_search_prewarm_started(host_id1);
        service.on_search_prewarm_started(host_id2);

        let observer1 = TestObserver::new(&service);
        let observer2 = TestObserver::new(&service);

        assert!(!observer1.was_notified());
        assert!(!observer2.was_notified());

        service.on_search_prewarm_finished(host_id1, SUCCESS, &features);

        assert!(!observer1.was_notified());
        assert!(!observer2.was_notified());

        service.on_search_prewarm_finished(host_id2, SUCCESS, &features);

        assert!(observer1.was_notified());
        assert!(observer2.was_notified());
    }

    #[test]
    fn disable_feature() {
        let (service, clock) = service_with_clock();
        let features = FeatureList::default();
        assert!(!service.should_block_prewarm());

        service.enter_blackout_period(&features);
        assert!(service.should_block_prewarm());

        // Advance time by 1 day.
        clock.advance(TimeDelta::from_secs(24 * 60 * 60));
        assert!(!service.should_block_prewarm());
    }
}
