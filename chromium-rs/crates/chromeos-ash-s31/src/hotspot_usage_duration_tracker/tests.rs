// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `hotspot_usage_duration_tracker`, ported from
//! `hotspot_usage_duration_tracker_unittest.cc`. The C++ `FakeActiveHost` is the
//! active host here, which is driven through its `set_active_host_*` methods.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use chromeos_ash_s4::remote_device::RemoteDevice;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s5::tether::tether_host_fetcher::TetherHostFetcher;
use chromeos_ash_s8::tether::pref_names::{
    ACTIVE_HOST_DEVICE_ID, ACTIVE_HOST_STATUS, TETHER_NETWORK_GUID, WIFI_NETWORK_GUID,
};
use chromeos_ash_s9::tether::active_host::ActiveHost;
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::metrics::Histograms;
use chromium_base::time::{TestClock, Time, TimeDelta};
use chromium_base::value::Value;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;

use super::*;
use crate::test_support::MemoryPrefStore;

const TEST_TETHER_NETWORK_GUID: &str = "testTetherNetworkGuid";
const TEST_WIFI_NETWORK_GUID: &str = "testWifiNetworkGuid";

fn test_duration() -> TimeDelta {
    TimeDelta::from_secs(5)
}

/// The device that the tether host fetcher returns. The active host asks the
/// fetcher for the host when it changes, so the fetcher needs one.
fn test_device() -> RemoteDeviceRef {
    RemoteDeviceRef::new(Arc::new(RemoteDevice {
        user_email: "user@example.com".to_owned(),
        instance_id: "instance".to_owned(),
        name: "Device".to_owned(),
        pii_free_name: "Device".to_owned(),
        public_key: vec![1; 32],
        persistent_symmetric_key: vec![1; 32],
        last_update_time_millis: 1000,
        software_features: BTreeMap::new(),
        beacon_seeds: Vec::new(),
        bluetooth_public_address: "00:00:00:00:00:01".to_owned(),
    }))
}

/// The presence device type of the helper below. The tests use only remote devices,
/// so no value of this type exists.
#[derive(Clone, PartialEq)]
enum NoPresenceDevice {}

impl PresenceDevice for NoPresenceDevice {
    fn device_id(&self) -> String {
        match *self {}
    }

    fn device_name(&self) -> String {
        match *self {}
    }
}

/// The ID of the test device. The active host compares it with the ID of the host
/// that the fetcher returns, so the two must be the same.
fn test_device_id() -> String {
    TetherHost::<NoPresenceDevice>::from_remote_device_ref(test_device()).get_device_id()
}

/// The preferences that the active host keeps, with their defaults.
fn register_active_host_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        ACTIVE_HOST_STATUS,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    for name in [
        ACTIVE_HOST_DEVICE_ID,
        TETHER_NETWORK_GUID,
        WIFI_NETWORK_GUID,
    ] {
        registry.register_preference(
            name,
            Value::String(String::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }
}

/// The preferences of the active host, in memory.
fn make_pref_service() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    register_active_host_prefs(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// The fixture of the tests: the active host with its clock and histograms, and
/// the tracker that observes the active host.
struct Fixture {
    tether_host_fetcher: TetherHostFetcher,
    pref_service: Rc<PrefService>,
    clock: TestClock,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        clock.set_now(Time::UNIX_EPOCH);
        let mut tether_host_fetcher = TetherHostFetcher::new();
        tether_host_fetcher.tether_host = Some(test_device());
        Self {
            tether_host_fetcher,
            pref_service: make_pref_service(),
            clock,
            histograms: Histograms::default(),
        }
    }

    fn advance_clock(&self) {
        self.clock.advance(test_duration());
    }

    fn total_count(&self) -> usize {
        self.histograms.total(HOTSPOT_USAGE_DURATION_HISTOGRAM)
    }

    fn time_bucket_count(&self, duration: TimeDelta) -> usize {
        self.histograms
            .count(HOTSPOT_USAGE_DURATION_HISTOGRAM, duration.in_millis())
    }
}

#[test]
fn test_no_connection() {
    let fixture = Fixture::new();
    let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
    let _tracker = HotspotUsageDurationTracker::new(
        &active_host,
        Rc::new(fixture.clock.clone()),
        fixture.histograms.clone(),
    );

    // Attempt a connection but fail to connect. No duration should be logged.
    active_host.set_active_host_connecting(&test_device_id(), TEST_TETHER_NETWORK_GUID);
    fixture.advance_clock();
    active_host.set_active_host_disconnected();
    assert_eq!(0, fixture.total_count());

    fixture.advance_clock();

    // Fail one more attempt.
    active_host.set_active_host_connecting(&test_device_id(), TEST_TETHER_NETWORK_GUID);
    fixture.advance_clock();
    active_host.set_active_host_disconnected();
    assert_eq!(0, fixture.total_count());
}

#[test]
fn test_connections() {
    let fixture = Fixture::new();
    let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
    let _tracker = HotspotUsageDurationTracker::new(
        &active_host,
        Rc::new(fixture.clock.clone()),
        fixture.histograms.clone(),
    );

    // Connect, have some time pass, then disconnect. Metric should have been
    // logged.
    active_host.set_active_host_connecting(&test_device_id(), TEST_TETHER_NETWORK_GUID);
    active_host.set_active_host_connected(
        &test_device_id(),
        TEST_TETHER_NETWORK_GUID,
        TEST_WIFI_NETWORK_GUID,
    );
    fixture.advance_clock();
    active_host.set_active_host_disconnected();
    assert_eq!(1, fixture.time_bucket_count(test_duration()));

    fixture.advance_clock();

    // Try one more time, advancing the clock for twice as long.
    active_host.set_active_host_connecting(&test_device_id(), TEST_TETHER_NETWORK_GUID);
    active_host.set_active_host_connected(
        &test_device_id(),
        TEST_TETHER_NETWORK_GUID,
        TEST_WIFI_NETWORK_GUID,
    );
    fixture.advance_clock();
    fixture.advance_clock();
    active_host.set_active_host_disconnected();
    assert_eq!(1, fixture.time_bucket_count(test_duration().mul(2)));
}

#[test]
fn test_error_condition() {
    let fixture = Fixture::new();
    let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
    let _tracker = HotspotUsageDurationTracker::new(
        &active_host,
        Rc::new(fixture.clock.clone()),
        fixture.histograms.clone(),
    );

    active_host.set_active_host_connecting(&test_device_id(), TEST_TETHER_NETWORK_GUID);
    active_host.set_active_host_connected(
        &test_device_id(),
        TEST_TETHER_NETWORK_GUID,
        TEST_WIFI_NETWORK_GUID,
    );
    fixture.advance_clock();

    // Transition from CONNECTED to CONNECTING. This should never actually happen,
    // so we can assume that some error occurred. No metric should be logged.
    active_host.set_active_host_connecting(&test_device_id(), TEST_TETHER_NETWORK_GUID);
    assert_eq!(0, fixture.total_count());
}
