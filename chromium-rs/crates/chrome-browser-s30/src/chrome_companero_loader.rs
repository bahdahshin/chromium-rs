// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/request_header_integrity/chrome_companero_loader.h`
//! and `chrome_companero_loader.cc`.
//!
//! The cache of the request header integrity token is shared by every thread
//! of the process: [`TokenCache`] holds a lock, and [`shared_token_cache`] is
//! the process-wide instance. The loader is sequence-bound, as in C++: it runs
//! on its [`TaskQueue`], where it polls the [`ChromeCompanero`] service every
//! [`TOKEN_REFRESH_INTERVAL`], and it refreshes after a suspend.
//!
//! The Mojo interface `ChromeCompanero` has no generated crate, so it is the
//! [`ChromeCompanero`] trait. The power monitor is
//! `services_device_s2::power_monitor_message_broadcaster::PowerMonitorSource`.
//! Tests create their own loaders and caches, instead of the process-wide one,
//! because tests run on several threads.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use chromium_base::command_line::CommandLine;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use http_util::{is_valid_header_name, is_valid_header_value};
use services_device_s2::power_monitor_message_broadcaster::{
    PowerMonitorSource, PowerSuspendObserver,
};

/// `request_header_integrity::kTokenRefreshInterval`: how often a cached token
/// is refreshed.
pub const TOKEN_REFRESH_INTERVAL: TimeDelta = TimeDelta::from_secs(60);

/// How long a token is fresh: `kCacheTtl` in `GetHeaderNameAndValue`.
const CACHE_TTL: TimeDelta = TimeDelta::from_secs(120);

/// `request_header_integrity::HeaderNameAndValue`. The name and the value are
/// bytes, as in C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderNameAndValue {
    pub name: Vec<u8>,
    pub value: Vec<u8>,
}

/// `network::mojom::HttpRequestHeaderKeyValuePair`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderKeyValuePair {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

/// `mojom::ChromeCompanero`: the service that the child processes poll. The
/// reply is `None` when the service has no token.
pub trait ChromeCompanero {
    fn get_header_name_and_value(&self, callback: Box<dyn FnOnce(Option<HeaderKeyValuePair>)>);
}

#[derive(Debug, Default)]
struct CacheState {
    header_name: Vec<u8>,
    value: Vec<u8>,
    /// `cached_value_time_`: `None` is the null time.
    value_time: Option<TimeTicks>,
}

/// The cached request header name and token value. It is safe to use from any
/// thread.
#[derive(Debug, Default)]
pub struct TokenCache {
    state: Mutex<CacheState>,
}

impl TokenCache {
    /// A cache with nothing in it.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, CacheState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `GetHeaderNameAndValue`, with `now` as the current time. Returns the
    /// token when it is fresh, or else the most recent token when there is one.
    pub fn get_header_name_and_value(&self, now: TimeTicks) -> Option<HeaderNameAndValue> {
        let state = self.lock();
        if let Some(value_time) = state.value_time {
            if now - value_time < CACHE_TTL {
                return Some(HeaderNameAndValue {
                    name: state.header_name.clone(),
                    value: state.value.clone(),
                });
            }
        }
        // Fallback: returns the stale cache, if there is one.
        if !state.header_name.is_empty() && !state.value.is_empty() {
            return Some(HeaderNameAndValue {
                name: state.header_name.clone(),
                value: state.value.clone(),
            });
        }
        None
    }

    /// `SetCachedToken`: stores the name and the value at time `now`.
    ///
    /// # Panics
    ///
    /// Panics if the name or the value is not a valid header part, or if the
    /// name is not the name that the cache already has, as the C++ `CHECK`s do.
    pub fn set_cached_token(&self, name: Vec<u8>, value: Vec<u8>, now: TimeTicks) {
        assert!(is_valid_header_name(&name));
        assert!(is_valid_header_value(&value));
        let mut state = self.lock();
        if state.header_name.is_empty() {
            state.header_name = name;
        } else {
            assert_eq!(name, state.header_name);
        }
        state.value = value;
        state.value_time = Some(now);
    }

