// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_synchronizer_unittest.cc`.
//!
//! The fixture's fakes stand in for the adapter, the advertisement, the
//! discovery session, the timer and the clock. The fake adapter creates the
//! discovery session on success, as the adapter layer of the C++ does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TestClock, TimeDelta};
use device_bluetooth_1::advertisement::BluetoothAdvertisement as PlatformAdvertisement;

use super::ble_synchronizer::*;

const ID1: &str = "id1";
const ID2: &str = "id2";
const ID3: &str = "id3";

const TIME_BETWEEN_EACH_COMMAND_MS: i64 = 200;

/// `RegisterAdvertisementArgs`: the adapter's call to `RegisterAdvertisement`.
struct RegisterAdvertisementArgs {
    service_uuids: Vec<String>,
    callback: Box<dyn FnOnce(Advertisement)>,
    error_callback: Box<dyn FnOnce(AdvertisementErrorCode)>,
}

/// `UnregisterAdvertisementArgs`: the call to `Unregister` of an advertisement.
struct UnregisterAdvertisementArgs {
    callback: Box<dyn FnOnce()>,
    error_callback: Box<dyn FnOnce(AdvertisementErrorCode)>,
}

/// `StartDiscoverySessionArgs`: the adapter's call to start a discovery session.
struct StartDiscoverySessionArgs {
    callback: Box<dyn FnOnce(DiscoverySessionHandle)>,
    error_callback: Box<dyn FnOnce()>,
}

/// `StopDiscoverySessionArgs`: the call to `Stop` of a discovery session.
struct StopDiscoverySessionArgs {
    callback: Box<dyn FnOnce()>,
    error_callback: Box<dyn FnOnce()>,
}

/// The calls that the fakes recorded, in order.
#[derive(Default)]
struct Lists {
    register: RefCell<Vec<Option<RegisterAdvertisementArgs>>>,
    unregister: RefCell<Vec<Option<UnregisterAdvertisementArgs>>>,
    start: RefCell<Vec<Option<StartDiscoverySessionArgs>>>,
    stop: RefCell<Vec<Option<StopDiscoverySessionArgs>>>,
}

/// `MockBluetoothAdapterWithAdvertisements`.
struct FakeAdapter {
    lists: Rc<Lists>,
}

impl BluetoothAdapter for FakeAdapter {
    fn register_advertisement(
        &self,
        advertisement_data: AdvertisementData,
        callback: Box<dyn FnOnce(Advertisement)>,
        error_callback: Box<dyn FnOnce(AdvertisementErrorCode)>,
    ) {
        self.lists
            .register
            .borrow_mut()
            .push(Some(RegisterAdvertisementArgs {
                service_uuids: advertisement_data.service_uuids,
                callback,
                error_callback,
            }));
    }

    fn start_discovery_session_with_filter(
        &self,
        discovery_filter: BluetoothDiscoveryFilter,
        client_name: &str,
        callback: Box<dyn FnOnce(DiscoverySessionHandle)>,
        error_callback: Box<dyn FnOnce()>,
    ) {
        assert_eq!(discovery_filter.get_transport(), BluetoothTransport::Le);
        assert_eq!(client_name, "Secure Channel");
        self.lists
            .start
            .borrow_mut()
            .push(Some(StartDiscoverySessionArgs {
                callback,
                error_callback,
            }));
    }
}

/// `FakeBluetoothAdvertisement`: its `Unregister` records the callbacks.
struct FakeAdvertisement {
    lists: Rc<Lists>,
}

impl PlatformAdvertisement for FakeAdvertisement {
    type ErrorCode = AdvertisementErrorCode;

    fn unregister(
        &self,
        on_success: Box<dyn FnOnce()>,
        on_error: Box<dyn FnOnce(AdvertisementErrorCode)>,
    ) {
        self.lists
            .unregister
            .borrow_mut()
            .push(Some(UnregisterAdvertisementArgs {
                callback: on_success,
                error_callback: on_error,
            }));
    }
}

/// `device::MockBluetoothAdvertisement`, the advertisement that a successful
/// registration returns.
struct MockAdvertisement;

