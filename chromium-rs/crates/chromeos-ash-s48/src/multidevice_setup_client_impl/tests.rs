// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `multidevice_setup_client_impl`, ported from
//! `multidevice_setup_client_impl_unittest.cc`.
//!
//! The C++ test runs the client against the real MultiDeviceSetup service,
//! which is in no slice. Here the pipe goes straight to [`FakeMultiDeviceSetup`],
//! which records the calls and answers them when the test says so. The devices
//! are the ones that `CreateRemoteDeviceListForTest` makes.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use chromeos_ash_s16::multidevice_setup_client::{
    FeatureStatesMap, HostStatusWithDevice, MultiDeviceSetupClient, MultiDeviceSetupClientObserver,
    generate_default_feature_states_map,
};
use chromeos_ash_s26::multidevice_mojom_traits::remote_device_to_mojom;
use chromeos_ash_s4::beacon_seed::BeaconSeed;
use chromeos_ash_s4::remote_device::{RemoteDevice, RemoteDeviceList};
use chromeos_ash_s4::remote_device_ref::{RemoteDeviceRef, RemoteDeviceRefList};
use chromeos_ash_s4::software_feature::SoftwareFeature;
use chromeos_ash_s4::software_feature_state::SoftwareFeatureState;
use chromium_base::metrics::Histograms;
use chromium_base::strings::base64url_encode;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::components::multidevice::mojom::multidevice_types::RemoteDevice as MojomRemoteDevice;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    AccountStatusChangeDelegate, EventTypeForDebugging, Feature, FeatureState, FeatureStateObserver,
    HostDevice, HostStatus, HostStatusObserver, MultiDeviceSetup,
};

use super::Factory;

const NUM_TEST_DEVICES: usize = 5;
const MULTIDEVICE_BETTER_TOGETHER_METRIC: &str =
    "MultiDevice.BetterTogetherSuite.MultiDeviceFeatureState.MojoClient";

/// `InstanceIdFromInt64`: the big-endian bytes of `number`, with the first four
/// bits set to 0x7, as Instance IDs need.
fn instance_id_from_i64(number: i64) -> String {
    let mut bytes = number.to_be_bytes();
    bytes[0] &= 0x0f;
    bytes[0] |= 0x70;
    base64url_encode(&bytes, false)
}

/// `CreateRemoteDeviceForTest`.
fn create_remote_device_for_test() -> RemoteDevice {
    let mut software_features = BTreeMap::new();
    software_features.insert(
        SoftwareFeature::SmartLockHost,
        SoftwareFeatureState::Enabled,
    );
    software_features.insert(
        SoftwareFeature::InstantTetheringHost,
        SoftwareFeatureState::Supported,
    );
    RemoteDevice {
        user_email: "example@gmail.com".to_owned(),
        instance_id: instance_id_from_i64(0),
        name: "remote device".to_owned(),
        pii_free_name: "no-pii device".to_owned(),
        public_key: b"public key".to_vec(),
        persistent_symmetric_key: b"remote device psk".to_vec(),
        last_update_time_millis: 0,
        software_features,
        beacon_seeds: vec![BeaconSeed::new(
            b"beacon seed data".to_vec(),
            Time::UNIX_EPOCH + TimeDelta::from_millis(100),
            Time::UNIX_EPOCH + TimeDelta::from_millis(200),
        )],
        bluetooth_public_address: "01:23:45:67:89:AB".to_owned(),
    }
}

/// `multidevice::CreateRemoteDeviceListForTest`.
fn create_remote_device_list_for_test(num_to_create: usize) -> RemoteDeviceList {
    (0..num_to_create)
        .map(|i| {
            let mut device = create_remote_device_for_test();
            device.instance_id = instance_id_from_i64(i as i64);
            device.public_key = format!("publicKey{i}").into_bytes();
            device
        })
        .collect()
}

/// `multidevice::CreateRemoteDeviceRefListForTest`: the same devices, as
/// references.
fn create_remote_device_ref_list_for_test(num_to_create: usize) -> RemoteDeviceRefList {
    create_remote_device_list_for_test(num_to_create)
        .into_iter()
        .map(|device| RemoteDeviceRef::new(Arc::new(device)))
        .collect()
}

