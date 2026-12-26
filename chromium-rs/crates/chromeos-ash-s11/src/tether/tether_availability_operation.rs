// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/tether_availability_operation.h`
//! and `.cc`.
//!
//! The operation sends a `TetherAvailabilityRequest` to a device, and turns the
//! response into a [`ScannedDeviceInfo`].
//!
//! Two differences from the C++ come from the types of the other crates:
//!
//! - `TetherHostResponseRecorder` borrows the preferences, so it cannot be held
//!   by an operation that runs in callbacks. The operation takes the
//!   [`TetherAvailabilityResponseRecorder`] trait instead, which the caller
//!   implements for a recorder that owns what it needs.
//! - The UMA histogram goes to the [`Histograms`] that the caller passes in.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s8::tether::connection_preserver::ConnectionPreserver;
use chromeos_ash_s9::tether::host_connection::{ConnectionPriority, Factory};
use chromeos_ash_s9::tether::message_wrapper::{MessageWrapper, WrappedProto};
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time};
use chromium_proto::chromeos::ash::components::tether::proto::tether::{
    MessageType, TetherAvailabilityRequest, TetherAvailabilityResponse,
    TetherAvailabilityResponse_ResponseCode,
};

use crate::default_clock::DefaultClock;
use crate::tether::message_transfer_operation::{MessageTransferHooks, MessageTransferOperation};
use crate::tether::scanned_device_info::ScannedDeviceInfo;

/// The histogram of the time that the device takes to answer.
const RESPONSE_DURATION_HISTOGRAM: &str =
    "InstantTethering.Performance.TetherAvailabilityResponseDuration";

/// The callback that receives the result of the operation.
pub type OnTetherAvailabilityOperationFinishedCallback = Box<dyn FnOnce(Option<ScannedDeviceInfo>)>;

/// The part of `TetherHostResponseRecorder` that the operation uses.
pub trait TetherAvailabilityResponseRecorder {
    /// `RecordSuccessfulTetherAvailabilityResponse()`.
    fn record_successful_tether_availability_response(&self, device_id: &str);
}

/// The state and the hooks of an availability operation.
struct AvailabilityHooks<P: PresenceDevice> {
    tether_host: TetherHost<P>,
    response_recorder: Rc<dyn TetherAvailabilityResponseRecorder>,
    connection_preserver: Rc<dyn ConnectionPreserver>,
    histograms: Histograms,
    clock: RefCell<Rc<dyn Clock>>,
    task_queue: RefCell<TaskQueue>,
    scanned_device_info_result: RefCell<Option<ScannedDeviceInfo>>,
    on_operation_finished: RefCell<Option<OnTetherAvailabilityOperationFinishedCallback>>,
    tether_availability_request_start_time: RefCell<Option<Time>>,
}

/// `ash::tether::TetherAvailabilityOperation`.
pub struct TetherAvailabilityOperation<P: PresenceDevice + 'static> {
    operation: Rc<MessageTransferOperation<P>>,
    hooks: Rc<AvailabilityHooks<P>>,
}

/// Whether the response says that tethering can be used, with a device status.
fn is_tethering_available_with_valid_device_status(response: &TetherAvailabilityResponse) -> bool {
    if response.device_status.is_none() {
        return false;
    }
    match response.response_code {
        Some(code) => {
            code == TetherAvailabilityResponse_ResponseCode::SETUP_NEEDED
                || code == TetherAvailabilityResponse_ResponseCode::TETHER_AVAILABLE
                || code == TetherAvailabilityResponse_ResponseCode::LAST_PROVISIONING_FAILED
        }
        None => false,
    }
}

/// Whether Google Play Services notifications are disabled on the device.
fn are_gms_core_notifications_disabled(response: &TetherAvailabilityResponse) -> bool {
    match response.response_code {
        Some(code) => {
            code == TetherAvailabilityResponse_ResponseCode::NOTIFICATIONS_DISABLED_LEGACY
                || code
                    == TetherAvailabilityResponse_ResponseCode::NOTIFICATIONS_DISABLED_WITH_NOTIFICATION_CHANNEL
        }
        None => false,
    }
}

