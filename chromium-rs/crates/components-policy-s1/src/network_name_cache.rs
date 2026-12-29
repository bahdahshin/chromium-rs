// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Caches the name (SSID) of the Wi-Fi network the device is connected to.
//!
//! Ports `components/policy/core/common/cloud/network_name_cache.h` and `.cc`.
//!
//! The C++ runs the Wi-Fi query on a dedicated thread and posts the reply back.
//! Here the query runs on a [`BackgroundSequence`] that the caller supplies, and
//! the reply is delivered on the sequence of the owner, which is a
//! [`TaskQueue`]. The timeout timer is a delayed task on the same queue, and the
//! clock is the queue's clock. Network changes arrive through
//! `NetworkChangeNotifier`.

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_base_s5::network_change_notifier::{
    ConnectionType, NetworkChangeNotifier, NetworkChangeObserver,
};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Returns the network name. It runs on the background sequence.
pub type Provider = Rc<dyn Fn() -> String>;

/// Runs queries on a background sequence.
///
/// Queries run in the order they are posted, one at a time, so a hung query
/// blocks at most one worker. `reply` must run on the sequence of the owner
/// (for example by posting it to the owner's [`TaskQueue`]), and it is called
/// with the result of the query.
pub trait BackgroundSequence {
    fn post_query(&self, query: Box<dyn FnOnce() -> String>, reply: Box<dyn FnOnce(String)>);
}

const HAS_VALUE_ON_READ: &str = "Enterprise.NetworkNameCache.HasValueOnRead";
const QUERY_RESULT: &str = "Enterprise.NetworkNameCache.QueryResult";
const QUERY_DURATION: &str = "Enterprise.NetworkNameCache.QueryDuration";
const WAIT_OUTCOME: &str = "Enterprise.NetworkNameCache.WaitOutcome";
const WAIT_DURATION: &str = "Enterprise.NetworkNameCache.WaitDuration";

/// How a wait ended. The values are persisted to logs and must not be
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaitOutcome {
    AlreadyCompleted = 0,
    Completed = 1,
    TimedOut = 2,
    Canceled = 3,
}

/// A caller that waits for the refresh to finish.
struct Waiter {
    deadline: TimeTicks,
    wait_started_at: TimeTicks,
    callback: Box<dyn FnOnce()>,
}

impl Waiter {
    fn new(deadline: TimeTicks, wait_started_at: TimeTicks, callback: Box<dyn FnOnce()>) -> Self {
        Self {
            deadline,
            wait_started_at,
            callback,
        }
    }
}

/// Runs a query, and records how long it took and whether it found a name.
fn query_network_name(provider: &Provider, queue: &TaskQueue, histograms: &Histograms) -> String {
    let started = queue.now_ticks();
    let network_name = provider();
    let elapsed = queue.now_ticks() - started;
    histograms.record(QUERY_DURATION, elapsed.in_millis());
    histograms.record(QUERY_RESULT, i64::from(!network_name.is_empty()));
    network_name
}

/// The state of the cache. It is shared with the queries, replies, timers and
/// network change observer, which hold weak references.
struct Inner {
    default_provider: Provider,
    provider: RefCell<Provider>,
    network_name: RefCell<String>,
    // Whether `GetNetworkName()` or `WaitForRefresh()` has been called. Until
    // then, no query is made.
    requested: Cell<bool>,
    refresh_in_progress: Cell<bool>,
    refresh_started_at: Cell<TimeTicks>,
    waiters: RefCell<Vec<Waiter>>,
    // Changed by `cancel_all()`. Queries and replies of an older generation do
    // nothing, as the C++ `CancelableTaskTracker` drops them.
    generation: Cell<u64>,
    background: Rc<dyn BackgroundSequence>,
    queue: TaskQueue,
    histograms: Histograms,
    // Bounds how long the waiters wait for a hanging background query.
    timeout_timer: Cell<Option<TaskId>>,
    timer_deadline: Cell<TimeTicks>,
}