/// `GetRemoteDeviceFromRef`: the mojom device of a reference, if it has one.
fn mojom_device_from_ref(remote_device_ref: Option<&RemoteDeviceRef>) -> Option<MojomRemoteDevice> {
    remote_device_ref.and_then(|device| remote_device_to_mojom(device.get_remote_device()))
}

/// `TestMultiDeviceSetupClientObserver`.
#[derive(Default)]
struct TestObserver {
    host_status_updates: RefCell<Vec<HostStatusWithDevice>>,
    feature_state_updates: RefCell<Vec<FeatureStatesMap>>,
}

impl MultiDeviceSetupClientObserver for TestObserver {
    fn on_host_status_changed(&self, host_device_with_status: &HostStatusWithDevice) {
        self.host_status_updates
            .borrow_mut()
            .push(host_device_with_status.clone());
    }

    fn on_feature_states_changed(&self, feature_states_map: &FeatureStatesMap) {
        self.feature_state_updates
            .borrow_mut()
            .push(feature_states_map.clone());
    }
}

type HostStatusCallback = Box<dyn FnOnce(HostStatus, Option<MojomRemoteDevice>)>;
type FeatureStatesCallback = Box<dyn FnOnce(BTreeMap<Feature, FeatureState>)>;
type EligibleHostsCallback = Box<dyn FnOnce(Vec<MojomRemoteDevice>)>;
type BoolCallback = Box<dyn FnOnce(bool)>;

/// The arguments of one `SetFeatureEnabledState` call, with its callback.
type SetFeatureEnabledArgs = (Feature, bool, Option<String>, BoolCallback);

/// `FakeMultiDeviceSetup`, the service that the client talks to. It records
/// each call, and the test answers the recorded callbacks.
#[derive(Default)]
struct FakeMultiDeviceSetup {
    host_status_observers: RefCell<Vec<Remote<dyn HostStatusObserver>>>,
    feature_state_observers: RefCell<Vec<Remote<dyn FeatureStateObserver>>>,
    get_host_args: RefCell<Vec<HostStatusCallback>>,
    get_feature_states_args: RefCell<Vec<FeatureStatesCallback>>,
    get_eligible_hosts_args: RefCell<Vec<EligibleHostsCallback>>,
    set_host_args: RefCell<Vec<(String, String, BoolCallback)>>,
    set_feature_enabled_args: RefCell<Vec<SetFeatureEnabledArgs>>,
    retry_set_host_now_args: RefCell<Vec<BoolCallback>>,
    triggered_debug_events: RefCell<Vec<(EventTypeForDebugging, BoolCallback)>>,
    num_remove_host_calls: Cell<usize>,
    set_qs_phone_instance_id_args: RefCell<Vec<String>>,
}

impl MultiDeviceSetup for FakeMultiDeviceSetup {
    fn set_account_status_change_delegate(
        &self,
        _delegate: PendingRemote<dyn AccountStatusChangeDelegate>,
    ) {
    }

    fn add_host_status_observer(&self, observer: PendingRemote<dyn HostStatusObserver>) {
        self.host_status_observers
            .borrow_mut()
            .push(observer.bind());
    }

    fn add_feature_state_observer(&self, observer: PendingRemote<dyn FeatureStateObserver>) {
        self.feature_state_observers
            .borrow_mut()
            .push(observer.bind());
    }

    fn get_eligible_host_devices(&self, callback: EligibleHostsCallback) {
        self.get_eligible_hosts_args.borrow_mut().push(callback);
    }

    fn get_eligible_active_host_devices(&self, _callback: Box<dyn FnOnce(Vec<HostDevice>)>) {}

    fn set_host_device(
        &self,
        instance_id_or_legacy_device_id: String,
        auth_token: String,
        callback: BoolCallback,
    ) {
        self.set_host_args.borrow_mut().push((
            instance_id_or_legacy_device_id,
            auth_token,
            callback,
        ));
    }

    fn remove_host_device(&self) {
        self.num_remove_host_calls
            .set(self.num_remove_host_calls.get() + 1);
    }

    fn get_host_status(&self, callback: HostStatusCallback) {
        self.get_host_args.borrow_mut().push(callback);
    }

    fn set_feature_enabled_state(
        &self,
        feature: Feature,
        enabled: bool,
        auth_token: Option<String>,
        callback: BoolCallback,
    ) {
        self.set_feature_enabled_args
            .borrow_mut()
            .push((feature, enabled, auth_token, callback));
    }