impl<P: PresenceDevice + 'static> AvailabilityHooks<P> {
    /// `RecordTetherAvailabilityResponseDuration()`. The start time is cleared
    /// after it is recorded.
    fn record_tether_availability_response_duration(&self) {
        let start_time = self
            .tether_availability_request_start_time
            .borrow_mut()
            .take();
        let Some(start_time) = start_time else {
            // The C++ logs an error and returns.
            return;
        };
        let duration = self.clock.borrow().now() - start_time;
        self.histograms
            .record(RESPONSE_DURATION_HISTOGRAM, duration.in_millis());
    }
}

impl<P: PresenceDevice + 'static> MessageTransferHooks<P> for AvailabilityHooks<P> {
    fn message_type_for_connection(&self) -> MessageType {
        MessageType::TETHER_AVAILABILITY_REQUEST
    }

    /// `OnDeviceAuthenticated()`: sends the request.
    ///
    /// # Panics
    ///
    /// Panics if a request is already waiting for its response, as the C++ CHECK
    /// does.
    fn on_device_authenticated(&self, operation: &MessageTransferOperation<P>) {
        {
            let mut start_time = self.tether_availability_request_start_time.borrow_mut();
            assert!(
                start_time.is_none(),
                "a TetherAvailabilityRequest is already waiting for its response"
            );
            *start_time = Some(self.clock.borrow().now());
        }
        let request = TetherAvailabilityRequest::default();
        operation.send_message(MessageWrapper::from(request), Box::new(|| {}));
    }

    /// `OnMessageReceived()`: reads the response.
    fn on_message_received(
        &self,
        operation: &MessageTransferOperation<P>,
        message_wrapper: MessageWrapper,
    ) {
        if message_wrapper.message_type() != MessageType::TETHER_AVAILABILITY_RESPONSE {
            // Another type of message is ignored.
            return;
        }
        let WrappedProto::TetherAvailabilityResponse(response) = message_wrapper.proto() else {
            return;
        };
        let device_id = self.tether_host.get_device_id();
        let name = self.tether_host.get_name();

        let result = if are_gms_core_notifications_disabled(response) {
            // Google Play Services notifications are disabled. The device is
            // reported, but cannot be connected to.
            Some(ScannedDeviceInfo::new(
                &device_id, &name, None, false, false,
            ))
        } else if !is_tethering_available_with_valid_device_status(response) {
            // An invalid response, or one that says tethering is not available,
            // gives no result.
            None
        } else {
            let setup_required = response.response_code
                == Some(TetherAvailabilityResponse_ResponseCode::SETUP_NEEDED);
            self.response_recorder
                .record_successful_tether_availability_response(&device_id);
            // Only the connection to a device that can be a host is kept.
            self.connection_preserver
                .handle_successful_tether_availability_response(&device_id);
            Some(ScannedDeviceInfo::new(
                &device_id,
                &name,
                response.device_status.clone(),
                setup_required,
                true,
            ))
        };
        *self.scanned_device_info_result.borrow_mut() = result;

        self.record_tether_availability_response_duration();

        // The device is unregistered after the response. This is posted, so
        // the connection preserver can keep the connection first.
        self.post_stop_operation(operation);
    }

    /// `OnOperationFinished()`: runs the callback with the result.
    fn on_operation_finished(&self, _operation: &MessageTransferOperation<P>) {
        let callback = self.on_operation_finished.borrow_mut().take();
        let result = self.scanned_device_info_result.borrow().clone();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}

impl<P: PresenceDevice + 'static> AvailabilityHooks<P> {
    /// Posts `StopOperation()` on the task queue, through a weak reference.
    fn post_stop_operation(&self, operation: &MessageTransferOperation<P>) {
        let weak = operation.downgrade();
        self.task_queue.borrow().post(move || {
            if let Some(operation) = weak.upgrade() {
                operation.stop_operation();
            }
        });
    }
}