impl Inner {
    fn record_outcome(&self, outcome: WaitOutcome) {
        self.histograms.record(WAIT_OUTCOME, outcome as i64);
    }

    fn cancel_all(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
    }

    fn get_network_name(self: &Rc<Self>) -> String {
        if !self.requested.get() {
            self.requested.set(true);
            self.refresh();
        }
        let network_name = self.network_name.borrow().clone();
        self.histograms
            .record(HAS_VALUE_ON_READ, i64::from(!network_name.is_empty()));
        network_name
    }

    fn wait_for_refresh(self: &Rc<Self>, timeout: TimeDelta, callback: Box<dyn FnOnce()>) {
        if !self.requested.get() {
            self.requested.set(true);
            self.refresh();
        }
        if !self.refresh_in_progress.get() {
            self.record_outcome(WaitOutcome::AlreadyCompleted);
            callback();
            return;
        }
        let now = self.queue.now_ticks();
        let deadline = self.refresh_started_at.get() + timeout;
        if timeout <= TimeDelta::ZERO || now >= deadline {
            // Only this caller expires. Earlier waiters with longer timeouts
            // keep waiting for their own deadline.
            self.record_outcome(WaitOutcome::TimedOut);
            callback();
            return;
        }
        self.waiters
            .borrow_mut()
            .push(Waiter::new(deadline, now, callback));
        self.update_timeout_timer(now);
    }

    fn set_provider_for_testing(self: &Rc<Self>, provider: Option<Provider>) {
        let provider = provider.unwrap_or_else(|| Rc::clone(&self.default_provider));
        *self.provider.borrow_mut() = provider;
        self.network_name.borrow_mut().clear();
        if self.requested.get() {
            self.refresh();
        }
    }

    fn on_network_changed(self: &Rc<Self>, connection_type: ConnectionType) {
        // The observer is always notified with `None` before the new connection
        // type, so the cached name is cleared right away and repopulated once
        // the query for the new network completes.
        self.network_name.borrow_mut().clear();
        if !self.requested.get() || connection_type == ConnectionType::None {
            self.cancel_all();
            self.refresh_in_progress.set(false);
            self.stop_timeout_timer();
            let canceled_waiters = std::mem::take(&mut *self.waiters.borrow_mut());
            let now = self.queue.now_ticks();
            self.run_waiters(canceled_waiters, now, WaitOutcome::Canceled);
            return;
        }
        self.refresh();
    }

    fn refresh(self: &Rc<Self>) {
        // Supersedes earlier queries: queued ones never run the provider, and the
        // reply of one that is running is dropped.
        self.cancel_all();
        self.stop_timeout_timer();
        let stale_waiters = std::mem::take(&mut *self.waiters.borrow_mut());
        self.refresh_in_progress.set(true);
        let started = self.queue.now_ticks();
        self.refresh_started_at.set(started);

        let generation = self.generation.get();
        let provider = Rc::clone(&self.provider.borrow());
        // Weak references, so that a query or reply after the cache is gone does
        // nothing.
        let query_inner: Weak<Inner> = Rc::downgrade(self);
        let reply_inner: Weak<Inner> = Rc::downgrade(self);
        let query_queue = self.queue.clone();
        let query_histograms = self.histograms.clone();
        let query = move || match query_inner.upgrade() {
            Some(inner) if inner.generation.get() == generation => {
                query_network_name(&provider, &query_queue, &query_histograms)
            }
            _ => String::new(),
        };
        let reply = move |network_name: String| {
            if let Some(inner) = reply_inner.upgrade() {
                if inner.generation.get() == generation {
                    inner.on_refreshed(network_name);
                }
            }
        };
        self.background.post_query(Box::new(query), Box::new(reply));
        self.run_waiters(stale_waiters, started, WaitOutcome::Canceled);
    }

