// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/geolocation/wifi_data_provider_common.h` and
//! `wifi_data_provider_common.cc`.
//!
//! The C++ `WifiDataProviderCommon` scans with a `WlanApiInterface` and a
//! `WifiPollingPolicy`, and schedules the next scan on the client task
//! runner. Its two factory methods, `CreateWlanApi()` and
//! `CreatePollingPolicy()`, are the trait [`WifiCommonPlatform`], which each
//! platform implements.
//!
//! The scanner state lives in an `Rc<RefCell<_>>`. A scheduled scan or a scan
//! result holds a `Weak` to it, as the C++ uses a `WeakPtrFactory`: after the
//! provider is dropped, a posted scan does nothing. No `RefCell` borrow is
//! held while the WLAN API or a callback runs.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use services_device_geolocation_2::env::Env;
use services_device_geolocation_2::types::AccessPointData;
use services_device_geolocation_2::wifi_data::WifiData;
use services_device_geolocation_2::wifi_data_provider::WifiDataCallbacks;

use crate::wifi_data_provider_handle::{WifiDataProviderInstance, WifiDataProviderScanner};
use crate::wifi_polling_policy::{self, WifiPollingPolicy};

/// `WifiData::AccessPointDataSet`. The C++ is a `std::set` keyed by MAC
/// address, so inserting into [`WifiData`] keeps the first of two entries with
/// the same address.
pub type AccessPointDataSet = Vec<AccessPointData>;

/// `MacAddressAsString()`: `XX-XX-XX-XX-XX-XX` in lower-case hex. `mac_as_int`
/// is in big-endian order.
pub fn mac_address_as_string(mac_as_int: &[u8; 6]) -> String {
    let [a, b, c, d, e, f] = *mac_as_int;
    format!("{a:02x}-{b:02x}-{c:02x}-{d:02x}-{e:02x}-{f:02x}")
}

/// `WifiDataProviderCommon::WlanApiInterface`: the OS library call, which the
/// tests replace with mocks. The callback receives `None` on failure, or a
/// (possibly empty) set on success.
pub trait WlanApiInterface {
    /// `GetAccessPointData()`. The callback may run before this returns.
    fn get_access_point_data(&self, callback: Box<dyn FnOnce(Option<AccessPointDataSet>)>);
}

/// The two factory methods of `WifiDataProviderCommon`, which are pure
/// virtual in C++.
pub trait WifiCommonPlatform {
    /// `CreateWlanApi()`. Returns `None` when scanning is not possible.
    fn create_wlan_api(&mut self) -> Option<Rc<dyn WlanApiInterface>>;

    /// `CreatePollingPolicy()`. Used only when no policy exists yet.
    fn create_polling_policy(&mut self) -> Box<dyn WifiPollingPolicy>;
}

/// The state of the provider, shared with the scans that are pending.
struct CommonState {
    callbacks: WifiDataCallbacks,
    tasks: TaskQueue,
    wifi_data: WifiData,
    /// Whether a scan for Wi-Fi data has completed successfully.
    is_first_scan_complete: bool,
    /// Whether the first scan was delayed by the polling policy.
    first_scan_delayed: bool,
    /// The operating system Wi-Fi API. `None` when the provider is stopped.
    wlan_api: Option<Rc<dyn WlanApiInterface>>,
    platform: Box<dyn WifiCommonPlatform>,
}

/// The scanner of `WifiDataProviderCommon`. The callbacks are in the
/// [`WifiDataProviderInstance`] that holds this scanner, and a clone is kept
/// here so that the scans can run them.
pub struct WifiDataProviderCommon {
    state: Rc<RefCell<CommonState>>,
}