impl<P: PresenceDevice + 'static> TetherAvailabilityOperation<P> {
    /// The constructor. It does not register the device. Call `initialize()`
    /// for that.
    pub fn new(
        tether_host: TetherHost<P>,
        on_operation_finished: OnTetherAvailabilityOperationFinishedCallback,
        host_connection_factory: Rc<dyn Factory<P>>,
        response_recorder: Rc<dyn TetherAvailabilityResponseRecorder>,
        connection_preserver: Rc<dyn ConnectionPreserver>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Self {
        let hooks = Rc::new(AvailabilityHooks {
            tether_host: tether_host.clone(),
            response_recorder,
            connection_preserver,
            histograms,
            clock: RefCell::new(Rc::new(DefaultClock)),
            task_queue: RefCell::new(task_queue.clone()),
            scanned_device_info_result: RefCell::new(None),
            on_operation_finished: RefCell::new(Some(on_operation_finished)),
            tether_availability_request_start_time: RefCell::new(None),
        });
        let operation = MessageTransferOperation::new(
            tether_host,
            ConnectionPriority::Low,
            host_connection_factory,
            hooks.clone(),
            task_queue,
        );
        Self { operation, hooks }
    }

    /// `Initialize()`: registers the device with the connection factory.
    pub fn initialize(&self) {
        self.operation.initialize();
    }

    /// `SetTestDoubles()`: replaces the clock and the task queue.
    pub fn set_test_doubles(&self, clock_for_test: Rc<dyn Clock>, test_task_queue: TaskQueue) {
        *self.hooks.clock.borrow_mut() = clock_for_test;
        *self.hooks.task_queue.borrow_mut() = test_task_queue;
    }

    /// The underlying transfer operation.
    pub fn message_transfer_operation(&self) -> &Rc<MessageTransferOperation<P>> {
        &self.operation
    }

    /// A weak reference to the operation, for callbacks.
    pub fn downgrade(&self) -> Weak<MessageTransferOperation<P>> {
        self.operation.downgrade()
    }
}

/// `TetherAvailabilityOperation::Initializer`: creates and starts operations
/// with the objects that they share.
pub struct Initializer<P: PresenceDevice + 'static> {
    host_connection_factory: Rc<dyn Factory<P>>,
    tether_host_response_recorder: Rc<dyn TetherAvailabilityResponseRecorder>,
    connection_preserver: Rc<dyn ConnectionPreserver>,
    histograms: Histograms,
    task_queue: TaskQueue,
}

impl<P: PresenceDevice + 'static> Initializer<P> {
    pub fn new(
        host_connection_factory: Rc<dyn Factory<P>>,
        tether_host_response_recorder: Rc<dyn TetherAvailabilityResponseRecorder>,
        connection_preserver: Rc<dyn ConnectionPreserver>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            host_connection_factory,
            tether_host_response_recorder,
            connection_preserver,
            histograms,
            task_queue,
        }
    }

    /// `Initialize()`: creates an operation for `tether_host` and initializes
    /// it.
    pub fn initialize(
        &self,
        tether_host: &TetherHost<P>,
        callback: OnTetherAvailabilityOperationFinishedCallback,
    ) -> TetherAvailabilityOperation<P> {
        let operation = TetherAvailabilityOperation::new(
            tether_host.clone(),
            callback,
            self.host_connection_factory.clone(),
            self.tether_host_response_recorder.clone(),
            self.connection_preserver.clone(),
            self.histograms.clone(),
            self.task_queue.clone(),
        );
        operation.initialize();
        operation
    }
}

#[cfg(test)]
mod tests {
    // tether_availability_operation_unittest.cc.

    use std::cell::RefCell;

    use chromium_base::time::{TestClock, TimeDelta};
    use chromium_proto::chromeos::ash::components::tether::proto::tether::DeviceStatus;

    use super::*;
    use crate::test_fakes::{
        create_tether_host, FakeConnectionPreserver, FakeHostConnectionFactory, FakePresenceDevice,
        RecordingResponseRecorder,
    };

    const RESPONSE_DURATION_HISTOGRAM_NAME: &str =
        "InstantTethering.Performance.TetherAvailabilityResponseDuration";

    fn create_fake_device_status() -> DeviceStatus {
        DeviceStatus {
            cell_provider: Some("Google Fi".to_string()),
            battery_percentage: Some(75),
            connection_strength: Some(4),
            ..Default::default()
        }
    }