impl PlatformAdvertisement for MockAdvertisement {
    type ErrorCode = AdvertisementErrorCode;

    fn unregister(
        &self,
        _on_success: Box<dyn FnOnce()>,
        _on_error: Box<dyn FnOnce(AdvertisementErrorCode)>,
    ) {
    }
}

/// The discovery session of the fakes. Its `Stop` records the callbacks.
struct FakeDiscoverySession {
    lists: Rc<Lists>,
}

impl BluetoothDiscoverySession for FakeDiscoverySession {
    fn stop(&self, callback: Box<dyn FnOnce()>, error_callback: Box<dyn FnOnce()>) {
        self.lists
            .stop
            .borrow_mut()
            .push(Some(StopDiscoverySessionArgs {
                callback,
                error_callback,
            }));
    }
}

/// `FakeOneShotTimer`, the `MockOneShotTimer` of the C++ test: it runs its
/// callback only when the test fires it.
#[derive(Default)]
struct FakeTimer {
    callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl FakeTimer {
    /// `Fire()`.
    fn fire(&self) {
        let callback = self.callback.take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

impl OneShotTimer for FakeTimer {
    fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>) {
        assert_eq!(delay, TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS));
        let previous = self.callback.replace(Some(callback));
        drop(previous);
    }

    fn is_running(&self) -> bool {
        self.callback.borrow().is_some()
    }
}

/// What the fixture's callbacks observed.
#[derive(Default)]
struct Observed {
    num_register_success: Cell<i32>,
    num_register_error: Cell<i32>,
    num_unregister_success: Cell<i32>,
    num_unregister_error: Cell<i32>,
    num_start_success: Cell<i32>,
    num_start_error: Cell<i32>,
    num_stop_success: Cell<i32>,
    num_stop_error: Cell<i32>,
    /// `discovery_session_`.
    discovery_session: RefCell<Option<DiscoverySessionHandle>>,
}

fn increment(counter: &Cell<i32>) {
    counter.set(counter.get() + 1);
}

/// `CreateUUIDList`: a list with one element.
fn create_uuid_list(id: &str) -> Vec<String> {
    vec![id.to_owned()]
}

/// `GenerateAdvertisementData`.
fn generate_advertisement_data(id: &str) -> AdvertisementData {
    AdvertisementData {
        advertisement_type: AdvertisementType::Peripheral,
        service_uuids: create_uuid_list(id),
    }
}

/// A weak pointer to a session that no longer exists, the null `WeakPtr` of
/// the C++ test.
fn null_discovery_session() -> Weak<dyn BluetoothDiscoverySession> {
    let session: DiscoverySessionHandle = Rc::new(FakeDiscoverySession {
        lists: Rc::new(Lists::default()),
    });
    Rc::downgrade(&session)
}

fn take_entry<T>(list: &RefCell<Vec<Option<T>>>, index: usize) -> T {
    list.borrow_mut()[index]
        .take()
        .expect("the callback must be set and invoked once")
}

fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
    assert_eq!(histograms.total(name), count);
    assert_eq!(histograms.count(name, sample), count);
}

/// `SecureChannelBleSynchronizerTest`.
struct Fixture {
    observed: Rc<Observed>,
    lists: Rc<Lists>,
    fake_advertisement: Advertisement,
    mock_timer: Rc<FakeTimer>,
    test_clock: TestClock,
    test_task_runner: TaskQueue,
    histograms: Histograms,
    synchronizer: BleSynchronizer,
}

impl Fixture {
    fn new() -> Self {
        let observed = Rc::new(Observed::default());
        let lists = Rc::new(Lists::default());
        let fake_advertisement: Advertisement = Rc::new(FakeAdvertisement {
            lists: lists.clone(),
        });
        let mock_adapter: Rc<dyn BluetoothAdapter> = Rc::new(FakeAdapter {
            lists: lists.clone(),
        });
        let mock_timer = Rc::new(FakeTimer::default());

        let test_clock = TestClock::default();
        test_clock.advance(TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS));
        let test_task_runner = TaskQueue::default();
        let histograms = Histograms::default();