impl WifiDataProviderCommon {
    /// Creates a provider with the given platform, which is what a subclass
    /// of `WifiDataProviderCommon` does in C++.
    pub fn new_provider(
        env: &Env,
        platform: Box<dyn WifiCommonPlatform>,
    ) -> Rc<WifiDataProviderInstance> {
        let callbacks = WifiDataCallbacks::new(env);
        let state = Rc::new(RefCell::new(CommonState {
            callbacks: callbacks.clone(),
            tasks: env.tasks.clone(),
            wifi_data: WifiData::default(),
            is_first_scan_complete: false,
            first_scan_delayed: false,
            wlan_api: None,
            platform,
        }));
        let backend = WifiDataProviderCommon { state };
        Rc::new(WifiDataProviderInstance::new(callbacks, Rc::new(backend)))
    }
}

/// `DoWifiScanTask()`.
fn do_wifi_scan_task(state: &Rc<RefCell<CommonState>>) {
    // The scan is aborted if the provider is already being torn down.
    let wlan_api = {
        let state = state.borrow();
        match &state.wlan_api {
            Some(api) => api.clone(),
            None => return,
        }
    };
    let weak = Rc::downgrade(state);
    // No borrow is held here, as the API may run the callback at once.
    wlan_api.get_access_point_data(Box::new(move |new_access_point_data| {
        if let Some(state) = weak.upgrade() {
            on_wifi_scan_task_done(&state, new_access_point_data);
        }
    }));
}

/// `OnWifiScanTaskDone()`.
fn on_wifi_scan_task_done(
    state: &Rc<RefCell<CommonState>>,
    new_access_point_data: Option<AccessPointDataSet>,
) {
    let Some(policy) = wifi_polling_policy::get() else {
        debug_assert!(false, "WifiPollingPolicy::Get() without a policy");
        return;
    };
    let mut update_available = false;
    match new_access_point_data {
        None => {
            let interval = policy.borrow_mut().no_wifi_interval();
            schedule_next_scan(state, interval);
        }
        Some(access_points) => {
            let mut new_data = WifiData::default();
            for access_point in access_points {
                new_data.insert(access_point);
            }
            update_available = state.borrow().wifi_data.differs_significantly(&new_data);
            state.borrow_mut().wifi_data = new_data;
            let interval = {
                let mut policy = policy.borrow_mut();
                policy.update_polling_interval(update_available);
                policy.polling_interval()
            };
            schedule_next_scan(state, interval);
        }
    }

    let callbacks = {
        let mut state = state.borrow_mut();
        if update_available || !state.is_first_scan_complete {
            state.is_first_scan_complete = true;
            Some(state.callbacks.clone())
        } else {
            None
        }
    };
    // The callbacks run from a posted task, so no borrow is held.
    if let Some(callbacks) = callbacks {
        callbacks.run_callbacks();
    }
}

/// `ScheduleNextScan()`: posts `DoWifiScanTask()` after `interval` milliseconds.
fn schedule_next_scan(state: &Rc<RefCell<CommonState>>, interval: i32) {
    let (tasks, weak) = {
        let state_ref = state.borrow();
        (state_ref.tasks.clone(), Rc::downgrade(state))
    };
    tasks.post_delayed(TimeDelta::from_millis(i64::from(interval)), move || {
        if let Some(state) = weak.upgrade() {
            do_wifi_scan_task(&state);
        }
    });
}