    /// `SetCacheForTesting`: sets the name and the value. The time is `now`,
    /// or the null time when both are empty.
    pub fn set_cache_for_testing(&self, name: &[u8], value: &[u8], now: TimeTicks) {
        let mut state = self.lock();
        state.header_name = name.to_vec();
        state.value = value.to_vec();
        state.value_time = if name.is_empty() && value.is_empty() {
            None
        } else {
            Some(now)
        };
    }
}

/// `ChromeCompaneroLoader::GetInstance`'s cache: the one cache of the process.
pub fn shared_token_cache() -> Arc<TokenCache> {
    static CACHE: OnceLock<Arc<TokenCache>> = OnceLock::new();
    Arc::clone(CACHE.get_or_init(|| Arc::new(TokenCache::new())))
}

/// The observer of the power monitor that the loader registers. It holds a
/// `Weak` to the loader.
struct ResumeObserver {
    loader: Weak<ChromeCompaneroLoader>,
}

impl PowerSuspendObserver for ResumeObserver {
    fn on_suspend(&self) {}

    fn on_resume(&self) {
        if let Some(loader) = self.loader.upgrade() {
            // The refresh timer may stand still while the system is suspended.
            loader.refresh_value();
        }
    }
}

/// `ChromeCompaneroLoader`: feeds the token cache of a child process from the
/// `ChromeCompanero` service. The browser process has no service, and pushes
/// its tokens into the cache directly.
pub struct ChromeCompaneroLoader {
    weak_self: Weak<Self>,
    cache: Arc<TokenCache>,
    /// The task queue of the loader: the sequence that it is bound to.
    queue: TaskQueue,
    /// The process command line, which says whether this is a child process.
    command_line: CommandLine,
    power_monitor: Rc<dyn PowerMonitorSource>,
    /// `companero_remote_`.
    companero_remote: RefCell<Option<Rc<dyn ChromeCompanero>>>,
    /// `refresh_timer_`: the task that the timer waits for.
    refresh_timer: Cell<Option<TaskId>>,
    /// The observer that was added to the power monitor, if any.
    power_observer: RefCell<Option<Rc<ResumeObserver>>>,
}

impl ChromeCompaneroLoader {
    /// `ChromeCompaneroLoader::ChromeCompaneroLoader`, which is constructed by
    /// the owner of the process, with the process command line.
    pub fn new(
        cache: Arc<TokenCache>,
        queue: TaskQueue,
        command_line: CommandLine,
        power_monitor: Rc<dyn PowerMonitorSource>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            cache,
            queue,
            command_line,
            power_monitor,
            companero_remote: RefCell::new(None),
            refresh_timer: Cell::new(None),
            power_observer: RefCell::new(None),
        })
    }

    /// `GetHeaderNameAndValue`: the most recent token, or `None`. It does not
    /// block.
    pub fn get_header_name_and_value(&self) -> Option<HeaderNameAndValue> {
        self.cache.get_header_name_and_value(self.queue.now_ticks())
    }

    /// `SetMojoRemote`: binds the service of a child process. It refreshes the
    /// token at once, and arms the periodic refresh.
    ///
    /// # Panics
    ///
    /// Panics if this is not a child process, as the C++ `CHECK` does.
    pub fn set_mojo_remote(&self, remote: Rc<dyn ChromeCompanero>) {
        assert!(self.command_line.has_switch("type"));
        *self.companero_remote.borrow_mut() = Some(remote);
        let observer = Rc::new(ResumeObserver {
            loader: self.weak_self.clone(),
        });
        let observer_dyn: Rc<dyn PowerSuspendObserver> = observer.clone();
        self.power_monitor.add_power_suspend_observer(observer_dyn);
        *self.power_observer.borrow_mut() = Some(observer);
        self.refresh_value();
    }

    /// `BrowserProcessUpdateCachedToken`: replaces the cached name and value.
    /// It is used in the browser process, which has no service.
    ///
    /// # Panics
    ///
    /// Panics in a child process, as the C++ `CHECK` does.
    pub fn browser_process_update_cached_token(&self, name: Vec<u8>, value: Vec<u8>) {
        assert!(!self.command_line.has_switch("type"));
        self.cache
            .set_cached_token(name, value, self.queue.now_ticks());
    }

    /// `SetCacheForTesting`: sets the cache without the service.
    pub fn set_cache_for_testing(&self, name: &[u8], value: &[u8]) {
        self.cache
            .set_cache_for_testing(name, value, self.queue.now_ticks());
    }

    /// `RefreshValue`: asks the service for the token, and arms the timer.
    ///
    /// # Panics
    ///
    /// Panics in the browser process, as the C++ `CHECK` does.
    fn refresh_value(&self) {
        assert!(self.command_line.has_switch("type"));
        self.reset_refresh_timer();
        let Some(remote) = self.companero_remote.borrow().clone() else {
            return;
        };
        let weak = self.weak_self.clone();
        remote.get_header_name_and_value(Box::new(move |result| {
            if let Some(loader) = weak.upgrade() {
                loader.on_value_received(result);
            }
        }));
    }

    /// `OnValueReceived`: stores the token. An empty reply is ignored.
    fn on_value_received(&self, result: Option<HeaderKeyValuePair>) {
        if let Some(result) = result {
            // The time of receipt may extend the TTL of the cached token in a
            // child process, as in C++.
            self.cache
                .set_cached_token(result.key, result.value, self.queue.now_ticks());
        }
    }

    /// `RetainingOneShotTimer::Reset`: runs `refresh_value` in one interval.
    fn reset_refresh_timer(&self) {
        self.stop_refresh_timer();
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(TOKEN_REFRESH_INTERVAL, move || {
            if let Some(loader) = weak.upgrade() {
                loader.refresh_value();
            }
        });
        self.refresh_timer.set(Some(id));
    }

    /// `RetainingOneShotTimer::Stop`.
    fn stop_refresh_timer(&self) {
        if let Some(id) = self.refresh_timer.take() {
            self.queue.cancel(id);
        }
    }
}