        let synchronizer = Factory::create(
            mock_adapter,
            test_task_runner.clone(),
            Rc::new(test_clock.clone()),
            histograms.clone(),
        );
        synchronizer.set_test_doubles(
            mock_timer.clone(),
            Rc::new(test_clock.clone()),
            test_task_runner.clone(),
        );

        Self {
            observed,
            lists,
            fake_advertisement,
            mock_timer,
            test_clock,
            test_task_runner,
            histograms,
            synchronizer,
        }
    }

    fn register_advertisement(&self, id: &str) {
        let observed = self.observed.clone();
        let observed_error = self.observed.clone();
        self.synchronizer.register_advertisement(
            generate_advertisement_data(id),
            Box::new(move |_advertisement| increment(&observed.num_register_success)),
            Box::new(move |_error_code| increment(&observed_error.num_register_error)),
        );
    }

    fn invoke_register_callback(
        &self,
        success: bool,
        expected_id: &str,
        reg_arg_index: usize,
        _expected_registration_result_count: usize,
    ) {
        assert!(self.lists.register.borrow().len() > reg_arg_index);
        {
            let list = self.lists.register.borrow();
            let args = list[reg_arg_index]
                .as_ref()
                .expect("the registration must be pending");
            assert_eq!(create_uuid_list(expected_id), args.service_uuids);
        }

        let args = take_entry(&self.lists.register, reg_arg_index);
        if success {
            let advertisement: Advertisement = Rc::new(MockAdvertisement);
            (args.callback)(advertisement);
        } else {
            (args.error_callback)(AdvertisementErrorCode::InvalidAdvertisementErrorCode);
        }

        // Taking the entry makes sure that this callback is never invoked twice.
        self.test_task_runner.run_until_idle();
    }

    fn unregister_advertisement(&self) {
        let observed = self.observed.clone();
        let observed_error = self.observed.clone();
        self.synchronizer.unregister_advertisement(
            self.fake_advertisement.clone(),
            Box::new(move || increment(&observed.num_unregister_success)),
            Box::new(move |_error_code| increment(&observed_error.num_unregister_error)),
        );
    }

    /// If `success` is false, the error code is INVALID_ADVERTISEMENT_ERROR_CODE
    /// unless `error_code` is given. If `success` is true, `error_code` is
    /// ignored.
    fn invoke_unregister_callback(
        &self,
        success: bool,
        unreg_arg_index: usize,
        _expected_unregistration_result_count: usize,
        error_code: AdvertisementErrorCode,
    ) {
        assert!(self.lists.unregister.borrow().len() > unreg_arg_index);

        let args = take_entry(&self.lists.unregister, unreg_arg_index);
        if success {
            (args.callback)();
        } else {
            (args.error_callback)(error_code);
        }

        self.test_task_runner.run_until_idle();
    }

    fn start_discovery_session(&self) {
        let observed = self.observed.clone();
        let observed_error = self.observed.clone();
        self.synchronizer.start_discovery_session(
            Box::new(move |discovery_session| {
                *observed.discovery_session.borrow_mut() = Some(discovery_session);
                increment(&observed.num_start_success);
            }),
            Box::new(move || increment(&observed_error.num_start_error)),
        );
    }

    fn invoke_start_discovery_callback(
        &self,
        success: bool,
        start_arg_index: usize,
        expected_start_discovery_result_count: usize,
    ) {
        assert!(self.lists.start.borrow().len() > start_arg_index);

        let args = take_entry(&self.lists.start, start_arg_index);
        if success {
            // The adapter layer creates the session on success.
            let session: DiscoverySessionHandle = Rc::new(FakeDiscoverySession {
                lists: self.lists.clone(),
            });
            (args.callback)(session);
        } else {
            (args.error_callback)();
        }

        expect_unique_sample(
            &self.histograms,
            "InstantTethering.BluetoothDiscoverySessionStarted",
            i64::from(success),
            expected_start_discovery_result_count,
        );

        self.test_task_runner.run_until_idle();
    }

    fn stop_discovery_session(&self, discovery_session: Weak<dyn BluetoothDiscoverySession>) {
        let observed = self.observed.clone();
        let observed_error = self.observed.clone();
        self.synchronizer.stop_discovery_session(
            discovery_session,
            Box::new(move || {
                // discovery_session_.reset()
                let session = observed.discovery_session.take();
                drop(session);
                increment(&observed.num_stop_success);
            }),
            Box::new(move || increment(&observed_error.num_stop_error)),
        );
    }

    fn invoke_stop_discovery_callback(
        &self,
        stop_arg_index: usize,
        expected_stop_discovery_result_count: usize,
    ) {
        assert!(self.lists.stop.borrow().len() > stop_arg_index);

        let StopDiscoverySessionArgs {
            callback,
            error_callback,
        } = take_entry(&self.lists.stop, stop_arg_index);
        callback();
        // The C++ test never invokes the error callback; it is dropped here.
        drop(error_callback);

        expect_unique_sample(
            &self.histograms,
            "InstantTethering.BluetoothDiscoverySessionStopped",
            1,
            expected_stop_discovery_result_count,
        );

        self.test_task_runner.run_until_idle();
    }

    /// A weak pointer to the session that the synchronizer started.
    fn discovery_session_weak(&self) -> Weak<dyn BluetoothDiscoverySession> {
        let session = self.observed.discovery_session.borrow().clone();
        let session = session.expect("the discovery session must have started");
        Rc::downgrade(&session)
    }
}