    fn on_refreshed(self: &Rc<Self>, network_name: String) {
        *self.network_name.borrow_mut() = network_name;
        self.refresh_in_progress.set(false);
        self.stop_timeout_timer();
        let completed_waiters = std::mem::take(&mut *self.waiters.borrow_mut());
        let now = self.queue.now_ticks();
        self.run_waiters(completed_waiters, now, WaitOutcome::Completed);
    }

    fn on_refresh_timeout(self: &Rc<Self>) {
        let now = self.queue.now_ticks();
        let (expired_waiters, kept_waiters): (Vec<Waiter>, Vec<Waiter>) =
            std::mem::take(&mut *self.waiters.borrow_mut())
                .into_iter()
                .partition(|waiter| waiter.deadline <= now);
        *self.waiters.borrow_mut() = kept_waiters;
        self.update_timeout_timer(now);
        self.run_waiters(expired_waiters, now, WaitOutcome::TimedOut);
    }

    fn update_timeout_timer(self: &Rc<Self>, now: TimeTicks) {
        let min_deadline = self
            .waiters
            .borrow()
            .iter()
            .map(|waiter| waiter.deadline)
            .min();
        let Some(min_deadline) = min_deadline else {
            self.stop_timeout_timer();
            return;
        };
        let running = self
            .timeout_timer
            .get()
            .is_some_and(|id| self.queue.is_pending(id));
        if !running || self.timer_deadline.get() > min_deadline {
            self.timer_deadline.set(min_deadline);
            if let Some(id) = self.timeout_timer.take() {
                self.queue.cancel(id);
            }
            let delay = std::cmp::max(TimeDelta::ZERO, min_deadline - now);
            let inner: Weak<Inner> = Rc::downgrade(self);
            let id = self.queue.post_delayed(delay, move || {
                if let Some(inner) = inner.upgrade() {
                    inner.timeout_timer.set(None);
                    inner.on_refresh_timeout();
                }
            });
            self.timeout_timer.set(Some(id));
        }
    }

    fn stop_timeout_timer(&self) {
        if let Some(id) = self.timeout_timer.take() {
            self.queue.cancel(id);
        }
        self.timer_deadline.set(TimeTicks::default());
    }

    /// Runs the callbacks in order. No borrow is held while they run, so a
    /// callback may call back into the cache. Stops if the cache is destroyed
    /// during a callback.
    fn run_waiters(self: &Rc<Self>, waiters: Vec<Waiter>, now: TimeTicks, outcome: WaitOutcome) {
        let weak: Weak<Inner> = Rc::downgrade(self);
        for waiter in waiters {
            if weak.upgrade().is_none() {
                return;
            }
            self.record_outcome(outcome);
            self.histograms
                .record(WAIT_DURATION, (now - waiter.wait_started_at).in_millis());
            (waiter.callback)();
        }
    }
}

/// Forwards the network change events to the cache, while the cache is alive.
struct NetworkChangeForwarder {
    inner: Weak<Inner>,
}

impl NetworkChangeObserver for NetworkChangeForwarder {
    fn on_network_changed(&self, connection_type: ConnectionType) {
        if let Some(inner) = self.inner.upgrade() {
            inner.on_network_changed(connection_type);
        }
    }
}

/// Caches the name of the Wi-Fi network. The cache is created, used and dropped
/// on the sequence of its [`TaskQueue`].
pub struct NetworkNameCache {
    inner: Rc<Inner>,
    observer: Rc<dyn NetworkChangeObserver>,
}

impl NetworkNameCache {
    /// Creates a cache that queries the Wi-Fi name with `wifi_ssid`, which is
    /// the C++ `net::GetWifiSSID()`. The caller supplies it, since the function
    /// is not in `net-base-s5`.
    pub fn new_with_wifi_ssid(
        wifi_ssid: Provider,
        background: Rc<dyn BackgroundSequence>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self::new(
            Rc::clone(&wifi_ssid),
            wifi_ssid,
            background,
            queue,
            histograms,
        )
    }

