// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A location provider that asks a network service for the position
//! (`network_location_provider.h`, `network_location_provider.cc`).
//!
//! The provider keeps the latest Wi-Fi scan and sends a request when the
//! scan changes significantly. A position from the cache is used when the
//! scan matches one that was already resolved.
//!
//! The C++ provider gets its Wi-Fi data through `WifiDataProviderHandle`,
//! which is not in this crate. The caller supplies a [`WifiDataHandleFactory`].
//! The handle calls the update callback when the data changes.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskId;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

use crate::env::Env;
use crate::location_provider::{LocationProvider, LocationProviderUpdateCallback};
use crate::network_location_request::{
    LocationResponseResult, LocationTransport, NetworkLocationRequest,
    NetworkLocationRequestResult, NetworkLocationRequestSource,
};
use crate::position_cache::PositionCache;
use crate::types::{
    validate_geoposition, AccessPointData, GeolocationDiagnostics, GeopositionResult,
    NetworkLocationDiagnostics, NetworkLocationResponse, ProviderState,
};
use crate::wifi_data::WifiData;
use crate::wifi_data_provider::WifiDataUpdateCallback;

/// The most recent Wi-Fi scan, as a handle to a provider. In C++ this is
/// `WifiDataProviderHandle`. The handle owns the callback registration, and
/// dropping it removes the registration.
pub trait WifiDataHandle {
    /// Fills `data` with the scan. Returns whether the scan is complete.
    fn get_data(&mut self, data: &mut WifiData) -> bool;
    /// Whether scanning is delayed by the scanning policy.
    fn delayed_by_policy(&mut self) -> bool;
}

/// Creates a handle that calls the callback when the Wi-Fi data changes.
pub type WifiDataHandleFactory = Rc<dyn Fn(WifiDataUpdateCallback) -> Box<dyn WifiDataHandle>>;

/// Called with the access points sent in a request, for diagnostics.
pub type NetworkRequestCallback = Rc<dyn Fn(Vec<AccessPointData>)>;

/// Called with the raw response, for diagnostics. `None` if the response had
/// no usable location.
pub type NetworkResponseCallback = Rc<dyn Fn(Option<NetworkLocationResponse>)>;

/// The diagnostics hooks, which C++ passes as separate arguments.
#[derive(Clone)]
pub struct NetworkHooks {
    /// Called when the diagnostics change.
    pub internals_updated: Rc<dyn Fn()>,
    pub network_request: NetworkRequestCallback,
    pub network_response: NetworkResponseCallback,
}

/// The longest time to wait for a complete set of Wi-Fi data before the
/// request is sent (`kDataCompleteWaitSeconds`).
const DATA_COMPLETE_WAIT: TimeDelta = TimeDelta::from_secs(2);

/// The longest age of a cached network position that is still returned as
/// fresh. It must be at least as long as the longest polling interval
/// (`kLastPositionMaxAgeSeconds`).
const LAST_POSITION_MAX_AGE: TimeDelta = TimeDelta::from_secs(10 * 60);

const HIST_TIME_TO_FIRST_POSITION: &str = "Geolocation.NetworkLocationProvider.TimeToFirstPosition";
const HIST_SESSION_RESULT: &str = "Geolocation.NetworkLocationProvider.SessionResult";

/// The network location provider. The public methods take `&self`, since the
/// timers and the wifi callback refer back to the provider. The state lives
/// behind a shared cell.
pub struct NetworkLocationProvider {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    env: Env,
    wifi_factory: WifiDataHandleFactory,
    /// Valid between `start_provider` and `stop_provider`.
    wifi_handle: Option<Box<dyn WifiDataHandle>>,
    /// Stored for diagnostics only. It does not change the behaviour.
    high_accuracy: bool,
    wifi_data: WifiData,
    is_wifi_data_complete: bool,
    /// The time of the latest Wi-Fi update that was complete.
    wifi_timestamp: Time,
    position_cache: Rc<dyn PositionCache>,
    update_callback: Option<LocationProviderUpdateCallback>,
    is_permission_granted: bool,
    is_new_data_available: bool,
    request: NetworkLocationRequest,
    hooks: NetworkHooks,
    position_received: bool,
    /// The first error in this session, or `None` if there was none.
    first_session_error: Option<NetworkLocationRequestResult>,
    /// Set by `start_provider`. Also marks that the provider has started.
    start_time: Option<TimeTicks>,
    /// The delayed request. Cancelled by `stop_provider`.
    delayed_request_position: Option<TaskId>,
}