    fn get_feature_states(&self, callback: FeatureStatesCallback) {
        self.get_feature_states_args.borrow_mut().push(callback);
    }

    fn retry_set_host_now(&self, callback: BoolCallback) {
        self.retry_set_host_now_args.borrow_mut().push(callback);
    }

    fn trigger_event_for_debugging(&self, r#type: EventTypeForDebugging, callback: BoolCallback) {
        self.triggered_debug_events
            .borrow_mut()
            .push((r#type, callback));
    }

    fn set_quick_start_phone_instance_id(&self, qs_phone_instance_id: String) {
        self.set_qs_phone_instance_id_args
            .borrow_mut()
            .push(qs_phone_instance_id);
    }

    fn get_quick_start_phone_instance_id(&self, _callback: Box<dyn FnOnce(Option<String>)>) {}
}

impl FakeMultiDeviceSetup {
    /// `NotifyHostStatusChanged`: sends the status to each observer.
    fn notify_host_status_changed(
        &self,
        host_status: HostStatus,
        host_device: Option<MojomRemoteDevice>,
    ) {
        for observer in self.host_status_observers.borrow().iter() {
            let host_device = host_device.clone();
            observer.call(move |observer| {
                observer.on_host_status_changed(host_status, host_device);
            });
        }
    }

    /// `NotifyFeatureStateChanged`: sends the states to each observer.
    fn notify_feature_state_changed(&self, feature_states_map: BTreeMap<Feature, FeatureState>) {
        for observer in self.feature_state_observers.borrow().iter() {
            let map = feature_states_map.clone();
            observer.call(move |observer| observer.on_feature_states_changed(map));
        }
    }
}

/// The order of `RemoteDevice::operator<`.
fn device_order(a: &RemoteDevice, b: &RemoteDevice) -> std::cmp::Ordering {
    if a.is_less_than(b) {
        std::cmp::Ordering::Less
    } else if b.is_less_than(a) {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// The test fixture. It owns the fake service, the client and the queue.
struct Fixture {
    queue: TaskQueue,
    histograms: Histograms,
    fake: Rc<FakeMultiDeviceSetup>,
    // The receiver of the fake, bound when the client is made.
    receiver: Option<Receiver<dyn MultiDeviceSetup>>,
    client: Option<Box<dyn MultiDeviceSetupClient>>,
    test_observer: Option<Rc<TestObserver>>,
    test_remote_device_list: RemoteDeviceList,
    test_remote_device_ref_list: RemoteDeviceRefList,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            histograms: Histograms::default(),
            fake: Rc::new(FakeMultiDeviceSetup::default()),
            receiver: None,
            client: None,
            test_observer: None,
            test_remote_device_list: create_remote_device_list_for_test(NUM_TEST_DEVICES),
            test_remote_device_ref_list: create_remote_device_ref_list_for_test(NUM_TEST_DEVICES),
        }
    }

    /// Delivers the pending Mojo messages (`SendPendingMojoMessages`).
    fn send_pending_mojo_messages(&self) {
        self.queue.run_until_idle();
    }

    fn client(&self) -> &dyn MultiDeviceSetupClient {
        self.client.as_deref().expect("the client is initialized")
    }

    fn initialize_client(
        &mut self,
        host_status_with_device: HostStatusWithDevice,
        feature_states_map: FeatureStatesMap,
    ) {
        // The service end of the pipe is the fake. The client gets the other end.
        let (remote_setup, pending_receiver) = pipe::<dyn MultiDeviceSetup>(&self.queue);
        let target: Rc<dyn MultiDeviceSetup> = self.fake.clone();
        self.receiver = Some(pending_receiver.bind(target));
        let client = Factory::create(remote_setup, self.queue.clone(), self.histograms.clone());
        self.client = Some(client);
        self.send_pending_mojo_messages();

        // When the client is created, it requests the current host status and
        // feature states.
        let host_status_callback = self.fake.get_host_args.borrow_mut().remove(0);
        host_status_callback(
            host_status_with_device.0,
            mojom_device_from_ref(host_status_with_device.1.as_ref()),
        );
        let feature_states_callback = self.fake.get_feature_states_args.borrow_mut().remove(0);
        feature_states_callback(feature_states_map);
        self.send_pending_mojo_messages();

        let observer = Rc::new(TestObserver::default());
        let as_observer: Rc<dyn MultiDeviceSetupClientObserver> = observer.clone();
        self.client().add_observer(&as_observer);
        self.test_observer = Some(observer);
    }

    fn observer(&self) -> &TestObserver {
        self.test_observer
            .as_deref()
            .expect("the observer is added")
    }

    fn simulate_host_status_change(&self, host_status_with_device: &HostStatusWithDevice) {
        let initial_results_size = self.observer().host_status_updates.borrow().len();

        self.fake.notify_host_status_changed(
            host_status_with_device.0,
            mojom_device_from_ref(host_status_with_device.1.as_ref()),
        );
        self.send_pending_mojo_messages();

        let updates = self.observer().host_status_updates.borrow();
        assert_eq!(initial_results_size + 1, updates.len());
        assert_eq!(host_status_with_device.0, updates[initial_results_size].0);
        assert_eq!(host_status_with_device.1, updates[initial_results_size].1);
    }

    fn simulate_feature_states_change(&self, feature_states_map: &FeatureStatesMap) {
        let initial_results_size = self.observer().feature_state_updates.borrow().len();

        self.fake
            .notify_feature_state_changed(feature_states_map.clone());
        self.send_pending_mojo_messages();

        let updates = self.observer().feature_state_updates.borrow();
        assert_eq!(initial_results_size + 1, updates.len());
        assert_eq!(*feature_states_map, updates[initial_results_size]);
    }

    /// `VerifyRemoteDeviceRefListAndRemoteDeviceListAreEqual`. The cache stores
    /// devices in no fixed order, so both lists are sorted first.
    fn verify_remote_device_ref_list_and_remote_device_list_are_equal(
        remote_device_ref_list: &RemoteDeviceRefList,
        remote_device_list: &RemoteDeviceList,
    ) {
        let mut expected: Vec<&RemoteDevice> = remote_device_list.iter().collect();
        expected.sort_by(|a, b| device_order(a, b));
        let mut actual: Vec<&RemoteDevice> = remote_device_ref_list
            .iter()
            .map(RemoteDeviceRef::get_remote_device)
            .collect();
        actual.sort_by(|a, b| device_order(a, b));

        assert_eq!(expected.len(), actual.len());
        for (expected_device, actual_device) in expected.iter().zip(actual.iter()) {
            assert_eq!(expected_device.public_key, actual_device.public_key);
        }
    }

    fn call_get_eligible_host_devices(&self, expected_eligible_host_devices: &RemoteDeviceList) {
        let eligible_host_devices: Rc<RefCell<Option<RemoteDeviceRefList>>> =
            Rc::new(RefCell::new(None));
        let received = Rc::clone(&eligible_host_devices);
        self.client()
            .get_eligible_host_devices(Box::new(move |devices| {
                *received.borrow_mut() = Some(devices.clone());
            }));

        self.send_pending_mojo_messages();

        let callbacks = std::mem::take(&mut *self.fake.get_eligible_hosts_args.borrow_mut());
        assert_eq!(1, callbacks.len());
        let mojom_devices: Vec<MojomRemoteDevice> = expected_eligible_host_devices
            .iter()
            .filter_map(remote_device_to_mojom)
            .collect();
        for callback in callbacks {
            callback(mojom_devices.clone());
        }
        self.send_pending_mojo_messages();

        let result = eligible_host_devices
            .borrow()
            .clone()
            .expect("the callback ran");
        Self::verify_remote_device_ref_list_and_remote_device_list_are_equal(
            &result,
            expected_eligible_host_devices,
        );
    }

    fn call_set_host_device(
        &self,
        host_instance_id_or_legacy_device_id: &str,
        auth_token: &str,
        expect_success: bool,
    ) {
        let success: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let received = Rc::clone(&success);
        self.client().set_host_device(
            host_instance_id_or_legacy_device_id,
            auth_token,
            Box::new(move |result| received.set(Some(result))),
        );

        self.send_pending_mojo_messages();

        let mut callbacks = std::mem::take(&mut *self.fake.set_host_args.borrow_mut());
        assert_eq!(1, callbacks.len());
        let (id, token, callback) = callbacks.remove(0);
        assert_eq!(host_instance_id_or_legacy_device_id, id);
        assert_eq!(auth_token, token);
        callback(expect_success);
        self.send_pending_mojo_messages();

        assert_eq!(Some(expect_success), success.get());
    }

    fn call_remove_host_device(&self) {
        assert_eq!(0, self.fake.num_remove_host_calls.get());

        self.client().remove_host_device();
        self.send_pending_mojo_messages();

        assert_eq!(1, self.fake.num_remove_host_calls.get());
    }

    fn call_set_feature_enabled_state(
        &self,
        feature: Feature,
        enabled: bool,
        auth_token: Option<&str>,
        should_succeed: bool,
    ) {
        let num_before = self.fake.set_feature_enabled_args.borrow().len();

        let success: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let received = Rc::clone(&success);
        self.client().set_feature_enabled_state(
            feature,
            enabled,
            auth_token,
            Box::new(move |result| received.set(Some(result))),
        );
        self.send_pending_mojo_messages();

        let mut args = self.fake.set_feature_enabled_args.borrow_mut();
        assert_eq!(num_before + 1, args.len());
        let (recorded_feature, recorded_enabled, recorded_token, callback) =
            args.pop().expect("one call was recorded");
        drop(args);
        assert_eq!(feature, recorded_feature);
        assert_eq!(enabled, recorded_enabled);
        assert_eq!(auth_token.map(str::to_owned), recorded_token);
        callback(should_succeed);
        self.send_pending_mojo_messages();

        assert_eq!(Some(should_succeed), success.get());
    }

    fn call_retry_set_host_now(&self, expect_success: bool) {
        let success: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let received = Rc::clone(&success);
        self.client().retry_set_host_now(Box::new(move |result| {
            received.set(Some(result));
        }));
        self.send_pending_mojo_messages();

        let callbacks = std::mem::take(&mut *self.fake.retry_set_host_now_args.borrow_mut());
        assert_eq!(1, callbacks.len());
        for callback in callbacks {
            callback(expect_success);
        }
        self.send_pending_mojo_messages();

        assert_eq!(Some(expect_success), success.get());
    }

    fn call_trigger_event_for_debugging(
        &self,
        event_type: EventTypeForDebugging,
        expect_success: bool,
    ) {
        let success: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let received = Rc::clone(&success);
        self.client().trigger_event_for_debugging(
            event_type,
            Box::new(move |result| received.set(Some(result))),
        );
        self.send_pending_mojo_messages();

        let mut callbacks = std::mem::take(&mut *self.fake.triggered_debug_events.borrow_mut());
        assert_eq!(1, callbacks.len());
        let (recorded_type, callback) = callbacks.remove(0);
        assert_eq!(event_type, recorded_type);
        callback(expect_success);
        self.send_pending_mojo_messages();

        assert_eq!(Some(expect_success), success.get());
    }

    fn call_set_quick_start_phone_instance_id(&self, qs_phone_instance_id: &str) {
        assert!(self.fake.set_qs_phone_instance_id_args.borrow().is_empty());

        self.client()
            .set_quick_start_phone_instance_id(qs_phone_instance_id);
        self.send_pending_mojo_messages();

        let args = self.fake.set_qs_phone_instance_id_args.borrow();
        assert_eq!(1, args.len());
        assert_eq!(qs_phone_instance_id, args[0]);
    }

    fn histogram_total(&self) -> usize {
        self.histograms.total(MULTIDEVICE_BETTER_TOGETHER_METRIC)
    }
}

/// The feature states of the C++ test that are set to `kEnabledByUser`, and the
/// others that are not ready.
fn initial_feature_states_map() -> FeatureStatesMap {
    [
        (Feature::kBetterTogetherSuite, FeatureState::kEnabledByUser),
        (Feature::kInstantTethering, FeatureState::kEnabledByUser),
        (Feature::kMessages, FeatureState::kEnabledByUser),
        (Feature::kSmartLock, FeatureState::kEnabledByUser),
        (
            Feature::kPhoneHub,
            FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
        ),
        (
            Feature::kPhoneHubNotifications,
            FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
        ),
        (
            Feature::kPhoneHubTaskContinuation,
            FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
        ),
        (
            Feature::kWifiSync,
            FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
        ),
        (
            Feature::kEche,
            FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
        ),
        (
            Feature::kPhoneHubCameraRoll,
            FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
        ),
    ]
    .into_iter()
    .collect()
}

fn default_host_status_with_device() -> HostStatusWithDevice {
    (HostStatus::kNoEligibleHosts, None)
}

fn default_feature_states_map() -> FeatureStatesMap {
    generate_default_feature_states_map(FeatureState::kUnavailableNoVerifiedHost_ClientNotReady)
}

/// The client starts with the default host status and feature states.
fn initialize_default(fixture: &mut Fixture) {
    fixture.initialize_client(
        default_host_status_with_device(),
        default_feature_states_map(),
    );
}

#[test]
fn get_host_status() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    assert!(fixture.observer().host_status_updates.borrow().is_empty());

    let host_status_with_device: HostStatusWithDevice = (HostStatus::kNoEligibleHosts, None);
    fixture.simulate_host_status_change(&host_status_with_device);
    assert_eq!(host_status_with_device, *fixture.client().get_host_status());

    let host_status_with_device: HostStatusWithDevice = (
        HostStatus::kHostVerified,
        Some(fixture.test_remote_device_ref_list[0].clone()),
    );
    fixture.simulate_host_status_change(&host_status_with_device);
    assert_eq!(host_status_with_device, *fixture.client().get_host_status());
}

#[test]
fn test_get_eligible_host_devices() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    let devices = fixture.test_remote_device_list.clone();
    fixture.call_get_eligible_host_devices(&devices);
}