    /// Creates a cache that uses `provider` to query the network name.
    /// `wifi_ssid` is the provider that `set_provider_for_testing(None)`
    /// restores.
    pub fn create_for_testing(
        provider: Provider,
        wifi_ssid: Provider,
        background: Rc<dyn BackgroundSequence>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self::new(provider, wifi_ssid, background, queue, histograms)
    }

    fn new(
        provider: Provider,
        default_provider: Provider,
        background: Rc<dyn BackgroundSequence>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        let inner = Rc::new(Inner {
            default_provider,
            provider: RefCell::new(provider),
            network_name: RefCell::new(String::new()),
            requested: Cell::new(false),
            refresh_in_progress: Cell::new(false),
            refresh_started_at: Cell::new(TimeTicks::default()),
            waiters: RefCell::new(Vec::new()),
            generation: Cell::new(0),
            background,
            queue,
            histograms,
            timeout_timer: Cell::new(None),
            timer_deadline: Cell::new(TimeTicks::default()),
        });
        let observer: Rc<dyn NetworkChangeObserver> = Rc::new(NetworkChangeForwarder {
            inner: Rc::downgrade(&inner),
        });
        NetworkChangeNotifier::add_network_change_observer(&observer);
        Self { inner, observer }
    }

    /// Returns the last known network name. Returns an empty string if the name
    /// is not known yet, is being refreshed, or the device is offline. The first
    /// call starts the initial background query.
    pub fn get_network_name(&self) -> String {
        self.inner.get_network_name()
    }

    /// Runs `callback` once the current (or initial) background refresh has
    /// finished, or once `timeout` has passed since the refresh started. It runs
    /// at once if the refresh has finished already, or if `timeout` is not
    /// positive. If the cache is dropped first, `callback` is dropped without
    /// running.
    pub fn wait_for_refresh(&self, timeout: TimeDelta, callback: Box<dyn FnOnce()>) {
        self.inner.wait_for_refresh(timeout, callback);
    }

    /// Replaces the provider, clears the cached name, and queries it again if it
    /// was requested before. `None` restores the Wi-Fi provider.
    pub fn set_provider_for_testing(&self, provider: Option<Provider>) {
        self.inner.set_provider_for_testing(provider);
    }
}

impl Drop for NetworkNameCache {
    fn drop(&mut self) {
        NetworkChangeNotifier::remove_network_change_observer(&self.observer);
        // Drops the replies of the queries in flight, and the pending timer.
        self.inner.cancel_all();
        self.inner.stop_timeout_timer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    type Query = Box<dyn FnOnce() -> String>;
    type Reply = Box<dyn FnOnce(String)>;

    /// A background sequence that the test drives. A query is started, which runs
    /// the provider, and then it is finished, which posts its reply. Until a query
    /// is finished, the ones behind it wait, as in a sequenced task runner. This is
    /// how the tests model a hung provider.
    #[derive(Default)]
    struct FakeBackground {
        queue: TaskQueue,
        pending: RefCell<VecDeque<(Query, Reply)>>,
        running: RefCell<Option<(String, Reply)>>,
    }

    impl BackgroundSequence for FakeBackground {
        fn post_query(&self, query: Query, reply: Reply) {
            self.pending.borrow_mut().push_back((query, reply));
        }
    }

    impl FakeBackground {
        /// Starts the next query, unless one is running. Returns false if none
        /// was started.
        fn start_next(&self) -> bool {
            if self.running.borrow().is_some() {
                return false;
            }
            let next = self.pending.borrow_mut().pop_front();
            let Some((query, reply)) = next else {
                return false;
            };
            // No borrow is held while the query runs.
            let network_name = query();
            *self.running.borrow_mut() = Some((network_name, reply));
            true
        }

        /// Finishes the running query, and posts its reply to the owner queue.
        fn finish_running(&self) -> bool {
            let running = self.running.borrow_mut().take();
            let Some((network_name, reply)) = running else {
                return false;
            };
            self.queue.post(move || reply(network_name));
            true
        }

        /// Runs the queries and their replies until nothing is left to do.
        fn run_all(&self) {
            loop {
                let progressed = self.start_next() || self.finish_running();
                self.queue.run_until_idle();
                if !progressed {
                    break;
                }
            }
        }
    }

    struct Harness {
        queue: TaskQueue,
        background: Rc<FakeBackground>,
        histograms: Histograms,
    }

    impl Harness {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let background = Rc::new(FakeBackground {
                queue: queue.clone(),
                ..Default::default()
            });
            Self {
                queue,
                background,
                histograms: Histograms::default(),
            }
        }

        fn cache(&self, provider: impl Fn() -> String + 'static) -> NetworkNameCache {
            NetworkNameCache::create_for_testing(
                Rc::new(provider),
                Rc::new(|| String::from("WifiSsid")),
                self.background.clone(),
                self.queue.clone(),
                self.histograms.clone(),
            )
        }
    }