#[test]
fn test_register_success() {
    let fixture = Fixture::new();
    fixture.register_advertisement(ID1);
    fixture.invoke_register_callback(true, ID1, 0, 1);
    assert_eq!(1, fixture.observed.num_register_success.get());
}

#[test]
fn test_register_error() {
    let fixture = Fixture::new();
    fixture.register_advertisement(ID1);
    fixture.invoke_register_callback(false, ID1, 0, 1);
    assert_eq!(1, fixture.observed.num_register_error.get());
}

#[test]
fn test_unregister_success() {
    let fixture = Fixture::new();
    fixture.unregister_advertisement();
    fixture.invoke_unregister_callback(
        true,
        0,
        1,
        AdvertisementErrorCode::InvalidAdvertisementErrorCode,
    );
    assert_eq!(1, fixture.observed.num_unregister_success.get());
}

#[test]
fn test_unregister_error() {
    let fixture = Fixture::new();
    fixture.unregister_advertisement();
    fixture.invoke_unregister_callback(
        false,
        0,
        1,
        AdvertisementErrorCode::InvalidAdvertisementErrorCode,
    );
    assert_eq!(1, fixture.observed.num_unregister_error.get());
}

#[test]
fn test_unregister_error_advertisement_does_not_exist() {
    let fixture = Fixture::new();
    fixture.unregister_advertisement();
    fixture.invoke_unregister_callback(
        false,
        0,
        1,
        AdvertisementErrorCode::AdvertisementDoesNotExist,
    );
    assert_eq!(1, fixture.observed.num_unregister_success.get());
    assert_eq!(0, fixture.observed.num_unregister_error.get());
}

#[test]
fn test_start_success() {
    let fixture = Fixture::new();
    fixture.start_discovery_session();
    fixture.invoke_start_discovery_callback(true, 0, 1);
    assert_eq!(1, fixture.observed.num_start_success.get());
}

#[test]
fn test_start_error() {
    let fixture = Fixture::new();
    fixture.start_discovery_session();
    fixture.invoke_start_discovery_callback(false, 0, 1);
    assert_eq!(1, fixture.observed.num_start_error.get());
}

#[test]
fn test_stop_success() {
    let fixture = Fixture::new();
    fixture.start_discovery_session();
    fixture.invoke_start_discovery_callback(true, 0, 1);
    assert_eq!(1, fixture.observed.num_start_success.get());

    fixture.stop_discovery_session(fixture.discovery_session_weak());

    // Advance the clock and fire the timer. This should result in the next
    // command being executed.
    fixture
        .test_clock
        .advance(TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS));
    fixture.mock_timer.fire();

    fixture.invoke_stop_discovery_callback(0, 1);
    assert_eq!(1, fixture.observed.num_stop_success.get());
}