#[test]
fn test_set_host_device_success() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_set_host_device("hostId", "authToken", true);
}

#[test]
fn test_set_host_device_failure() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_set_host_device("hostId", "authToken", false);
}

#[test]
fn test_remove_host_device() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_remove_host_device();
}

#[test]
fn initialize_with_values() {
    let mut fixture = Fixture::new();
    assert_eq!(0, fixture.histogram_total());
    let initial_host_status_with_device: HostStatusWithDevice = (
        HostStatus::kHostVerified,
        Some(fixture.test_remote_device_ref_list[0].clone()),
    );
    let initial_feature_states = initial_feature_states_map();

    fixture.initialize_client(
        initial_host_status_with_device.clone(),
        initial_feature_states.clone(),
    );
    assert_eq!(
        initial_host_status_with_device,
        *fixture.client().get_host_status()
    );
    assert_eq!(
        initial_feature_states,
        *fixture.client().get_feature_states()
    );
    assert_eq!(1, fixture.histogram_total());
}

#[test]
fn set_feature_enabled_state() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_set_feature_enabled_state(
        Feature::kBetterTogetherSuite,
        true,
        Some("authToken1"),
        true,
    );
    fixture.call_set_feature_enabled_state(
        Feature::kBetterTogetherSuite,
        false,
        Some("authToken2"),
        false,
    );
    fixture.call_set_feature_enabled_state(
        Feature::kBetterTogetherSuite,
        false,
        Some("authToken3"),
        true,
    );
}