    /// Simulates a network change. The tests call the observer directly, since
    /// `NetworkChangeNotifier` does not deliver events to them.
    fn notify(cache: &NetworkNameCache, connection_type: ConnectionType) {
        cache.inner.on_network_changed(connection_type);
    }

    #[test]
    fn does_not_query_until_requested() {
        let h = Harness::new();
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let cache = h.cache(move || {
            counter.set(counter.get() + 1);
            String::from("WiFi")
        });

        notify(&cache, ConnectionType::Wifi);
        h.background.run_all();
        assert_eq!(0, calls.get());

        assert_eq!("", cache.get_network_name());
        h.background.run_all();
        assert_eq!("WiFi", cache.get_network_name());
        assert_eq!(1, calls.get());
    }

    #[test]
    fn does_not_block_calling_thread_when_provider_hangs() {
        let h = Harness::new();
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let cache = h.cache(move || {
            counter.set(counter.get() + 1);
            String::from("EnterpriseWiFi-5G")
        });

        // The query is queued behind nothing, but has not run yet, so the read
        // returns at once with no name.
        assert_eq!("", cache.get_network_name());
        assert_eq!(0, calls.get());
        assert_eq!("", cache.get_network_name());

        h.background.start_next();
        assert_eq!(1, calls.get());
        assert_eq!("", cache.get_network_name());

        h.background.finish_running();
        h.queue.run_until_idle();
        assert_eq!(1, calls.get());
        assert_eq!("EnterpriseWiFi-5G", cache.get_network_name());
    }

    #[test]
    fn refreshes_on_network_change_and_clears_on_disconnect() {
        let h = Harness::new();
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let cache = h.cache(move || {
            counter.set(counter.get() + 1);
            if counter.get() == 1 {
                String::from("WiFi-Network-1")
            } else {
                String::from("WiFi-Network-2")
            }
        });

        assert_eq!("", cache.get_network_name());
        h.background.run_all();
        assert_eq!("WiFi-Network-1", cache.get_network_name());

        notify(&cache, ConnectionType::None);
        h.queue.run_until_idle();
        assert_eq!("", cache.get_network_name());
        assert_eq!(1, calls.get());

        notify(&cache, ConnectionType::Wifi);
        h.background.run_all();
        assert_eq!("WiFi-Network-2", cache.get_network_name());
        assert_eq!(2, calls.get());
    }