impl NetworkLocationProvider {
    pub fn new(
        env: &Env,
        transport: Rc<dyn LocationTransport>,
        api_key: &str,
        position_cache: Rc<dyn PositionCache>,
        wifi_factory: WifiDataHandleFactory,
        hooks: NetworkHooks,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<RefCell<Inner>>| {
            let weak = weak.clone();
            let request_callback = Rc::new(
                move |result: LocationResponseResult, wifi_data: &WifiData| {
                    if let Some(inner) = weak.upgrade() {
                        on_location_response(&inner, result, wifi_data);
                    }
                },
            );
            let request = NetworkLocationRequest::new(env, transport, api_key, request_callback);
            RefCell::new(Inner {
                env: env.clone(),
                wifi_factory,
                wifi_handle: None,
                high_accuracy: false,
                wifi_data: WifiData::default(),
                is_wifi_data_complete: false,
                wifi_timestamp: Time::default(),
                position_cache,
                update_callback: None,
                is_permission_granted: false,
                is_new_data_available: false,
                request,
                hooks,
                position_received: false,
                first_session_error: None,
                start_time: None,
                delayed_request_position: None,
            })
        });
        Self { inner }
    }

    /// Call this when the Wi-Fi data has changed. The handle calls this from
    /// its update callback.
    pub fn on_wifi_data_update(&self) {
        on_wifi_data_update(&self.inner);
    }

    /// Whether `start_provider` has been called without a matching stop.
    fn is_started(&self) -> bool {
        self.inner.borrow().start_time.is_some()
    }
}

impl Drop for NetworkLocationProvider {
    /// Stops the provider if it is running, as the C++ destructor does.
    fn drop(&mut self) {
        if self.is_started() {
            self.stop_provider();
        }
    }
}

impl LocationProvider for NetworkLocationProvider {
    fn fill_diagnostics(&self, diagnostics: &mut GeolocationDiagnostics) {
        let inner = self.inner.borrow();
        diagnostics.provider_state = match (inner.start_time.is_some(), inner.high_accuracy) {
            (false, _) => ProviderState::Stopped,
            (true, true) => ProviderState::HighAccuracy,
            (true, false) => ProviderState::LowAccuracy,
        };
        diagnostics.network_location_diagnostics = Some(NetworkLocationDiagnostics {
            access_point_data: inner.wifi_data.access_points().cloned().collect(),
            wifi_timestamp: (!inner.wifi_timestamp.is_null()).then_some(inner.wifi_timestamp),
        });
    }

    fn set_update_callback(&mut self, callback: LocationProviderUpdateCallback) {
        self.inner.borrow_mut().update_callback = Some(callback);
    }

    fn start_provider(&mut self, high_accuracy: bool) {
        start_provider(&self.inner, high_accuracy);
    }

    fn stop_provider(&mut self) {
        stop_provider(&self.inner);
    }

    fn get_position(&self) -> Option<GeopositionResult> {
        let cache = self.inner.borrow().position_cache.clone();
        cache.last_used_network_position()
    }

    fn on_permission_granted(&mut self) {
        let (was_granted, started, hooks) = {
            let mut inner = self.inner.borrow_mut();
            let was_granted = inner.is_permission_granted;
            inner.is_permission_granted = true;
            (was_granted, inner.start_time.is_some(), inner.hooks.clone())
        };
        if !was_granted && started {
            request_position(&self.inner);
            (hooks.internals_updated)();
        }
    }
}

/// `StartProvider`.
fn start_provider(inner: &Rc<RefCell<Inner>>, high_accuracy: bool) {
    let (env, factory) = {
        let mut state = inner.borrow_mut();
        state.high_accuracy = high_accuracy;
        if state.start_time.is_some() {
            return;
        }
        state.start_time = Some(state.env.tasks.now_ticks());
        (state.env.clone(), state.wifi_factory.clone())
    };
    // The handle registers a callback, which calls `on_wifi_data_update`
    // through a weak reference, so that it does nothing after the provider is gone.
    let weak = Rc::downgrade(inner);
    let update: WifiDataUpdateCallback = Rc::new(move || {
        if let Some(inner) = weak.upgrade() {
            on_wifi_data_update(&inner);
        }
    });
    let handle = factory(update);
    let weak = Rc::downgrade(inner);
    let delayed = env.tasks.post_delayed(DATA_COMPLETE_WAIT, move || {
        if let Some(inner) = weak.upgrade() {
            request_position(&inner);
        }
    });
    {
        let mut state = inner.borrow_mut();
        state.wifi_handle = Some(handle);
        state.delayed_request_position = Some(delayed);
    }
    on_wifi_data_update(inner);
}