#[test]
fn get_feature_state() {
    let mut fixture = Fixture::new();
    assert_eq!(0, fixture.histogram_total());
    initialize_default(&mut fixture);
    assert_eq!(1, fixture.histogram_total());

    let update_feature_states_map = initial_feature_states_map();
    fixture.simulate_feature_states_change(&update_feature_states_map);

    let expected_feature_states_map = initial_feature_states_map();
    assert_eq!(
        expected_feature_states_map,
        *fixture.client().get_feature_states()
    );
    assert_eq!(2, fixture.histogram_total());
}

#[test]
fn test_retry_set_host_now_success() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_retry_set_host_now(true);
}

#[test]
fn test_retry_set_host_now_failure() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_retry_set_host_now(false);
}

#[test]
fn test_trigger_event_for_debugging_success() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture
        .call_trigger_event_for_debugging(EventTypeForDebugging::kNewUserPotentialHostExists, true);
}

#[test]
fn test_trigger_event_for_debugging_failure() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_trigger_event_for_debugging(
        EventTypeForDebugging::kNewUserPotentialHostExists,
        false,
    );
}

#[test]
fn test_set_quick_start_phone_instance_id() {
    let mut fixture = Fixture::new();
    initialize_default(&mut fixture);
    fixture.call_set_quick_start_phone_instance_id("phoneInstanceID1");
}
