// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pending_connection_request_base`, ported from
//! `pending_connection_request_base_unittest.cc`.

use std::rc::Rc;

use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::pending_connection_request_delegate::{
    FailedConnectionReason, PendingConnectionRequestDelegate,
};
use chromium_base::task::TaskQueue;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

use crate::pending_connection_request::{
    extract_client_connection_parameters as extract_parameters, PendingConnectionRequest,
};
use crate::pending_connection_request_base::PendingConnectionRequestBase;
use crate::pending_connection_test_support::{
    FakeClientConnection, FakePendingConnectionRequestDelegate,
};

const TEST_FEATURE: &str = "testFeature";
const TEST_FAILURE_REASON: ConnectionAttemptFailureReason =
    ConnectionAttemptFailureReason::TIMEOUT_FINDING_DEVICE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestFailureDetail {
    ReasonWhichCausesRequestToBecomeInactive,
    ReasonWhichDoesNotCauseRequestToBecomeInactive,
}

struct TestPendingConnectionRequest {
    base: PendingConnectionRequestBase,
}

impl PendingConnectionRequest<TestFailureDetail> for TestPendingConnectionRequest {
    fn base(&self) -> &PendingConnectionRequestBase {
        &self.base
    }

    fn handle_connection_failure(&mut self, failure_detail: TestFailureDetail) {
        match failure_detail {
            TestFailureDetail::ReasonWhichCausesRequestToBecomeInactive => {
                self.base
                    .stop_request_due_to_connection_failures(TEST_FAILURE_REASON);
            }
            TestFailureDetail::ReasonWhichDoesNotCauseRequestToBecomeInactive => {
                // Do nothing.
            }
        }
    }
}

struct Fixture {
    queue: TaskQueue,
    fake_client_connection: FakeClientConnection,
    fake_delegate: Rc<FakePendingConnectionRequestDelegate>,
    // The request holds the delegate weakly, so the fixture keeps it alive.
    _delegate: Rc<dyn PendingConnectionRequestDelegate>,
    request: Option<TestPendingConnectionRequest>,
    request_id: chromium_base::token::UnguessableToken,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let (fake_client_connection, parameters) = FakeClientConnection::new(&queue, TEST_FEATURE);
        let fake_delegate = Rc::new(FakePendingConnectionRequestDelegate::default());
        let delegate: Rc<dyn PendingConnectionRequestDelegate> = fake_delegate.clone();
        let base = PendingConnectionRequestBase::new(
            parameters,
            ConnectionPriority::Low,
            Rc::downgrade(&delegate),
        );
        let request_id = base.request_id();
        Self {
            queue,
            fake_client_connection,
            fake_delegate,
            _delegate: delegate,
            request: Some(TestPendingConnectionRequest { base }),
            request_id,
        }
    }

    fn handle_connection_failure(&mut self, detail: TestFailureDetail) {
        if let Some(request) = self.request.as_mut() {
            request.handle_connection_failure(detail);
        }
    }

    fn failed_connection_reason(&self) -> Option<FailedConnectionReason> {
        self.queue.run_until_idle();
        self.fake_delegate
            .failed_connection_reason_for_id(&self.request_id)
    }

    fn connection_attempt_failure_reason(&self) -> Option<ConnectionAttemptFailureReason> {
        self.fake_client_connection.failure_reason()
    }
}

#[test]
fn handle_connection_failure_which_causes_request_to_become_inactive() {
    let mut fixture = Fixture::new();
    fixture.handle_connection_failure(TestFailureDetail::ReasonWhichCausesRequestToBecomeInactive);
    assert_eq!(
        Some(FailedConnectionReason::RequestFailed),
        fixture.failed_connection_reason()
    );
    assert_eq!(
        Some(TEST_FAILURE_REASON),
        fixture.connection_attempt_failure_reason()
    );
}

#[test]
fn handle_connection_failure_which_does_not_cause_request_to_become_inactive() {
    let mut fixture = Fixture::new();
    // Repeat 5 connection failures, none of which should cause the request to
    // become inactive.
    for _ in 0..5 {
        fixture.handle_connection_failure(
            TestFailureDetail::ReasonWhichDoesNotCauseRequestToBecomeInactive,
        );
        assert_eq!(None, fixture.failed_connection_reason());
        assert_eq!(None, fixture.connection_attempt_failure_reason());
    }
}

#[test]
fn client_cancels_request() {
    let fixture = Fixture::new();
    fixture.fake_client_connection.cancel_client_request();
    assert_eq!(
        Some(FailedConnectionReason::RequestCanceledByClient),
        fixture.failed_connection_reason()
    );
}

#[test]
fn extract_client_connection_parameters_gives_the_parameters() {
    let mut fixture = Fixture::new();
    let request = fixture.request.take().expect("the request is still there");
    let request: Box<dyn PendingConnectionRequest<TestFailureDetail>> = Box::new(request);
    let extracted = extract_parameters(request);
    assert_eq!(
        Some(fixture.fake_client_connection.id()),
        extracted.map(|parameters| parameters.id())
    );
}