#[test]
fn test_stop_deleted_discovery_session() {
    let fixture = Fixture::new();
    // Simulate an invalidated WeakPtr being processed.
    fixture.stop_discovery_session(null_discovery_session());
    fixture.register_advertisement(ID1);

    // Stop() should not have been called.
    assert!(fixture.lists.stop.borrow().is_empty());

    // The RegisterAdvertisement() command should be sent without the need for
    // a delay, since the previous command was not actually sent.
    fixture.invoke_register_callback(true, ID1, 0, 1);
    assert_eq!(1, fixture.observed.num_register_success.get());
}

#[test]
fn test_throttling() {
    let fixture = Fixture::new();
    fixture.register_advertisement(ID1);
    fixture.invoke_register_callback(true, ID1, 0, 1);
    assert_eq!(1, fixture.observed.num_register_success.get());

    // Advance to one millisecond before the limit.
    fixture
        .test_clock
        .advance(TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS - 1));
    fixture.unregister_advertisement();

    // Should still be empty since it should have been throttled, and the timer
    // should be running.
    assert!(fixture.lists.unregister.borrow().is_empty());
    assert!(fixture.mock_timer.is_running());

    // Advance the clock and fire the timer. This should result in the next
    // command being executed.
    fixture
        .test_clock
        .advance(TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS));
    fixture.mock_timer.fire();

    fixture.invoke_unregister_callback(
        true,
        0,
        1,
        AdvertisementErrorCode::InvalidAdvertisementErrorCode,
    );
    assert_eq!(1, fixture.observed.num_unregister_success.get());

    // Now, register 2 advertisements at the same time.
    fixture.register_advertisement(ID2);
    fixture.register_advertisement(ID3);

    // Should still only have the original register command.
    assert_eq!(1, fixture.lists.register.borrow().len());

    // Advance the clock and fire the timer. This should result in the next
    // command being executed.
    fixture
        .test_clock
        .advance(TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS));
    fixture.mock_timer.fire();

    assert_eq!(2, fixture.lists.register.borrow().len());
    fixture.invoke_register_callback(false, ID2, 1, 1);
    assert_eq!(1, fixture.observed.num_register_error.get());

    // Advance the clock and fire the timer. This should result in the next
    // command being executed.
    fixture
        .test_clock
        .advance(TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS));
    fixture.mock_timer.fire();

    assert_eq!(3, fixture.lists.register.borrow().len());
    fixture.invoke_register_callback(true, ID3, 2, 2);
    assert_eq!(2, fixture.observed.num_register_success.get());

    // Advance the clock before doing anything else. The next request should not
    // be throttled.
    assert!(!fixture.mock_timer.is_running());
    fixture
        .test_clock
        .advance(TimeDelta::from_millis(TIME_BETWEEN_EACH_COMMAND_MS));

    fixture.unregister_advertisement();
    fixture.invoke_unregister_callback(
        false,
        1,
        1,
        AdvertisementErrorCode::InvalidAdvertisementErrorCode,
    );
    assert_eq!(1, fixture.observed.num_unregister_error.get());
}

#[test]
fn test_bluetooth_advertisement_error_code_to_result() {
    assert_eq!(
        bluetooth_advertisement_error_code_to_result(AdvertisementErrorCode::UnsupportedPlatform),
        BluetoothAdvertisementResult::ErrorUnsupportedPlatform
    );
    assert_eq!(
        bluetooth_advertisement_error_code_to_result(
            AdvertisementErrorCode::InvalidAdvertisementInterval
        ),
        BluetoothAdvertisementResult::ErrorInvalidAdvertisementInterval
    );
    assert_eq!(
        bluetooth_advertisement_error_code_to_result(AdvertisementErrorCode::StartingAdvertisement),
        BluetoothAdvertisementResult::Unknown
    );
    assert_eq!(
        bluetooth_advertisement_error_code_to_result(AdvertisementErrorCode::AdapterPoweredOff),
        BluetoothAdvertisementResult::Unknown
    );
    assert_eq!(BluetoothAdvertisementResult::Max as i32, 9);
}