    fn response_with_code(
        code: TetherAvailabilityResponse_ResponseCode,
    ) -> TetherAvailabilityResponse {
        TetherAvailabilityResponse {
            response_code: Some(code),
            ..Default::default()
        }
    }

    struct Fixture {
        queue: TaskQueue,
        clock: TestClock,
        factory: Rc<FakeHostConnectionFactory>,
        recorder: Rc<RecordingResponseRecorder>,
        preserver: Rc<FakeConnectionPreserver>,
        histograms: Histograms,
        received_result: Rc<RefCell<Option<ScannedDeviceInfo>>>,
        tether_host: TetherHost<FakePresenceDevice>,
        operation: TetherAvailabilityOperation<FakePresenceDevice>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let clock = TestClock::default();
            let factory = Rc::new(FakeHostConnectionFactory::default());
            let recorder = Rc::new(RecordingResponseRecorder::default());
            let preserver = Rc::new(FakeConnectionPreserver::default());
            let histograms = Histograms::default();
            let received_result = Rc::new(RefCell::new(None));
            let tether_host = create_tether_host();
            let received = received_result.clone();
            let operation = TetherAvailabilityOperation::new(
                tether_host.clone(),
                Box::new(move |result| *received.borrow_mut() = result),
                factory.clone(),
                recorder.clone(),
                preserver.clone(),
                histograms.clone(),
                queue.clone(),
            );
            operation.set_test_doubles(Rc::new(clock.clone()), queue.clone());
            Self {
                queue,
                clock,
                factory,
                recorder,
                preserver,
                histograms,
                received_result,
                tether_host,
                operation,
            }
        }

        fn device_id(&self) -> String {
            self.tether_host.get_device_id()
        }

        fn setup_and_initialize(&self) {
            self.factory.setup_connection_attempt(&self.tether_host);
            self.operation.initialize();
        }

        /// Delivers `response` as if the device had sent it.
        fn receive(&self, response: TetherAvailabilityResponse) {
            self.operation
                .message_transfer_operation()
                .deliver_message(MessageWrapper::from(response));
        }

        fn preserved_device_id(&self) -> String {
            self.preserver
                .last_requested_preserved_connection_device_id()
        }