impl Drop for ChromeCompaneroLoader {
    /// `~ChromeCompaneroLoader`: stops the timer and removes the power observer.
    fn drop(&mut self) {
        self.stop_refresh_timer();
        if let Some(observer) = self.power_observer.get_mut().take() {
            let observer_dyn: Rc<dyn PowerSuspendObserver> = observer;
            self.power_monitor
                .remove_power_suspend_observer(&observer_dyn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::mojo::public::mojom::base::battery_power_status::BatteryPowerStatus;
    use services_device_s2::power_monitor_message_broadcaster::PowerStateObserver;

    /// `MockChromeCompanero`: counts the calls, and replies with the response.
    /// When it is disconnected, the reply is never sent, as in Mojo.
    #[derive(Default)]
    struct MockChromeCompanero {
        header_name: RefCell<Vec<u8>>,
        value: RefCell<Vec<u8>>,
        call_count: Cell<usize>,
        connected: Cell<bool>,
    }

    impl MockChromeCompanero {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                connected: Cell::new(true),
                ..Self::default()
            })
        }

        fn set_response(&self, header_name: &str, value: &str) {
            *self.header_name.borrow_mut() = header_name.as_bytes().to_vec();
            *self.value.borrow_mut() = value.as_bytes().to_vec();
        }

        fn disconnect(&self) {
            self.connected.set(false);
        }
    }

    impl ChromeCompanero for MockChromeCompanero {
        fn get_header_name_and_value(&self, callback: Box<dyn FnOnce(Option<HeaderKeyValuePair>)>) {
            self.call_count.set(self.call_count.get() + 1);
            if !self.connected.get() {
                return;
            }
            let name = self.header_name.borrow().clone();
            let value = self.value.borrow().clone();
            if name.is_empty() && value.is_empty() {
                callback(None);
            } else {
                callback(Some(HeaderKeyValuePair { key: name, value }));
            }
        }
    }

    /// The power monitor of the tests: it sends suspend and resume to its
    /// observers.
    #[derive(Default)]
    struct FakePowerMonitor {
        suspend_observers: RefCell<Vec<Rc<dyn PowerSuspendObserver>>>,
    }

