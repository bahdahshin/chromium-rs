// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pending_ble_initiator_connection_request`, ported from
//! `pending_ble_initiator_connection_request_unittest.cc`.

use std::rc::Rc;

use chromeos_ash_s43::ble_initiator_failure_type::BleInitiatorFailureType;
use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::pending_connection_request_delegate::{
    FailedConnectionReason, PendingConnectionRequestDelegate,
};
use chromium_base::task::TaskQueue;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

use crate::pending_ble_connection_request_base::BluetoothAdapter;
use crate::pending_ble_initiator_connection_request::Factory;
use crate::pending_connection_request::PendingConnectionRequest;
use crate::pending_connection_test_support::{
    FakeBluetoothAdapter, FakeClientConnection, FakePendingConnectionRequestDelegate,
};

const TEST_FEATURE: &str = "testFeature";

struct Fixture {
    queue: TaskQueue,
    fake_client_connection: FakeClientConnection,
    fake_delegate: Rc<FakePendingConnectionRequestDelegate>,
    _delegate: Rc<dyn PendingConnectionRequestDelegate>,
    _adapter: Rc<FakeBluetoothAdapter>,
    request: Box<dyn PendingConnectionRequest<BleInitiatorFailureType>>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let (fake_client_connection, parameters) = FakeClientConnection::new(&queue, TEST_FEATURE);
        let fake_delegate = Rc::new(FakePendingConnectionRequestDelegate::default());
        let delegate: Rc<dyn PendingConnectionRequestDelegate> = fake_delegate.clone();
        let adapter = Rc::new(FakeBluetoothAdapter::default());
        let adapter_as_trait: Rc<dyn BluetoothAdapter> = adapter.clone();
        let request = Factory::create(
            parameters,
            ConnectionPriority::Low,
            Rc::downgrade(&delegate),
            adapter_as_trait,
        );
        Self {
            queue,
            fake_client_connection,
            fake_delegate,
            _delegate: delegate,
            _adapter: adapter,
            request,
        }
    }

    fn handle_connection_failure(&mut self, failure_type: BleInitiatorFailureType) {
        self.request.handle_connection_failure(failure_type);
    }

    fn failed_connection_reason(&self) -> Option<FailedConnectionReason> {
        self.queue.run_until_idle();
        self.fake_delegate
            .failed_connection_reason_for_id(&self.request.get_request_id())
    }

    fn connection_attempt_failure_reason(&self) -> Option<ConnectionAttemptFailureReason> {
        self.fake_client_connection.failure_reason()
    }
}

#[test]
fn handle_authentication_error() {
    let mut fixture = Fixture::new();
    fixture.handle_connection_failure(BleInitiatorFailureType::AuthenticationError);
    assert_eq!(
        Some(FailedConnectionReason::RequestFailed),
        fixture.failed_connection_reason()
    );
    assert_eq!(
        Some(ConnectionAttemptFailureReason::AUTHENTICATION_ERROR),
        fixture.connection_attempt_failure_reason()
    );
}

#[test]
fn handle_could_not_generate_advertisement() {
    let mut fixture = Fixture::new();
    fixture.handle_connection_failure(BleInitiatorFailureType::CouldNotGenerateAdvertisement);
    assert_eq!(
        Some(FailedConnectionReason::RequestFailed),
        fixture.failed_connection_reason()
    );
    assert_eq!(
        Some(ConnectionAttemptFailureReason::COULD_NOT_GENERATE_ADVERTISEMENT),
        fixture.connection_attempt_failure_reason()
    );
}

#[test]
fn handle_gatt_errors() {
    let mut fixture = Fixture::new();
    // Fail 5 times; no fatal error should occur.
    for _ in 0..5 {
        fixture.handle_connection_failure(BleInitiatorFailureType::GattConnectionError);
        assert_eq!(None, fixture.failed_connection_reason());
        assert_eq!(None, fixture.connection_attempt_failure_reason());
    }
    // Fail a 6th time; this should be a fatal error.
    fixture.handle_connection_failure(BleInitiatorFailureType::GattConnectionError);
    assert_eq!(
        Some(FailedConnectionReason::RequestFailed),
        fixture.failed_connection_reason()
    );
    assert_eq!(
        Some(ConnectionAttemptFailureReason::GATT_CONNECTION_ERROR),
        fixture.connection_attempt_failure_reason()
    );
}

#[test]
fn handle_timeouts() {
    let mut fixture = Fixture::new();
    // Fail 2 times; no fatal error should occur.
    for _ in 0..2 {
        fixture.handle_connection_failure(BleInitiatorFailureType::TimeoutContactingRemoteDevice);
        assert_eq!(None, fixture.failed_connection_reason());
        assert_eq!(None, fixture.connection_attempt_failure_reason());
    }
    // Fail a 3rd time; this should be a fatal error.
    fixture.handle_connection_failure(BleInitiatorFailureType::TimeoutContactingRemoteDevice);
    assert_eq!(
        Some(FailedConnectionReason::RequestFailed),
        fixture.failed_connection_reason()
    );
    assert_eq!(
        Some(ConnectionAttemptFailureReason::TIMEOUT_FINDING_DEVICE),
        fixture.connection_attempt_failure_reason()
    );
}

#[test]
fn non_failing_errors() {
    let mut fixture = Fixture::new();
    // Fail 5 times due to GATT errors; no fatal error should occur.
    for _ in 0..5 {
        fixture.handle_connection_failure(BleInitiatorFailureType::GattConnectionError);
        assert_eq!(None, fixture.failed_connection_reason());
        assert_eq!(None, fixture.connection_attempt_failure_reason());
    }
    // Fail 2 times due to timeouts; no fatal error should occur.
    for _ in 0..2 {
        fixture.handle_connection_failure(BleInitiatorFailureType::TimeoutContactingRemoteDevice);
        assert_eq!(None, fixture.failed_connection_reason());
        assert_eq!(None, fixture.connection_attempt_failure_reason());
    }
    // Fail due to being interrupted by a higher-priority attempt; no fatal error
    // should occur.
    fixture.handle_connection_failure(
        BleInitiatorFailureType::InterruptedByHigherPriorityConnectionAttempt,
    );
    assert_eq!(None, fixture.failed_connection_reason());
    assert_eq!(None, fixture.connection_attempt_failure_reason());
}
