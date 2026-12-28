// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `keep_alive_operation`, ported from `keep_alive_operation_unittest.cc`.
//! The fake connection factory is a recording one, as `FakeHostConnection::Factory`
//! is in the C++. The timers of the operation run on a task queue that is never run,
//! so they do not fire during the tests.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s9::tether::host_connection::{
    ConnectionPriority, Factory as HostConnectionFactory, HostConnection, HostConnectionBase,
    PayloadListener,
};
use chromeos_ash_s9::tether::message_wrapper::MessageWrapper;
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TestClock, TimeDelta};
use chromium_proto::chromeos::ash::components::tether::proto::tether::{
    DeviceStatus, KeepAliveTickle, KeepAliveTickleResponse, WifiStatus, WifiStatus_StatusCode,
};

use super::*;

/// A presence device of the tests. It is the host that the tests connect to.
#[derive(Clone, Debug, PartialEq)]
struct FakePresenceDevice {
    device_id: String,
    device_name: String,
}

impl PresenceDevice for FakePresenceDevice {
    fn device_id(&self) -> String {
        self.device_id.clone()
    }

    fn device_name(&self) -> String {
        self.device_name.clone()
    }
}

/// The tether host of the tests.
fn tether_host() -> TetherHost<FakePresenceDevice> {
    TetherHost::from_presence_device(FakePresenceDevice {
        device_id: "device-id".to_owned(),
        device_name: "device-name".to_owned(),
    })
}