        fn recorded_count(&self) -> usize {
            self.recorder.recorded_device_ids().len()
        }
    }

    #[test]
    fn sends_tether_availability_request_once_authenticated() {
        let fixture = Fixture::new();
        // Setup the host connection, then start the operation.
        fixture.setup_and_initialize();

        // Verify the TetherAvailabilityRequest message is sent.
        let expected_payload =
            MessageWrapper::from(TetherAvailabilityRequest::default()).to_raw_message();
        let connection = match fixture.factory.get_active_connection(&fixture.device_id()) {
            Some(connection) => connection,
            None => panic!("the test expects an active connection"),
        };
        let sent = connection.sent_raw_messages();
        assert_eq!(1, sent.len());
        assert_eq!(expected_payload, sent[0]);
    }

    #[test]
    fn records_response_duration() {
        let fixture = Fixture::new();
        fixture.setup_and_initialize();

        let response_time = TimeDelta::from_secs(3);
        // Advance the clock, so that a non-zero response duration is recorded.
        fixture.clock.advance(response_time);
        fixture.receive(TetherAvailabilityResponse::default());

        assert_eq!(
            vec![response_time.in_millis()],
            fixture.histograms.samples(RESPONSE_DURATION_HISTOGRAM_NAME)
        );
        assert_eq!(
            1,
            fixture
                .histograms
                .count(RESPONSE_DURATION_HISTOGRAM_NAME, response_time.in_millis())
        );
    }

    #[test]
    fn error_responses() {
        let error_response_codes = [
            TetherAvailabilityResponse_ResponseCode::UNKNOWN_ERROR,
            TetherAvailabilityResponse_ResponseCode::NO_RECEPTION,
            TetherAvailabilityResponse_ResponseCode::NO_SIM_CARD,
        ];
        let fixture = Fixture::new();
        fixture.setup_and_initialize();

        for response_code in error_response_codes {
            // No response should be recorded.
            fixture.receive(response_with_code(response_code));
            // The connection is not preserved.
            assert!(fixture.preserved_device_id().is_empty());
            assert!(fixture.received_result.borrow().is_none());
        }
        assert_eq!(0, fixture.recorded_count());
    }

    #[test]
    fn notifications_disabled() {
        let fixture = Fixture::new();
        fixture.setup_and_initialize();

        fixture.receive(response_with_code(
            TetherAvailabilityResponse_ResponseCode::NOTIFICATIONS_DISABLED_LEGACY,
        ));
        fixture.queue.run_until_idle();

        // No response is recorded, and the connection is not preserved.
        assert_eq!(0, fixture.recorded_count());
        assert!(fixture.preserved_device_id().is_empty());
        let result = fixture.received_result.borrow().clone();
        assert!(matches!(result, Some(info) if !info.notifications_enabled));
    }

    #[test]
    fn notifications_disabled_with_notification_channel() {
        let fixture = Fixture::new();
        fixture.setup_and_initialize();

        fixture.receive(response_with_code(
            TetherAvailabilityResponse_ResponseCode::NOTIFICATIONS_DISABLED_WITH_NOTIFICATION_CHANNEL,
        ));
        fixture.queue.run_until_idle();

        assert_eq!(0, fixture.recorded_count());
        assert!(fixture.preserved_device_id().is_empty());
        let result = fixture.received_result.borrow().clone();
        assert!(matches!(result, Some(info) if !info.notifications_enabled));
    }

    #[test]
    fn tether_available() {
        let fixture = Fixture::new();
        fixture.setup_and_initialize();

        // The device is recorded, and the observer gets the scanned device.
        let device_status = create_fake_device_status();
        let scanned_device = ScannedDeviceInfo::new(
            &fixture.device_id(),
            &fixture.tether_host.get_name(),
            Some(device_status.clone()),
            false,
            true,
        );
        fixture.receive(TetherAvailabilityResponse {
            response_code: Some(TetherAvailabilityResponse_ResponseCode::TETHER_AVAILABLE),
            device_status: Some(device_status),
            ..Default::default()
        });
        fixture.queue.run_until_idle();

        assert_eq!(
            vec![fixture.device_id()],
            fixture.recorder.recorded_device_ids()
        );
        // The connection is preserved.
        assert_eq!(fixture.device_id(), fixture.preserved_device_id());
        assert_eq!(
            fixture.received_result.borrow().clone(),
            Some(scanned_device)
        );
    }

    #[test]
    fn last_provisioning_failed() {
        let fixture = Fixture::new();
        fixture.setup_and_initialize();

        let device_status = create_fake_device_status();
        let scanned_device = ScannedDeviceInfo::new(
            &fixture.device_id(),
            &fixture.tether_host.get_name(),
            Some(device_status.clone()),
            false,
            true,
        );
        fixture.receive(TetherAvailabilityResponse {
            response_code: Some(TetherAvailabilityResponse_ResponseCode::LAST_PROVISIONING_FAILED),
            device_status: Some(device_status),
            ..Default::default()
        });
        // The connection is preserved.
        assert_eq!(fixture.device_id(), fixture.preserved_device_id());
        fixture.queue.run_until_idle();
        assert_eq!(
            fixture.received_result.borrow().clone(),
            Some(scanned_device)
        );
    }

    #[test]
    fn setup_required() {
        let fixture = Fixture::new();
        fixture.setup_and_initialize();

        let device_status = create_fake_device_status();
        let scanned_device = ScannedDeviceInfo::new(
            &fixture.device_id(),
            &fixture.tether_host.get_name(),
            Some(device_status.clone()),
            true,
            true,
        );
        fixture.receive(TetherAvailabilityResponse {
            response_code: Some(TetherAvailabilityResponse_ResponseCode::SETUP_NEEDED),
            device_status: Some(device_status),
            ..Default::default()
        });
        fixture.queue.run_until_idle();

        assert_eq!(
            vec![fixture.device_id()],
            fixture.recorder.recorded_device_ids()
        );
        assert_eq!(fixture.device_id(), fixture.preserved_device_id());
        assert_eq!(
            fixture.received_result.borrow().clone(),
            Some(scanned_device)
        );
    }
}