    #[test]
    fn supersedes_queries_while_provider_hangs() {
        let h = Harness::new();
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let cache = h.cache(move || {
            counter.set(counter.get() + 1);
            if counter.get() == 1 {
                String::from("StaleWiFi")
            } else {
                String::from("FreshWiFi")
            }
        });

        assert_eq!("", cache.get_network_name());
        // The first query is running and hangs until it is finished.
        assert!(h.background.start_next());
        assert_eq!(1, calls.get());

        notify(&cache, ConnectionType::None);
        notify(&cache, ConnectionType::Wifi);
        notify(&cache, ConnectionType::Wifi);
        h.queue.run_until_idle();
        assert_eq!(1, calls.get());
        assert_eq!("", cache.get_network_name());

        // The stale reply is dropped. The superseded query never runs the
        // provider, and the last one does.
        h.background.run_all();
        assert_eq!(2, calls.get());
        assert_eq!("FreshWiFi", cache.get_network_name());
    }

    #[test]
    fn set_provider_for_testing_drops_in_flight_result() {
        let h = Harness::new();
        let cache = h.cache(|| String::from("OldProviderWiFi"));

        assert_eq!("", cache.get_network_name());
        assert!(h.background.start_next());

        cache.set_provider_for_testing(Some(Rc::new(|| String::from("NewProviderWiFi"))));
        assert!(h.background.finish_running());
        h.queue.run_until_idle();
        h.background.run_all();
        assert_eq!("NewProviderWiFi", cache.get_network_name());
    }

    #[test]
    fn destroying_cache_drops_in_flight_reply() {
        let h = Harness::new();
        let cache = h.cache(|| String::from("WiFi"));

        assert_eq!("", cache.get_network_name());
        assert!(h.background.start_next());
        drop(cache);
        assert!(h.background.finish_running());
        h.queue.run_until_idle();
    }

    #[test]
    fn records_histograms() {
        let h = Harness::new();
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let cache = h.cache(move || {
            counter.set(counter.get() + 1);
            if counter.get() == 1 {
                String::from("CorpWiFi")
            } else {
                String::new()
            }
        });

        // The initial read misses while the first background query is queued.
        assert_eq!("", cache.get_network_name());
        assert_eq!(
            vec![0],
            h.histograms
                .samples("Enterprise.NetworkNameCache.HasValueOnRead")
        );
        h.background.run_all();
        assert_eq!(
            vec![1],
            h.histograms
                .samples("Enterprise.NetworkNameCache.QueryResult")
        );
        assert_eq!(
            1,
            h.histograms
                .total("Enterprise.NetworkNameCache.QueryDuration")
        );

        assert_eq!("CorpWiFi", cache.get_network_name());
        assert_eq!(
            1,
            h.histograms
                .count("Enterprise.NetworkNameCache.HasValueOnRead", 0)
        );
        assert_eq!(
            1,
            h.histograms
                .count("Enterprise.NetworkNameCache.HasValueOnRead", 1)
        );

        // A refresh that returns an empty name records false for QueryResult.
        notify(&cache, ConnectionType::Ethernet);
        h.background.run_all();
        assert_eq!(
            1,
            h.histograms
                .count("Enterprise.NetworkNameCache.QueryResult", 1)
        );
        assert_eq!(
            1,
            h.histograms
                .count("Enterprise.NetworkNameCache.QueryResult", 0)
        );
        assert_eq!(
            2,
            h.histograms
                .total("Enterprise.NetworkNameCache.QueryDuration")
        );
        assert_eq!("", cache.get_network_name());
        assert_eq!(
            2,
            h.histograms
                .count("Enterprise.NetworkNameCache.HasValueOnRead", 0)
        );
        assert_eq!(
            1,
            h.histograms
                .count("Enterprise.NetworkNameCache.HasValueOnRead", 1)
        );
    }

    #[test]
    fn wait_for_refresh_populates_before_invoking_callback() {
        let h = Harness::new();
        let cache = h.cache(|| String::from("CorpWiFi"));

        let invoked = Rc::new(Cell::new(false));
        let flag = invoked.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(2), Box::new(move || flag.set(true)));
        h.background.run_all();
        assert!(invoked.get());
        assert_eq!("CorpWiFi", cache.get_network_name());
        assert_eq!(
            vec![WaitOutcome::Completed as i64],
            h.histograms
                .samples("Enterprise.NetworkNameCache.WaitOutcome")
        );
        assert_eq!(
            1,
            h.histograms
                .total("Enterprise.NetworkNameCache.WaitDuration")
        );