/// `CreateDeviceStatusWithFakeFields`: "Google Fi", 75 percent, strength 4, and a
/// connected Wi-Fi network.
fn create_device_status_with_fake_fields() -> DeviceStatus {
    DeviceStatus {
        battery_percentage: Some(75),
        cell_provider: Some("Google Fi".to_owned()),
        connection_strength: Some(4),
        wifi_status: Some(WifiStatus {
            status_code: Some(WifiStatus_StatusCode::CONNECTED),
            ssid: Some("WifiSsid".to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `MockOperationObserver`: records the device status that it is given.
#[derive(Default)]
struct RecordingObserver {
    calls: RefCell<Vec<Option<DeviceStatus>>>,
}

impl KeepAliveObserver for RecordingObserver {
    fn on_operation_finished(&self, device_status: Option<DeviceStatus>) {
        self.calls.borrow_mut().push(device_status);
    }
}

/// The connection of the fake factory. It records the messages that are sent.
struct FakeConnection {
    base: HostConnectionBase,
    sent_messages: Rc<RefCell<Vec<MessageWrapper>>>,
}

impl HostConnection for FakeConnection {
    fn base(&self) -> &HostConnectionBase {
        &self.base
    }

    fn send_message(&self, message: MessageWrapper, _on_message_sent: Box<dyn FnOnce()>) {
        self.sent_messages.borrow_mut().push(message);
    }
}

/// `FakeHostConnection::Factory`: a connection attempt succeeds for each device
/// that was set up. The connection records what is sent to it.
#[derive(Default)]
struct FakeHostConnectionFactory {
    set_up_device_ids: RefCell<Vec<String>>,
    active_connections: RefCell<BTreeMap<String, Rc<RefCell<Vec<MessageWrapper>>>>>,
}

impl FakeHostConnectionFactory {
    /// `SetupConnectionAttempt`: the next attempt to `tether_host` succeeds.
    fn setup_connection_attempt(&self, tether_host: &TetherHost<FakePresenceDevice>) {
        self.set_up_device_ids
            .borrow_mut()
            .push(tether_host.get_device_id());
    }

    /// `GetActiveConnection(device_id)->sent_messages()`, as the raw messages.
    fn sent_raw_messages(&self, device_id: &str) -> Vec<String> {
        self.active_connections
            .borrow()
            .get(device_id)
            .map(|messages| {
                messages
                    .borrow()
                    .iter()
                    .map(MessageWrapper::to_raw_message)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The messages that were sent, as the wrapped messages.
    fn sent_messages(&self, device_id: &str) -> Vec<MessageWrapper> {
        self.active_connections
            .borrow()
            .get(device_id)
            .map(|messages| messages.borrow().clone())
            .unwrap_or_default()
    }
}

impl HostConnectionFactory<FakePresenceDevice> for FakeHostConnectionFactory {
    /// The scan is not used by the keep-alive operation, which connects to a known
    /// host. The tests do not run it.
    fn scan_for_tether_host_and_create_connection(
        &self,
        _device_id: &str,
        _connection_priority: ConnectionPriority,
        _payload_listener: Rc<dyn PayloadListener>,
        _on_disconnection: Box<dyn FnOnce()>,
        _on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
    ) {
    }

    fn create(
        &self,
        tether_host: &TetherHost<FakePresenceDevice>,
        _connection_priority: ConnectionPriority,
        payload_listener: Rc<dyn PayloadListener>,
        on_disconnection: Box<dyn FnOnce()>,
        on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
    ) {
        let device_id = tether_host.get_device_id();
        let set_up = {
            let mut set_up_device_ids = self.set_up_device_ids.borrow_mut();
            match set_up_device_ids.iter().position(|id| *id == device_id) {
                Some(index) => {
                    set_up_device_ids.remove(index);
                    true
                }
                None => false,
            }
        };
        if !set_up {
            return;
        }
        let sent_messages = Rc::new(RefCell::new(Vec::new()));
        self.active_connections
            .borrow_mut()
            .insert(device_id, sent_messages.clone());
        on_connection_created(Box::new(FakeConnection {
            base: HostConnectionBase::new(payload_listener, on_disconnection),
            sent_messages,
        }));
    }
}

/// The fixture of the tests: the operation, its factory, and the clock and the
/// histograms that it records to.
struct Fixture {
    factory: Rc<FakeHostConnectionFactory>,
    histograms: Histograms,
    clock: TestClock,
    observer: Rc<RecordingObserver>,
    operation: Rc<KeepAliveOperation<FakePresenceDevice>>,
    host: TetherHost<FakePresenceDevice>,
}

impl Fixture {
    fn new() -> Self {
        let factory = Rc::new(FakeHostConnectionFactory::default());
        let histograms = Histograms::default();
        let host = tether_host();
        let operation = KeepAliveOperation::new(
            host.clone(),
            factory.clone(),
            histograms.clone(),
            TaskQueue::default(),
        );
        let observer: Rc<RecordingObserver> = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn KeepAliveObserver> = observer.clone();
        operation.add_observer(&observer_dyn);
        let clock = TestClock::default();
        clock.set_now(Time::UNIX_EPOCH);
        operation.set_clock_for_test(Rc::new(clock.clone()));
        Self {
            factory,
            histograms,
            clock,
            observer,
            operation,
            host,
        }
    }

    fn device_id(&self) -> String {
        self.host.get_device_id()
    }
}

/// Tests that the KeepAliveTickle message is sent to the remote device once the
/// communication channel is connected and authenticated.
#[test]
fn keep_alive_tickle_sent_once_authenticated() {
    let fixture = Fixture::new();

    // Setup the connection.
    fixture.factory.setup_connection_attempt(&fixture.host);

    // Start the operation.
    fixture.operation.initialize();

    // Verify the KeepAliveTickle message is sent.
    let expected_payload = MessageWrapper::from(KeepAliveTickle::default()).to_raw_message();
    let sent = fixture.factory.sent_raw_messages(&fixture.device_id());
    assert_eq!(1, sent.len());
    assert_eq!(expected_payload, sent[0]);
}

/// Tests that observers are notified when the operation has completed, signified
/// by the OnMessageReceived handler being called.
#[test]
fn notifies_observers_on_response() {
    let fixture = Fixture::new();
    let test_status = create_device_status_with_fake_fields();

    // Setup the connection.
    fixture.factory.setup_connection_attempt(&fixture.host);

    // Start the operation.
    fixture.operation.initialize();

    let response = KeepAliveTickleResponse {
        device_status: Some(test_status.clone()),
        ..Default::default()
    };
    fixture
        .operation
        .on_message_received(MessageWrapper::from(response));

    // The observer is called with the status of the response.
    assert_eq!(*fixture.observer.calls.borrow(), vec![Some(test_status)]);
}

#[test]
fn records_response_duration() {
    // Advance the clock in order to verify a non-zero response duration is
    // recorded and verified (below).
    let keep_alive_tickle_response_time = TimeDelta::from_secs(3);

    // Setup the connection.
    let fixture = Fixture::new();
    fixture.factory.setup_connection_attempt(&fixture.host);

    // Initialize the operation.
    fixture.operation.initialize();

    fixture.clock.advance(keep_alive_tickle_response_time);

    fixture
        .operation
        .on_message_received(MessageWrapper::from(KeepAliveTickleResponse::default()));

    // The observer is called once, and the duration is recorded once.
    assert_eq!(1, fixture.observer.calls.borrow().len());
    assert_eq!(
        1,
        fixture.histograms.count(
            KEEP_ALIVE_TICKLE_RESPONSE_DURATION_HISTOGRAM,
            keep_alive_tickle_response_time.in_millis()
        )
    );
    // The messages that were sent are kept by the fake connection.
    assert_eq!(1, fixture.factory.sent_messages(&fixture.device_id()).len());
}