/// `StopProvider`. Does nothing if the provider is not running.
fn stop_provider(inner: &Rc<RefCell<Inner>>) {
    let (histograms, tasks, handle, delayed, result) = {
        let mut state = inner.borrow_mut();
        if state.start_time.is_none() {
            return;
        }
        // Record the session result if there was an error, or at least one
        // valid position. Short sessions with no position are not recorded.
        let result = if state.first_session_error.is_some() || state.position_received {
            Some(
                state
                    .first_session_error
                    .unwrap_or(NetworkLocationRequestResult::Success),
            )
        } else {
            None
        };
        state.position_received = false;
        state.first_session_error = None;
        state.start_time = None;
        (
            state.env.histograms.clone(),
            state.env.tasks.clone(),
            state.wifi_handle.take(),
            state.delayed_request_position.take(),
            result,
        )
    };
    if let Some(result) = result {
        histograms.record(HIST_SESSION_RESULT, result as i64);
    }
    // Dropping the handle unregisters its callback. Dropping it here, outside
    // the borrow, is safe either way.
    drop(handle);
    if let Some(delayed) = delayed {
        tasks.cancel(delayed);
    }
}

/// `OnWifiDataUpdate`. Takes the latest data from the handle.
fn on_wifi_data_update(inner: &Rc<RefCell<Inner>>) {
    // The handle is taken out so that it is not borrowed while the state is.
    let Some(mut handle) = inner.borrow_mut().wifi_handle.take() else {
        return;
    };
    let mut data = WifiData::default();
    let complete = handle.get_data(&mut data);
    let delayed = handle.delayed_by_policy();
    let hooks = {
        let mut state = inner.borrow_mut();
        state.wifi_handle = Some(handle);
        state.wifi_data = data;
        state.is_wifi_data_complete = complete;
        if complete {
            state.wifi_timestamp = state.env.tasks.now();
            state.is_new_data_available = true;
        }
        state.hooks.clone()
    };
    // When a request is made, the latest Wi-Fi data goes to the service. If
    // the data is incomplete but a cached estimate exists, the estimate may be
    // returned. An incomplete scan that is still running means the provider
    // should wait for it. A scan that is delayed by policy can take minutes,
    // so the cached estimate is used then.
    if complete || delayed {
        request_position(inner);
    }
    (hooks.internals_updated)();
}

/// `RequestPosition`. Returns a cached estimate if one is recent and no new
/// estimate is expected. Otherwise it resolves the scan from the cache, or
/// sends a request.
fn request_position(inner: &Rc<RefCell<Inner>>) {
    let (cache, request, env) = {
        let state = inner.borrow();
        (
            state.position_cache.clone(),
            state.request.clone(),
            state.env.clone(),
        )
    };
    // The wifi polling policy may hold back fresh data for minutes. So a
    // recent cached estimate is returned as if it were fresh, when no new
    // data is available and no request is in flight.
    let last_result = cache.last_used_network_position();
    let (is_new, granted) = {
        let state = inner.borrow();
        (state.is_new_data_available, state.is_permission_granted)
    };
    if !is_new && !request.is_request_pending() {
        if let Some(GeopositionResult::Position(last_position)) = &last_result {
            if validate_geoposition(last_position) {
                let now = env.tasks.now();
                let last_position_age = now - last_position.timestamp;
                let callback = inner.borrow().update_callback.clone();
                if last_position_age.in_secs() < LAST_POSITION_MAX_AGE.in_secs() {
                    if let Some(callback) = callback {
                        // Use the current time as the timestamp of this estimate.
                        let mut result = GeopositionResult::Position(last_position.clone());
                        if let Some(position) = result.position_mut() {
                            position.timestamp = now;
                        }
                        callback(result);
                    }
                }
            }
        }
    }
    if !is_new || !inner.borrow().is_wifi_data_complete {
        return;
    }
    let (wifi_data, wifi_timestamp) = {
        let state = inner.borrow();
        (state.wifi_data.clone(), state.wifi_timestamp)
    };
    if let Some(mut cached) = cache.find_position(&wifi_data) {
        // The timestamp of the fix is the time of the Wi-Fi scan, not the
        // time that the cached estimate was made.
        cached.timestamp = wifi_timestamp;
        let result = GeopositionResult::Position(cached);
        inner.borrow_mut().is_new_data_available = false;
        cache.set_last_used_network_position(&result);
        let callback = inner.borrow().update_callback.clone();
        if let Some(callback) = callback {
            callback(result);
        }
        return;
    }
    // Do not send network requests until permission is granted.
    if !granted {
        return;
    }
    let hooks = {
        let mut state = inner.borrow_mut();
        state.is_new_data_available = false;
        state.hooks.clone()
    };
    // The request in flight is replaced by this one. The C++ code also
    // cancels a pending request here, which `make_request` does.
    request.make_request(
        &wifi_data,
        wifi_timestamp,
        NetworkLocationRequestSource::NetworkLocationProvider,
    );
    (hooks.network_request)(request.request_data_for_diagnostics());
}