impl WifiDataProviderScanner for WifiDataProviderCommon {
    /// `StartDataProvider()`.
    fn start_data_provider(&self) {
        let wlan_api = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.wlan_api.is_none(), "the WLAN API is already set");
            state.platform.create_wlan_api()
        };
        // The platform returns `None` when scanning is not possible.
        let Some(wlan_api) = wlan_api else {
            // Error! Scanning is not possible, so no scan is scheduled.
            self.state.borrow_mut().is_first_scan_complete = true;
            return;
        };
        self.state.borrow_mut().wlan_api = Some(wlan_api);

        if !wifi_polling_policy::is_initialized() {
            let policy = self.state.borrow_mut().platform.create_polling_policy();
            wifi_polling_policy::initialize(policy);
        }
        let Some(policy) = wifi_polling_policy::get() else {
            debug_assert!(false, "WifiPollingPolicy::Get() without a policy");
            return;
        };
        let delay_interval = policy.borrow_mut().initial_interval();
        schedule_next_scan(&self.state, delay_interval);
        self.state.borrow_mut().first_scan_delayed = delay_interval > 0;
    }

    /// `StopDataProvider()`. The API is dropped after the borrow ends.
    fn stop_data_provider(&self) {
        let wlan_api = self.state.borrow_mut().wlan_api.take();
        drop(wlan_api);
    }

    /// `DelayedByPolicy()`.
    fn delayed_by_policy(&self) -> bool {
        let state = self.state.borrow();
        if state.is_first_scan_complete {
            true
        } else {
            state.first_scan_delayed
        }
    }

    /// `GetData()`: copies the data, and reports whether a scan completed.
    fn get_data(&self, data: &mut WifiData) -> bool {
        let state = self.state.borrow();
        *data = state.wifi_data.clone();
        // If a scan completed, the provider has all the data it can get.
        state.is_first_scan_complete
    }

    /// `ForceRescan()`.
    fn force_rescan(&self) {
        do_wifi_scan_task(&self.state);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    use chromium_base::task::RunLoop;
    use chromium_mojom::services::device::public::mojom::geolocation_internals::WifiPollingPolicyDiagnostics;
    use services_device_geolocation_2::wifi_data::WifiData;
    use services_device_geolocation_2::wifi_data_provider::WifiDataUpdateCallback;

    use super::*;

    /// One scripted answer of the WLAN API.
    struct Step {
        result: Option<AccessPointDataSet>,
        /// Quit the run loop after the callback has run.
        quit: bool,
    }

    /// `MockWlanApi`. Answers with the scripted steps, then with an empty set.
    struct MockWlanApi {
        steps: RefCell<VecDeque<Step>>,
        calls: Cell<u32>,
        quit: RefCell<Option<Rc<dyn Fn()>>>,
    }

    impl MockWlanApi {
        fn new() -> Self {
            Self {
                steps: RefCell::new(VecDeque::new()),
                calls: Cell::new(0),
                quit: RefCell::new(None),
            }
        }
    }

    impl WlanApiInterface for MockWlanApi {
        fn get_access_point_data(&self, callback: Box<dyn FnOnce(Option<AccessPointDataSet>)>) {
            self.calls.set(self.calls.get() + 1);
            let step = self.steps.borrow_mut().pop_front();
            let (result, quit) = match step {
                Some(step) => (step.result, step.quit),
                None => (Some(Vec::new()), false),
            };
            callback(result);
            if quit {
                let quit = self.quit.borrow().clone();
                if let Some(quit) = quit {
                    quit();
                }
            }
        }
    }

    /// The calls and scripted answers of the polling policy mock.
    #[derive(Default)]
    struct PolicyCounts {
        initial_calls: Cell<u32>,
        polling_calls: Cell<u32>,
        no_wifi_calls: Cell<u32>,
        update_calls: Cell<u32>,
        initial_script: RefCell<VecDeque<i32>>,
        polling_script: RefCell<VecDeque<i32>>,
    }

    /// `MockPollingPolicy`. Unscripted calls return 0, 1 and 1, which are the
    /// `ON_CALL` defaults of the C++ mock.
    struct MockPolicy {
        counts: Rc<PolicyCounts>,
    }

    impl WifiPollingPolicy for MockPolicy {
        fn update_polling_interval(&mut self, _scan_results_differ: bool) {
            self.counts
                .update_calls
                .set(self.counts.update_calls.get() + 1);
        }

        fn initial_interval(&mut self) -> i32 {
            self.counts
                .initial_calls
                .set(self.counts.initial_calls.get() + 1);
            self.counts
                .initial_script
                .borrow_mut()
                .pop_front()
                .unwrap_or(0)
        }

        fn polling_interval(&mut self) -> i32 {
            self.counts
                .polling_calls
                .set(self.counts.polling_calls.get() + 1);
            self.counts
                .polling_script
                .borrow_mut()
                .pop_front()
                .unwrap_or(1)
        }

        fn no_wifi_interval(&mut self) -> i32 {
            self.counts
                .no_wifi_calls
                .set(self.counts.no_wifi_calls.get() + 1);
            1
        }

        fn fill_diagnostics(&self, _diagnostics: &mut WifiPollingPolicyDiagnostics) {}
    }

    struct TestPlatform {
        wlan: Option<Rc<MockWlanApi>>,
        policy: Rc<PolicyCounts>,
    }

    impl WifiCommonPlatform for TestPlatform {
        fn create_wlan_api(&mut self) -> Option<Rc<dyn WlanApiInterface>> {
            self.wlan.take().map(|api| api as Rc<dyn WlanApiInterface>)
        }

        fn create_polling_policy(&mut self) -> Box<dyn WifiPollingPolicy> {
            Box::new(MockPolicy {
                counts: self.policy.clone(),
            })
        }
    }

    /// `GeolocationWifiDataProviderCommonTest`.
    struct Fixture {
        env: Env,
        run_loop: RunLoop,
        policy: Rc<PolicyCounts>,
        wlan: Option<Rc<MockWlanApi>>,
        provider: Option<Rc<WifiDataProviderInstance>>,
        callback: WifiDataUpdateCallback,
    }

    impl Fixture {
        fn new() -> Self {
            let policy = Rc::new(PolicyCounts::default());
            // The policy is initialised once, so its state survives the
            // recreation of the provider.
            if !wifi_polling_policy::is_initialized() {
                wifi_polling_policy::initialize(Box::new(MockPolicy {
                    counts: policy.clone(),
                }));
            }
            let mut fixture = Self {
                env: Env::default(),
                run_loop: RunLoop::default(),
                policy,
                wlan: None,
                provider: None,
                callback: Rc::new(|| {}),
            };
            fixture.recreate_provider();
            fixture
        }

        fn tear_down_provider(&mut self) {
            if let Some(provider) = self.provider.take() {
                provider.remove_callback(&self.callback);
                provider.stop_data_provider();
            }
            self.wlan = None;
        }

        /// Creates a new provider, with a new mock WLAN API, without resetting
        /// the polling policy.
        fn recreate_provider(&mut self) {
            self.tear_down_provider();
            let wlan = Rc::new(MockWlanApi::new());
            let platform = TestPlatform {
                wlan: Some(wlan.clone()),
                policy: self.policy.clone(),
            };
            let provider = WifiDataProviderCommon::new_provider(&self.env, Box::new(platform));
            provider.add_callback(&self.callback);
            self.wlan = Some(wlan);
            self.provider = Some(provider);
        }

        fn provider(&self) -> Rc<WifiDataProviderInstance> {
            self.provider
                .clone()
                .unwrap_or_else(|| unreachable!("a provider is always set"))
        }

        fn wlan(&self) -> Rc<MockWlanApi> {
            self.wlan
                .clone()
                .unwrap_or_else(|| Rc::new(MockWlanApi::new()))
        }

        /// Makes the WLAN API quit the run loop after a step's callback.
        fn quit_on(&self) {
            let quit = self.run_loop.quit_closure();
            *self.wlan().quit.borrow_mut() = Some(Rc::new(quit));
        }

        fn push_step(&self, result: Option<AccessPointDataSet>, quit: bool) {
            self.wlan()
                .steps
                .borrow_mut()
                .push_back(Step { result, quit });
        }

        fn run(&self) {
            assert!(
                self.run_loop.run(&self.env.tasks),
                "the run loop was never quit"
            );
        }
    }

    /// `TearDown()`: stops the provider, then shuts the policy down.
    impl Drop for Fixture {
        fn drop(&mut self) {
            self.tear_down_provider();
            wifi_polling_policy::shutdown();
        }
    }

    fn access_point(mac: &str) -> AccessPointData {
        AccessPointData {
            mac_address: mac.to_string(),
            channel: 2,
            radio_signal_strength: 4,
            signal_to_noise: 5,
            timestamp: None,
        }
    }

    #[test]
    fn create_destroy() {
        let fixture = Fixture::new();
        assert!(fixture.provider.is_some());
        assert!(fixture.wlan.is_some());
        assert!(wifi_polling_policy::is_initialized());
    }

    #[test]
    fn mac_address_format() {
        assert_eq!(
            mac_address_as_string(&[0x00, 0x11, 0x22, 0xAA, 0xBB, 0xCC]),
            "00-11-22-aa-bb-cc"
        );
    }

    #[test]
    fn no_wifi() {
        let fixture = Fixture::new();
        fixture.push_step(None, true);
        fixture.quit_on();
        fixture.provider().start_data_provider();
        fixture.run();
        assert_eq!(fixture.policy.initial_calls.get(), 1);
        assert!(fixture.policy.no_wifi_calls.get() >= 1);
    }

    #[test]
    fn intermittent_wifi() {
        let fixture = Fixture::new();
        fixture.push_step(Some(Vec::new()), false);
        fixture.push_step(None, true);
        fixture.quit_on();
        fixture.provider().start_data_provider();
        fixture.run();
        assert_eq!(fixture.policy.initial_calls.get(), 1);
        assert!(fixture.policy.polling_calls.get() >= 1);
        assert_eq!(fixture.policy.no_wifi_calls.get(), 1);
    }

    #[test]
    fn do_an_empty_scan() {
        let fixture = Fixture::new();
        fixture.push_step(Some(Vec::new()), true);
        fixture.quit_on();
        fixture.provider().start_data_provider();
        fixture.run();
        assert_eq!(fixture.policy.initial_calls.get(), 1);
        assert!(fixture.policy.polling_calls.get() >= 1);

        let mut data = WifiData::default();
        assert!(fixture.provider().get_data(&mut data));
        assert!(data.is_empty());
    }

    #[test]
    fn do_scan_with_results() {
        let fixture = Fixture::new();
        let single = access_point("00:11:22:33:44:55");
        fixture.push_step(Some(vec![single.clone()]), true);
        fixture.quit_on();
        fixture.provider().start_data_provider();
        fixture.run();
        assert_eq!(fixture.policy.initial_calls.get(), 1);
        assert!(fixture.policy.polling_calls.get() >= 1);

        let mut data = WifiData::default();
        assert!(fixture.provider().get_data(&mut data));
        assert_eq!(data.len(), 1);
        let first = data.access_points().next();
        assert_eq!(
            first.map(|ap| ap.mac_address.as_str()),
            Some("00:11:22:33:44:55")
        );
    }

    #[test]
    fn delayed_by_policy() {
        let mut fixture = Fixture::new();
        // Initial scan: no delay. Third scan, after recreating the provider:
        // a delay of 1000 ms.
        fixture.policy.initial_script.borrow_mut().extend([0, 1000]);
        // Second scan: a delay of 1000 ms.
        fixture.policy.polling_script.borrow_mut().push_back(1000);
        // A successful scan that found no Wi-Fi access points.
        fixture.push_step(Some(Vec::new()), true);
        fixture.quit_on();

        // The initial scan is scheduled with InitialInterval and not delayed.
        fixture.provider().start_data_provider();
        assert!(!fixture.provider().delayed_by_policy());

        // The scan completes, marks the first scan complete, and schedules
        // another one after PollingInterval.
        fixture.run();
        assert!(fixture.provider().delayed_by_policy());

        // Destroy and recreate the provider. The new scan uses InitialInterval,
        // and now incurs a delay.
        fixture.recreate_provider();
        fixture.provider().start_data_provider();
        assert!(fixture.provider().delayed_by_policy());
    }
}