    impl FakePowerMonitor {
        /// `ScopedPowerMonitorTestSource::Suspend` and `Resume`.
        fn suspend_and_resume(&self) {
            let observers = self.suspend_observers.borrow().clone();
            for observer in &observers {
                observer.on_suspend();
            }
            for observer in &observers {
                observer.on_resume();
            }
        }
    }

    impl PowerMonitorSource for FakePowerMonitor {
        fn is_initialized(&self) -> bool {
            true
        }

        fn battery_power_status(&self) -> BatteryPowerStatus {
            BatteryPowerStatus::default()
        }

        fn add_power_state_observer(&self, _observer: Rc<dyn PowerStateObserver>) {}

        fn remove_power_state_observer(&self, _observer: &Rc<dyn PowerStateObserver>) {}

        fn add_power_suspend_observer(&self, observer: Rc<dyn PowerSuspendObserver>) {
            self.suspend_observers.borrow_mut().push(observer);
        }

        fn remove_power_suspend_observer(&self, observer: &Rc<dyn PowerSuspendObserver>) {
            self.suspend_observers
                .borrow_mut()
                .retain(|other| !Rc::ptr_eq(other, observer));
        }
    }

    /// The fixture of the renderer tests: a loader in a child process.
    struct Fixture {
        queue: TaskQueue,
        power: Rc<FakePowerMonitor>,
        mock: Rc<MockChromeCompanero>,
        loader: Rc<ChromeCompaneroLoader>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let power = Rc::new(FakePowerMonitor::default());
            let power_source: Rc<dyn PowerMonitorSource> = power.clone();
            let loader = ChromeCompaneroLoader::new(
                Arc::new(TokenCache::new()),
                queue.clone(),
                CommandLine::from_argv(["chrome", "--type=renderer"]),
                power_source,
            );
            Self {
                queue,
                power,
                mock: MockChromeCompanero::new(),
                loader,
            }
        }

        fn bind(&self) {
            let remote: Rc<dyn ChromeCompanero> = self.mock.clone();
            self.loader.set_mojo_remote(remote);
        }

        fn idle(&self) {
            self.queue.run_until_idle();
        }

        fn advance(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        fn result(&self) -> Option<HeaderNameAndValue> {
            self.loader.get_header_name_and_value()
        }
    }

    fn value_of(result: &Option<HeaderNameAndValue>) -> Vec<u8> {
        result
            .as_ref()
            .map(|result| result.value.clone())
            .unwrap_or_default()
    }

    #[test]
    fn mojo_success() {
        let fixture = Fixture::new();
        fixture
            .mock
            .set_response("X-Integrity-Header", "mocked_token_value_12345678");
        fixture.bind();
        fixture.idle();
        assert_eq!(fixture.mock.call_count.get(), 1);
        let result = fixture.result();
        assert_eq!(
            result,
            Some(HeaderNameAndValue {
                name: b"X-Integrity-Header".to_vec(),
                value: b"mocked_token_value_12345678".to_vec(),
            })
        );
    }

    #[test]
    fn mojo_failure_empty_response() {
        let fixture = Fixture::new();
        fixture.mock.set_response("", "");
        fixture.bind();
        fixture.idle();
        assert_eq!(fixture.mock.call_count.get(), 1);
        assert_eq!(fixture.result(), None);
    }

    #[test]
    fn mojo_failure_no_binding() {
        let fixture = Fixture::new();
        assert_eq!(fixture.result(), None);
    }

    #[test]
    fn mojo_timer_refresh() {
        let fixture = Fixture::new();
        fixture.mock.set_response("X-Integrity-Header", "token_1");
        fixture.bind();
        fixture.idle();
        assert_eq!(fixture.mock.call_count.get(), 1);
        assert_eq!(value_of(&fixture.result()), b"token_1".to_vec());

        fixture.mock.set_response("X-Integrity-Header", "token_2");
        // The timer fires one minute after the last refresh.
        fixture.advance(TimeDelta::from_secs(60));
        assert_eq!(fixture.mock.call_count.get(), 2);
        assert_eq!(value_of(&fixture.result()), b"token_2".to_vec());
    }