        // Later waits invoke their callback at once.
        let invoked_sync = Rc::new(Cell::new(false));
        let flag = invoked_sync.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(2), Box::new(move || flag.set(true)));
        assert!(invoked_sync.get());
        assert_eq!(
            1,
            h.histograms.count(
                "Enterprise.NetworkNameCache.WaitOutcome",
                WaitOutcome::AlreadyCompleted as i64
            )
        );
        assert_eq!(
            1,
            h.histograms
                .total("Enterprise.NetworkNameCache.WaitDuration")
        );
    }

    #[test]
    fn wait_for_refresh_invokes_synchronously_after_empty_name() {
        let h = Harness::new();
        let cache = h.cache(String::new);

        let invoked = Rc::new(Cell::new(false));
        let flag = invoked.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(2), Box::new(move || flag.set(true)));
        h.background.run_all();
        assert!(invoked.get());
        assert_eq!("", cache.get_network_name());

        // A completed empty query does not block later waiters.
        let invoked_sync = Rc::new(Cell::new(false));
        let flag = invoked_sync.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(2), Box::new(move || flag.set(true)));
        assert!(invoked_sync.get());
        assert_eq!(
            1,
            h.histograms.count(
                "Enterprise.NetworkNameCache.WaitOutcome",
                WaitOutcome::Completed as i64
            )
        );
        assert_eq!(
            1,
            h.histograms.count(
                "Enterprise.NetworkNameCache.WaitOutcome",
                WaitOutcome::AlreadyCompleted as i64
            )
        );
    }

    #[test]
    fn wait_for_refresh_times_out_when_provider_hangs() {
        let h = Harness::new();
        let cache = h.cache(|| String::from("LateWiFi"));

        let first = Rc::new(Cell::new(false));
        let flag = first.clone();
        cache.wait_for_refresh(TimeDelta::from_millis(50), Box::new(move || flag.set(true)));
        // The provider hangs: the query is running, and its reply is withheld.
        assert!(h.background.start_next());
        h.queue.fast_forward_by(TimeDelta::from_millis(50));
        assert!(first.get());
        assert_eq!("", cache.get_network_name());
        assert_eq!(
            vec![WaitOutcome::TimedOut as i64],
            h.histograms
                .samples("Enterprise.NetworkNameCache.WaitOutcome")
        );
        assert_eq!(
            1,
            h.histograms
                .total("Enterprise.NetworkNameCache.WaitDuration")
        );

        // A later wait starts after the refresh started and its timeout passed.
        let second = Rc::new(Cell::new(false));
        let flag = second.clone();
        cache.wait_for_refresh(TimeDelta::from_millis(50), Box::new(move || flag.set(true)));
        assert!(second.get());
        assert_eq!(
            2,
            h.histograms.count(
                "Enterprise.NetworkNameCache.WaitOutcome",
                WaitOutcome::TimedOut as i64
            )
        );
        assert_eq!(
            1,
            h.histograms
                .total("Enterprise.NetworkNameCache.WaitDuration")
        );

        assert!(h.background.finish_running());
        h.queue.run_until_idle();
        assert_eq!("LateWiFi", cache.get_network_name());
    }

    #[test]
    fn wait_for_refresh_shorter_timeout_does_not_expire_earlier_waiter() {
        let h = Harness::new();
        let cache = h.cache(|| String::from("LateWiFi"));

        let long_wait = Rc::new(Cell::new(false));
        let flag = long_wait.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(30), Box::new(move || flag.set(true)));
        assert!(h.background.start_next());

        let short_wait = Rc::new(Cell::new(false));
        let flag = short_wait.clone();
        cache.wait_for_refresh(TimeDelta::from_millis(20), Box::new(move || flag.set(true)));
        h.queue.fast_forward_by(TimeDelta::from_millis(20));
        assert!(short_wait.get());
        assert!(!long_wait.get());

        let immediate = Rc::new(Cell::new(false));
        let flag = immediate.clone();
        cache.wait_for_refresh(TimeDelta::from_millis(1), Box::new(move || flag.set(true)));
        assert!(immediate.get());
        assert!(!long_wait.get());

        assert!(h.background.finish_running());
        h.queue.run_until_idle();
        assert!(long_wait.get());
        assert_eq!("LateWiFi", cache.get_network_name());
    }

    #[test]
    fn wait_for_refresh_wakes_on_disconnect() {
        let h = Harness::new();
        let cache = h.cache(|| String::from("WiFi"));

        let invoked = Rc::new(Cell::new(false));
        let flag = invoked.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(30), Box::new(move || flag.set(true)));
        assert!(h.background.start_next());
        assert!(!invoked.get());

        notify(&cache, ConnectionType::None);
        h.queue.run_until_idle();
        assert!(invoked.get());
        assert_eq!("", cache.get_network_name());
        assert_eq!(
            vec![WaitOutcome::Canceled as i64],
            h.histograms
                .samples("Enterprise.NetworkNameCache.WaitOutcome")
        );
        assert_eq!(
            1,
            h.histograms
                .total("Enterprise.NetworkNameCache.WaitDuration")
        );
    }

    #[test]
    fn wait_for_refresh_flushes_waiters_and_stops_timer_on_refresh() {
        let h = Harness::new();
        let calls = Rc::new(Cell::new(0));
        let counter = calls.clone();
        let cache = h.cache(move || {
            counter.set(counter.get() + 1);
            if counter.get() == 1 {
                String::from("OldWiFi")
            } else {
                String::from("NewWiFi")
            }
        });

        let first_invoked = Rc::new(Cell::new(false));
        let flag = first_invoked.clone();
        cache.wait_for_refresh(TimeDelta::from_millis(50), Box::new(move || flag.set(true)));
        assert!(h.background.start_next());
        assert!(!first_invoked.get());

        // The network changes, so the waiter is flushed at once.
        notify(&cache, ConnectionType::Wifi);
        h.queue.run_until_idle();
        assert!(first_invoked.get());
        assert_eq!(
            vec![WaitOutcome::Canceled as i64],
            h.histograms
                .samples("Enterprise.NetworkNameCache.WaitOutcome")
        );

        let second_invoked = Rc::new(Cell::new(false));
        let flag = second_invoked.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(30), Box::new(move || flag.set(true)));
        h.queue.fast_forward_by(TimeDelta::from_millis(100));
        assert!(!second_invoked.get());

        // The first query is finished, and its reply is dropped. The second runs.
        assert!(h.background.finish_running());
        h.queue.run_until_idle();
        assert!(h.background.start_next());
        assert_eq!(2, calls.get());
        assert!(!second_invoked.get());

        assert!(h.background.finish_running());
        h.queue.run_until_idle();
        assert!(second_invoked.get());
        assert_eq!("NewWiFi", cache.get_network_name());
        assert_eq!(
            1,
            h.histograms.count(
                "Enterprise.NetworkNameCache.WaitOutcome",
                WaitOutcome::Completed as i64
            )
        );
    }

    #[test]
    fn destroying_cache_drops_pending_waiters() {
        let h = Harness::new();
        let cache = h.cache(|| String::from("WiFi"));

        let invoked = Rc::new(Cell::new(false));
        let flag = invoked.clone();
        cache.wait_for_refresh(TimeDelta::from_secs(2), Box::new(move || flag.set(true)));
        assert!(h.background.start_next());
        drop(cache);
        assert!(h.background.finish_running());
        h.queue.run_until_idle();
        assert!(!invoked.get());
    }
}
