// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pending_ble_connection_request_base`, ported from
//! `pending_ble_connection_request_base_unittest.cc`.

use std::rc::Rc;

use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::pending_connection_request_delegate::{
    FailedConnectionReason, PendingConnectionRequestDelegate,
};
use chromium_base::task::TaskQueue;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

use crate::pending_ble_connection_request_base::{
    BluetoothAdapter, PendingBleConnectionRequestBase,
};
use crate::pending_connection_request::PendingConnectionRequest;
use crate::pending_connection_request_base::PendingConnectionRequestBase;
use crate::pending_connection_test_support::{
    FakeBluetoothAdapter, FakeClientConnection, FakePendingConnectionRequestDelegate,
};

const TEST_FEATURE: &str = "testFeature";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestFailureDetail {
    TestFailureReason,
}

struct TestPendingBleConnectionRequestBase {
    ble: PendingBleConnectionRequestBase,
}

impl PendingConnectionRequest<TestFailureDetail> for TestPendingBleConnectionRequestBase {
    fn base(&self) -> &PendingConnectionRequestBase {
        self.ble.base()
    }

    fn handle_connection_failure(&mut self, failure_detail: TestFailureDetail) {
        // The C++ test class does nothing with a failure.
        match failure_detail {
            TestFailureDetail::TestFailureReason => {}
        }
    }
}

struct Fixture {
    queue: TaskQueue,
    fake_client_connection: FakeClientConnection,
    fake_delegate: Rc<FakePendingConnectionRequestDelegate>,
    _delegate: Rc<dyn PendingConnectionRequestDelegate>,
    adapter: Rc<FakeBluetoothAdapter>,
    request: TestPendingBleConnectionRequestBase,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let (fake_client_connection, parameters) = FakeClientConnection::new(&queue, TEST_FEATURE);
        let fake_delegate = Rc::new(FakePendingConnectionRequestDelegate::default());
        let delegate: Rc<dyn PendingConnectionRequestDelegate> = fake_delegate.clone();
        let adapter = Rc::new(FakeBluetoothAdapter::default());
        let adapter_as_trait: Rc<dyn BluetoothAdapter> = adapter.clone();
        let ble = PendingBleConnectionRequestBase::new(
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
            adapter,
            request: TestPendingBleConnectionRequestBase { ble },
        }
    }

    fn failed_connection_reason(&self) -> Option<FailedConnectionReason> {
        self.queue.run_until_idle();
        self.fake_delegate
            .failed_connection_reason_for_id(&self.request.base().request_id())
    }

    fn connection_attempt_failure_reason(&self) -> Option<ConnectionAttemptFailureReason> {
        self.fake_client_connection.failure_reason()
    }
}

#[test]
fn handle_adapter_powered_changed() {
    let fixture = Fixture::new();
    assert_eq!(1, fixture.adapter.observer_count());

    // Turning the adapter on should do nothing.
    fixture.adapter.set_powered(true);
    assert_eq!(None, fixture.failed_connection_reason());
    assert_eq!(None, fixture.connection_attempt_failure_reason());

    // Turning the adapter off should trigger a failure.
    fixture.adapter.set_powered(false);
    assert_eq!(
        Some(FailedConnectionReason::RequestFailed),
        fixture.failed_connection_reason()
    );
    assert_eq!(
        Some(ConnectionAttemptFailureReason::ADAPTER_DISABLED),
        fixture.connection_attempt_failure_reason()
    );
}

#[test]
fn handle_adapter_present_changed() {
    let fixture = Fixture::new();
    assert_eq!(1, fixture.adapter.observer_count());

    // The adapter appearing should do nothing.
    fixture.adapter.set_present(true);
    assert_eq!(None, fixture.failed_connection_reason());
    assert_eq!(None, fixture.connection_attempt_failure_reason());

    // The adapter disappearing should trigger a failure.
    fixture.adapter.set_present(false);
    assert_eq!(
        Some(FailedConnectionReason::RequestFailed),
        fixture.failed_connection_reason()
    );
    assert_eq!(
        Some(ConnectionAttemptFailureReason::ADAPTER_NOT_PRESENT),
        fixture.connection_attempt_failure_reason()
    );
}

/// The test class takes the failure type, and it has no effect on the request.
/// The C++ test never reports a failure, so this test checks that the request
/// is still waiting after the one failure type is handled.
#[test]
fn handle_connection_failure_does_nothing_for_the_test_class() {
    let mut fixture = Fixture::new();
    fixture
        .request
        .handle_connection_failure(TestFailureDetail::TestFailureReason);
    assert_eq!(None, fixture.failed_connection_reason());
    assert_eq!(None, fixture.connection_attempt_failure_reason());
}