    /// The token is refreshed on resume, without waiting for the timer.
    #[test]
    fn mojo_refresh_on_resume() {
        let fixture = Fixture::new();
        fixture
            .mock
            .set_response("X-Integrity-Header", "pre_sleep_token");
        fixture.bind();
        fixture.advance(TimeDelta::ZERO);
        assert_eq!(fixture.mock.call_count.get(), 1);

        fixture
            .mock
            .set_response("X-Integrity-Header", "post_wake_token");
        fixture.power.suspend_and_resume();
        // Less than one refresh interval, so the periodic timer cannot have
        // fired.
        fixture.advance(TimeDelta::from_secs(30));
        assert_eq!(fixture.mock.call_count.get(), 2);
        assert_eq!(value_of(&fixture.result()), b"post_wake_token".to_vec());
    }

    #[test]
    fn mojo_cache_expiration_on_connection_loss() {
        let fixture = Fixture::new();
        fixture.mock.set_response("X-Integrity-Header", "token_1");
        fixture.bind();
        fixture.idle();
        assert_eq!(fixture.mock.call_count.get(), 1);
        assert_eq!(value_of(&fixture.result()), b"token_1".to_vec());

        // The connection is lost.
        fixture.mock.disconnect();
        fixture.idle();

        // Within the 2-minute TTL, the cached token is fresh.
        fixture.advance(TimeDelta::from_secs(90));
        assert_eq!(value_of(&fixture.result()), b"token_1".to_vec());

        // Past the TTL, the stale token is still returned.
        fixture.advance(TimeDelta::from_secs(60));
        assert!(fixture.result().is_some());
        assert_eq!(value_of(&fixture.result()), b"token_1".to_vec());
    }

    #[test]
    fn concurrent_cache_reads() {
        let cache = Arc::new(TokenCache::new());
        let now = TimeTicks::default();
        cache.set_cache_for_testing(b"X-Integrity-Header", b"initial_token", now);
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let cache = Arc::clone(&cache);
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        let result = cache.get_header_name_and_value(now);
                        assert_eq!(
                            result,
                            Some(HeaderNameAndValue {
                                name: b"X-Integrity-Header".to_vec(),
                                value: b"initial_token".to_vec(),
                            })
                        );
                    }
                })
            })
            .collect();
        for handle in handles {
            assert!(handle.join().is_ok());
        }
    }

    #[test]
    fn browser_process_token_is_pushed_in() {
        let queue = TaskQueue::default();
        let power: Rc<dyn PowerMonitorSource> = Rc::new(FakePowerMonitor::default());
        let loader = ChromeCompaneroLoader::new(
            Arc::new(TokenCache::new()),
            queue,
            CommandLine::from_argv(["chrome"]),
            power,
        );
        assert_eq!(loader.get_header_name_and_value(), None);
        loader.browser_process_update_cached_token(b"X-Header".to_vec(), b"v".to_vec());
        assert_eq!(value_of(&loader.get_header_name_and_value()), b"v".to_vec());
    }

    #[test]
    #[should_panic]
    fn set_mojo_remote_needs_a_child_process() {
        let queue = TaskQueue::default();
        let power: Rc<dyn PowerMonitorSource> = Rc::new(FakePowerMonitor::default());
        let loader = ChromeCompaneroLoader::new(
            Arc::new(TokenCache::new()),
            queue,
            CommandLine::from_argv(["chrome"]),
            power,
        );
        let mock: Rc<dyn ChromeCompanero> = MockChromeCompanero::new();
        loader.set_mojo_remote(mock);
    }

    #[test]
    fn dropping_the_loader_removes_the_observer_and_the_timer() {
        let fixture = Fixture::new();
        fixture.mock.set_response("X-Integrity-Header", "token");
        fixture.bind();
        assert_eq!(fixture.power.suspend_observers.borrow().len(), 1);
        let power = Rc::clone(&fixture.power);
        let queue = fixture.queue.clone();
        drop(fixture);
        assert!(power.suspend_observers.borrow().is_empty());
        // The timer is cancelled, so nothing is left to run.
        assert_eq!(queue.pending_count(), 0);
    }
}