/// `OnLocationResponse`. The response is cached, sent to the caller, and
/// reported to the diagnostics.
fn on_location_response(
    inner: &Rc<RefCell<Inner>>,
    result: LocationResponseResult,
    wifi_data: &WifiData,
) {
    let (cache, env, callback, hooks) = {
        let mut state = inner.borrow_mut();
        if result.result_code != NetworkLocationRequestResult::Success
            && state.first_session_error.is_none()
        {
            state.first_session_error = Some(result.result_code);
        }
        (
            state.position_cache.clone(),
            state.env.clone(),
            state.update_callback.clone(),
            state.hooks.clone(),
        )
    };
    // Record the position and update the cache.
    cache.set_last_used_network_position(&result.position);
    if let GeopositionResult::Position(position) = &result.position {
        if validate_geoposition(position) {
            cache.cache_position(wifi_data, position);
            // The time to the first position is recorded once per session.
            // It is not recorded after the provider has stopped.
            let start = {
                let mut state = inner.borrow_mut();
                let start = state.start_time;
                if !state.position_received && start.is_some() {
                    state.position_received = true;
                }
                start
            };
            if let Some(start) = start {
                let elapsed = env.tasks.now_ticks() - start;
                if elapsed.in_millis() >= 0 {
                    env.histograms
                        .record(HIST_TIME_TO_FIRST_POSITION, elapsed.in_millis());
                }
            }
        }
    }
    // Tell the listeners that a position is available.
    if let Some(callback) = callback {
        callback(result.position.clone());
    }
    (hooks.internals_updated)();
    (hooks.network_response)(result.raw_response);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        expected_url, FakePositionCache, FakeTransport, MockWifiDataProvider,
    };
    use crate::types::{Geoposition, GeopositionErrorCode};
    use chromium_base::value::Value;
    use std::cell::RefCell;

    const HTTP_OK: i32 = 200;

    /// The hooks, and what they recorded.
    #[derive(Default)]
    struct Recorded {
        requests: RefCell<Vec<Vec<AccessPointData>>>,
        responses: RefCell<Vec<Option<NetworkLocationResponse>>>,
        internals_updates: RefCell<usize>,
        updates: RefCell<Vec<GeopositionResult>>,
    }

    struct Setup {
        env: Env,
        transport: Rc<FakeTransport>,
        wifi: MockWifiDataProvider,
        cache: Rc<FakePositionCache>,
        recorded: Rc<Recorded>,
    }

    fn make_hooks(recorded: &Rc<Recorded>) -> NetworkHooks {
        let internals = recorded.clone();
        let requests = recorded.clone();
        let responses = recorded.clone();
        NetworkHooks {
            internals_updated: Rc::new(move || *internals.internals_updates.borrow_mut() += 1),
            network_request: Rc::new(move |aps| requests.requests.borrow_mut().push(aps)),
            network_response: Rc::new(move |response| {
                responses.responses.borrow_mut().push(response)
            }),
        }
    }

    fn setup() -> Setup {
        let env = Env::default();
        let recorded = Rc::new(Recorded::default());
        Setup {
            wifi: MockWifiDataProvider::new(&env),
            transport: Rc::new(FakeTransport::default()),
            cache: Rc::new(FakePositionCache::default()),
            recorded,
            env,
        }
    }

    impl Setup {
        fn create_provider(
            &self,
            permission_granted: bool,
            api_key: &str,
        ) -> NetworkLocationProvider {
            let mut provider = NetworkLocationProvider::new(
                &self.env,
                self.transport.clone() as Rc<dyn LocationTransport>,
                api_key,
                self.cache.clone() as Rc<dyn PositionCache>,
                self.wifi.factory(),
                make_hooks(&self.recorded),
            );
            if permission_granted {
                provider.on_permission_granted();
            }
            provider
        }

        fn create(&self, permission_granted: bool) -> NetworkLocationProvider {
            self.create_provider(permission_granted, "")
        }

        /// Records each update that the provider sends to a listener.
        fn listen(&self, provider: &mut NetworkLocationProvider) {
            let updates = self.recorded.clone();
            provider.set_update_callback(Rc::new(move |result| {
                updates.updates.borrow_mut().push(result);
            }));
        }

        fn last_update(&self) -> Option<GeopositionResult> {
            self.recorded.updates.borrow().last().cloned()
        }

        fn update_count(&self) -> usize {
            self.recorded.updates.borrow().len()
        }

        fn run(&self) {
            self.env.tasks.run_until_idle();
        }
    }

    fn reference_scan(ap_count: usize) -> WifiData {
        let mut data = WifiData::default();
        for i in 0..ap_count {
            data.insert(AccessPointData {
                mac_address: format!("{i:02}-34-56-78-54-32"),
                radio_signal_strength: i32::try_from(ap_count - i).unwrap_or(0),
                channel: index_to_channel(i),
                signal_to_noise: i32::try_from(i + 42).unwrap_or(0),
                timestamp: None,
            });
        }
        data
    }

    fn reference_scan_without_mac(ap_count: usize) -> WifiData {
        let mut data = WifiData::default();
        for i in 0..ap_count {
            data.insert(AccessPointData {
                radio_signal_strength: i32::try_from(ap_count - i).unwrap_or(0),
                channel: index_to_channel(i),
                signal_to_noise: i32::try_from(i + 42).unwrap_or(0),
                ..AccessPointData::default()
            });
        }
        data
    }

    fn reference_scan_only_mac(ap_count: usize) -> WifiData {
        let mut data = WifiData::default();
        for i in 0..ap_count {
            data.insert(AccessPointData {
                mac_address: format!("{i:02}-34-56-78-54-32"),
                ..AccessPointData::default()
            });
        }
        data
    }

    fn index_to_channel(index: usize) -> i32 {
        i32::try_from(index + 4).unwrap_or(0)
    }

    /// The JSON that the test expects for `count` access points, from
    /// `start_index`. Each entry has the four fields that are compared.
    fn expected_access_points(count: usize, start_index: i32) -> Vec<(String, i32, i32, i32)> {
        (0..count)
            .map(|i| {
                (
                    format!("{i:02}-34-56-78-54-32"),
                    start_index + i32::try_from(count - i).unwrap_or(0),
                    index_to_channel(i),
                    i32::try_from(i + 42).unwrap_or(0),
                )
            })
            .collect()
    }

    /// Checks that the pending request has valid JSON upload data, with the
    /// expected access points.
    fn check_request_is_valid(setup: &Setup, expected_aps: usize, start_index: i32) {
        assert_eq!(1, setup.transport.num_pending());
        let request = setup
            .transport
            .last_request()
            .unwrap_or_else(|| panic!("no request"));
        let parsed = Value::from_json(&request.body).unwrap_or_else(|| panic!("bad JSON"));
        let Value::Dict(dict) = parsed else {
            panic!("request is not a dictionary");
        };
        if expected_aps == 0 {
            assert!(!dict.contains_key("wifiAccessPoints"));
            return;
        }
        let Some(Value::List(list)) = dict.get("wifiAccessPoints") else {
            panic!("missing wifiAccessPoints");
        };
        let expected = expected_access_points(expected_aps, start_index);
        assert_eq!(expected.len(), list.len());
        for (value, (mac, strength, channel, snr)) in list.iter().zip(expected) {
            let Value::Dict(ap) = value else {
                panic!("access point is not a dictionary");
            };
            assert_eq!(
                Some(mac.as_str()),
                ap.get("macAddress").and_then(Value::as_str)
            );
            assert_eq!(
                Some(strength),
                ap.get("signalStrength").and_then(Value::as_int)
            );
            assert_eq!(Some(channel), ap.get("channel").and_then(Value::as_int));
            assert_eq!(
                Some(snr),
                ap.get("signalToNoiseRatio").and_then(Value::as_int)
            );
        }
    }

    const VALID_RESPONSE: &str = r#"{"accuracy": 1200.4, "location": {"lat": 51.0, "lng": -0.1}}"#;

    fn expect_position(result: Option<GeopositionResult>) -> Geoposition {
        let Some(GeopositionResult::Position(position)) = result else {
            panic!("expected a position, got {result:?}");
        };
        position
    }

    fn expect_error(result: Option<GeopositionResult>) -> crate::types::GeopositionError {
        let Some(GeopositionResult::Error(error)) = result else {
            panic!("expected an error, got {result:?}");
        };
        error
    }

    /// A position that is recent enough to be returned from the cache.
    fn reference_position(env: &Env, id: i32, age: TimeDelta) -> Geoposition {
        Geoposition {
            latitude: f64::from(id),
            longitude: f64::from(-(id + 1)),
            altitude: f64::from(2 * id),
            accuracy: f64::from(3 * id),
            timestamp: env.tasks.now() - age,
            ..Geoposition::default()
        }
    }

    #[test]
    fn create_destroy() {
        let setup = setup();
        let provider = setup.create(true);
        drop(provider);
    }

    #[test]
    fn empty_api_key_has_no_query() {
        let setup = setup();
        let mut provider = setup.create_provider(true, "");
        provider.start_provider(false);
        assert_eq!(1, setup.transport.num_pending());
        let url = setup
            .transport
            .last_request()
            .map(|r| r.url)
            .unwrap_or_default();
        assert!(!url.contains('?'));
    }

    #[test]
    fn non_empty_api_key_is_in_query() {
        let setup = setup();
        let mut provider = setup.create_provider(true, "fake_api_key_for_test");
        provider.start_provider(false);
        assert_eq!(1, setup.transport.num_pending());
        let url = setup
            .transport
            .last_request()
            .map(|r| r.url)
            .unwrap_or_default();
        assert_eq!(
            "https://www.googleapis.com/geolocation/v1/geolocate?key=fake_api_key_for_test",
            url
        );
        assert_eq!(expected_url("fake_api_key_for_test"), url);
    }

    #[test]
    fn start_provider_sends_request_with_no_access_points() {
        let setup = setup();
        let mut provider = setup.create(true);
        provider.start_provider(false);
        check_request_is_valid(&setup, 0, 0);
    }

    #[test]
    fn start_provider_no_mac_address() {
        let setup = setup();
        let mut provider = setup.create(true);
        provider.start_provider(false);
        // Access points with no MAC address are left out of the request.
        setup.wifi.set_data(reference_scan_without_mac(5));
        setup.run();
        assert_eq!(1, setup.transport.num_pending());
        check_request_is_valid(&setup, 0, 0);
    }

    #[test]
    fn multiple_wifi_scans_complete() {
        let setup = setup();
        let mut provider = setup.create(true);
        setup.listen(&mut provider);
        provider.start_provider(false);
        assert_eq!(1, setup.transport.num_pending());

        // 1. No fix: the provider reports an invalid position.
        setup
            .transport
            .respond(Some(r#"{"status": "ZERO_RESULTS"}"#), HTTP_OK);
        setup.run();
        let error = expect_error(provider.get_position());
        assert_eq!("Did not provide a good position fix", error.error_message);
        assert!(error.error_technical.is_empty());

        // 2. Wi-Fi data arrives, so a new request is made.
        let first_scan_aps = 6;
        setup.wifi.set_data(reference_scan(first_scan_aps));
        setup.run();
        check_request_is_valid(&setup, first_scan_aps, 0);

        // 3. A good fix.
        setup.transport.respond(Some(VALID_RESPONSE), HTTP_OK);
        setup.run();
        let position = expect_position(provider.get_position());
        assert_eq!(51.0, position.latitude);
        assert_eq!(-0.1, position.longitude);
        assert_eq!(1200.4, position.accuracy);
        assert!(!position.timestamp.is_null());
        assert!(validate_geoposition(&position));

        // 4. One access point fewer is close enough: no request.
        setup.wifi.set_data(reference_scan(first_scan_aps - 1));
        setup.run();
        assert_eq!(0, setup.transport.num_pending());
        let position = expect_position(provider.get_position());
        assert_eq!(51.0, position.latitude);
        assert_eq!(-0.1, position.longitude);
        assert!(validate_geoposition(&position));

        // 5. More than twice the access points: a new request.
        let third_scan_aps = first_scan_aps * 2 + 1;
        setup.wifi.set_data(reference_scan(third_scan_aps));
        setup.run();
        check_request_is_valid(&setup, third_scan_aps, 0);

        // 6. A network error: no fix any more.
        setup.transport.respond_network_error(-1, "ERR_FAILED");
        setup.run();
        let error = expect_error(provider.get_position());
        assert_eq!(
            "Network error. Check DevTools console for more information.",
            error.error_message
        );
        assert_eq!(
            "Network location provider at 'https://www.googleapis.com/' : ERR_FAILED.",
            error.error_technical
        );

        // 7. The original scan again: served from the cache.
        setup.wifi.set_data(reference_scan(first_scan_aps));
        setup.run();
        assert_eq!(0, setup.transport.num_pending());
        let position = expect_position(provider.get_position());
        assert_eq!(51.0, position.latitude);
        assert_eq!(-0.1, position.longitude);
        assert!(validate_geoposition(&position));
    }

    #[test]
    fn no_request_on_startup_until_wifi_data() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.listen(&mut provider);
        setup.run();
        assert_eq!(0, setup.transport.num_pending());
        setup.wifi.set_data(reference_scan(1));
        setup.run();
        assert_eq!(1, setup.transport.num_pending());
    }

    #[test]
    fn new_data_replaces_existing_network_request() {
        let setup = setup();
        let mut provider = setup.create(true);
        provider.start_provider(false);
        check_request_is_valid(&setup, 0, 0);
        setup.wifi.set_data(reference_scan(4));
        setup.run();
        check_request_is_valid(&setup, 4, 0);
    }

    #[test]
    fn network_request_deferred_for_permission() {
        let setup = setup();
        let mut provider = setup.create(false);
        provider.start_provider(false);
        assert_eq!(0, setup.transport.num_pending());
        provider.on_permission_granted();
        assert_eq!(1, setup.transport.num_pending());
    }

    #[test]
    fn network_request_with_wifi_data_deferred_for_permission() {
        let setup = setup();
        let mut provider = setup.create(false);
        provider.start_provider(false);
        assert_eq!(0, setup.transport.num_pending());
        setup.wifi.set_data(reference_scan(4));
        setup.run();
        assert_eq!(0, setup.transport.num_pending());
        provider.on_permission_granted();
        check_request_is_valid(&setup, 4, 0);
    }

    #[test]
    fn network_request_service_bad_request() {
        let setup = setup();
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.listen(&mut provider);
        assert_eq!(1, setup.transport.num_pending());
        setup.transport.respond(Some(""), 400);
        setup.run();
        let error = expect_error(setup.last_update());
        assert_eq!(
            "Failed to query location from network service. Check the DevTools console for more information.",
            error.error_message
        );
        assert_eq!(
            "Network location provider at 'https://www.googleapis.com/' : Returned error code 400.",
            error.error_technical
        );
        assert_eq!(GeopositionErrorCode::PositionUnavailable, error.error_code);
    }

    #[test]
    fn network_request_response_malformed() {
        let setup = setup();
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.listen(&mut provider);
        setup
            .transport
            .respond(Some(r#"{"status MALFORMED"}"#), HTTP_OK);
        setup.run();
        let error = expect_error(setup.last_update());
        assert_eq!("Response was malformed", error.error_message);
        assert!(error.error_technical.is_empty());
    }

    #[test]
    fn last_position_cache() {
        let setup = setup();
        let mut provider = setup.create(true);
        provider.start_provider(false);
        assert!(provider.get_position().is_none());
        assert!(setup.cache.last_used_network_position().is_none());
        setup.wifi.set_data(reference_scan(6));
        setup.run();
        check_request_is_valid(&setup, 6, 0);
        setup.transport.respond(Some(VALID_RESPONSE), HTTP_OK);
        setup.run();
        let position = expect_position(provider.get_position());
        assert_eq!(51.0, position.latitude);
        assert_eq!(-0.1, position.longitude);
        assert_eq!(1200.4, position.accuracy);
        assert!(validate_geoposition(&position));
        // The cache keeps the estimate after the provider stops.
        provider.stop_provider();
        drop(provider);
        let kept = expect_position(setup.cache.last_used_network_position());
        assert_eq!(51.0, kept.latitude);
        // A restarted provider sees the same estimate.
        let mut provider = setup.create(true);
        provider.start_provider(false);
        let position = expect_position(provider.get_position());
        assert_eq!(51.0, position.latitude);
        assert_eq!(1200.4, position.accuracy);
    }

    #[test]
    fn last_position_cache_used() {
        let setup = setup();
        let seeded = reference_position(&setup.env, 0, TimeDelta::from_minutes(5));
        setup
            .cache
            .set_last_used_network_position(&GeopositionResult::Position(seeded.clone()));
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(false);
        provider.start_provider(false);
        setup.listen(&mut provider);
        provider.on_permission_granted();
        setup.run();
        assert_eq!(1, setup.update_count());
        let listened = expect_position(setup.last_update());
        assert!(validate_geoposition(&listened));
        assert_eq!(seeded.latitude, listened.latitude);
        assert_eq!(seeded.longitude, listened.longitude);
        assert_eq!(seeded.accuracy, listened.accuracy);
        assert!(seeded.timestamp < listened.timestamp);
    }

    #[test]
    fn last_position_not_used_too_old() {
        let setup = setup();
        let seeded = reference_position(&setup.env, 0, TimeDelta::from_minutes(20));
        setup
            .cache
            .set_last_used_network_position(&GeopositionResult::Position(seeded));
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(false);
        provider.start_provider(false);
        setup.listen(&mut provider);
        provider.on_permission_granted();
        setup.run();
        assert_eq!(0, setup.update_count());
    }

    #[test]
    fn last_position_not_used_new_data() {
        let setup = setup();
        let seeded = reference_position(&setup.env, 0, TimeDelta::from_minutes(5));
        setup
            .cache
            .set_last_used_network_position(&GeopositionResult::Position(seeded));
        setup.wifi.set_data(reference_scan(6));
        let mut provider = setup.create(false);
        setup.listen(&mut provider);
        provider.start_provider(false);
        setup.run();
        assert_eq!(0, setup.update_count());
        assert_eq!(0, setup.transport.num_pending());
        setup.wifi.set_got_data(false);
        provider.on_permission_granted();
        setup.run();
        assert_eq!(0, setup.update_count());
        assert_eq!(1, setup.transport.num_pending());
    }

    #[test]
    fn diagnostics_empty() {
        let setup = setup();
        let provider = setup.create(true);
        let mut diagnostics = GeolocationDiagnostics::default();
        provider.fill_diagnostics(&mut diagnostics);
        let network = diagnostics.network_location_diagnostics.unwrap_or_default();
        assert!(network.access_point_data.is_empty());
        assert!(network.wifi_timestamp.is_none());
    }

    #[test]
    fn diagnostics_no_access_points() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.wifi.set_data(WifiData::default());
        setup.run();
        let mut diagnostics = GeolocationDiagnostics::default();
        provider.fill_diagnostics(&mut diagnostics);
        let network = diagnostics.network_location_diagnostics.unwrap_or_default();
        assert!(network.access_point_data.is_empty());
        assert!(network.wifi_timestamp.is_none());
    }

    #[test]
    fn diagnostics_access_point_data() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.wifi.set_data(reference_scan(6));
        let wifi_time = setup.env.tasks.now();
        setup.run();
        assert_eq!(1, setup.recorded.requests.borrow().len());
        let mut diagnostics = GeolocationDiagnostics::default();
        provider.fill_diagnostics(&mut diagnostics);
        let network = diagnostics.network_location_diagnostics.unwrap_or_default();
        assert_eq!(6, network.access_point_data.len());
        assert_eq!(Some(wifi_time), network.wifi_timestamp);
    }

    #[test]
    fn diagnostics_access_point_data_missing_keys() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.wifi.set_data(reference_scan_only_mac(6));
        let wifi_time = setup.env.tasks.now();
        setup.run();
        let mut diagnostics = GeolocationDiagnostics::default();
        provider.fill_diagnostics(&mut diagnostics);
        let network = diagnostics.network_location_diagnostics.unwrap_or_default();
        assert_eq!(6, network.access_point_data.len());
        assert_eq!(Some(wifi_time), network.wifi_timestamp);
    }

    #[test]
    fn diagnostics_network_request_response() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.wifi.set_data(reference_scan(6));
        setup.run();
        {
            let requests = setup.recorded.requests.borrow();
            assert_eq!(6, requests.last().map(Vec::len).unwrap_or(0));
        }
        assert_eq!(1, setup.transport.num_pending());
        setup.transport.respond(Some(VALID_RESPONSE), HTTP_OK);
        setup.run();
        let responses = setup.recorded.responses.borrow();
        let Some(Some(response)) = responses.last() else {
            panic!("expected a response");
        };
        assert_eq!(51.0, response.latitude);
        assert_eq!(-0.1, response.longitude);
        assert_eq!(Some(1200.4), response.accuracy);
    }

    #[test]
    fn diagnostics_empty_network_request() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.wifi.set_data(reference_scan(6));
        setup.run();
        assert_eq!(1, setup.transport.num_pending());
        setup.wifi.set_data(WifiData::default());
        setup.run();
        let requests = setup.recorded.requests.borrow();
        assert!(requests.last().is_some_and(Vec::is_empty));
    }

    #[test]
    fn diagnostics_no_accuracy_in_network_response() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.wifi.set_data(reference_scan(6));
        setup.run();
        assert_eq!(1, setup.transport.num_pending());
        setup
            .transport
            .respond(Some(r#"{"location": {"lat": 51.0, "lng": -0.1}}"#), HTTP_OK);
        setup.run();
        let responses = setup.recorded.responses.borrow();
        let Some(Some(response)) = responses.last() else {
            panic!("expected a response");
        };
        assert_eq!(51.0, response.latitude);
        assert_eq!(-0.1, response.longitude);
        assert_eq!(None, response.accuracy);
    }

    #[test]
    fn diagnostics_no_location_in_network_response() {
        let setup = setup();
        setup.wifi.set_got_data(false);
        let mut provider = setup.create(true);
        provider.start_provider(false);
        setup.wifi.set_data(reference_scan(6));
        setup.run();
        assert_eq!(1, setup.transport.num_pending());
        setup.transport.respond(Some(r#"{ "bad": 123 }"#), HTTP_OK);
        setup.run();
        let responses = setup.recorded.responses.borrow();
        assert!(matches!(responses.last(), Some(None)));
    }
}
