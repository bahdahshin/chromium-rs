// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/message_transfer_operation.h` and
//! `.cc`.
//!
//! The C++ class is a base class with virtual callbacks. Here the callbacks are
//! the [`MessageTransferHooks`] trait, which the subclass gives to
//! [`MessageTransferOperation::new`]. The hooks take the operation as a
//! parameter, so they can send messages.
//!
//! The connection to the host calls back through a [`WeakPayloadListener`],
//! which holds a `Weak` reference. The operation and the connection therefore
//! do not keep each other alive, where the C++ passes a raw `this`.
//!
//! The C++ `CHECK` in `SendMessage()` is a panic here, as the C++ CHECK is.
//! The C++ failure path of the connection factory has no equivalent in the
//! factory of `chromeos-ash-s9`, which only has a connected callback. A failed
//! attempt is reported there by the disconnection callback, which ends the
//! operation in the same way.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s4::timer_factory::TimerFactory;
use chromeos_ash_s9::tether::host_connection::{
    ConnectionPriority, Factory, HostConnection, PayloadListener,
};
use chromeos_ash_s9::tether::message_wrapper::MessageWrapper;
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::chromeos::ash::components::tether::proto::tether::MessageType;

use crate::timer_factory::timer_factory_impl::{Factory as TimerFactoryFactory, OneShotTimer};

/// `MessageTransferOperation::kConnectionTimeoutSeconds`: the longest time to
/// connect to a device that can be connected to.
pub const CONNECTION_TIMEOUT_SECONDS: u32 = 15;

/// `MessageTransferOperation::kDefaultMessageTimeoutSeconds`: the time to send
/// and receive messages before the connection is closed.
pub const DEFAULT_MESSAGE_TIMEOUT_SECONDS: u32 = 10;

/// The overridable parts of `MessageTransferOperation`.
pub trait MessageTransferHooks<P: PresenceDevice> {
    /// `GetMessageTypeForConnection()`. It is called once, in `initialize()`.
    fn message_type_for_connection(&self) -> MessageType;

    /// `GetMessageTimeoutSeconds()`.
    fn message_timeout_seconds(&self) -> u32 {
        DEFAULT_MESSAGE_TIMEOUT_SECONDS
    }

    /// `OnOperationStarted()`.
    fn on_operation_started(&self, _operation: &MessageTransferOperation<P>) {}

    /// `OnDeviceAuthenticated()`: the connection to the device is open.
    fn on_device_authenticated(&self, _operation: &MessageTransferOperation<P>) {}

    /// `OnMessageReceived()`.
    fn on_message_received(
        &self,
        _operation: &MessageTransferOperation<P>,
        _message_wrapper: MessageWrapper,
    ) {
    }

    /// `OnOperationFinished()`. It does not run when the operation is dropped,
    /// as the C++ does not call it from the destructor.
    fn on_operation_finished(&self, _operation: &MessageTransferOperation<P>) {}
}

/// The state that changes while the operation runs.
struct State<P: PresenceDevice> {
    initialized: bool,
    host_connection: Option<Rc<dyn HostConnection>>,
    timer_factory: Box<dyn TimerFactory<OneShotTimer = OneShotTimer>>,
    remote_device_timer: Option<Box<OneShotTimer>>,
    _presence: std::marker::PhantomData<P>,
}

/// `ash::tether::MessageTransferOperation`.
pub struct MessageTransferOperation<P: PresenceDevice + 'static> {
    weak_self: Weak<Self>,
    tether_host: TetherHost<P>,
    connection_priority: ConnectionPriority,
    host_connection_factory: Rc<dyn Factory<P>>,
    hooks: Rc<dyn MessageTransferHooks<P>>,
    state: RefCell<State<P>>,
}

impl<P: PresenceDevice + 'static> MessageTransferOperation<P> {
    /// The constructor. The timers run on `task_queue`.
    pub fn new(
        tether_host: TetherHost<P>,
        connection_priority: ConnectionPriority,
        host_connection_factory: Rc<dyn Factory<P>>,
        hooks: Rc<dyn MessageTransferHooks<P>>,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        let timer_factory = TimerFactoryFactory::create(task_queue.clone());
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            tether_host,
            connection_priority,
            host_connection_factory,
            hooks,
            state: RefCell::new(State {
                initialized: false,
                host_connection: None,
                timer_factory,
                remote_device_timer: None,
                _presence: std::marker::PhantomData,
            }),
        })
    }

    /// A weak reference to this operation, for callbacks.
    pub fn downgrade(&self) -> Weak<Self> {
        self.weak_self.clone()
    }

    /// `Initialize()`: registers the device with the connection factory. It
    /// does nothing if the operation is already initialized.
    pub fn initialize(&self) {
        if self.state.borrow().initialized {
            return;
        }
        // The C++ stores the type for its logs, which are not ported. The hook
        // is still called once, as the C++ does.
        let _message_type = self.hooks.message_type_for_connection();
        self.state.borrow_mut().initialized = true;
        self.hooks.on_operation_started(self);
        self.start_connection_timer_for_device();

        let listener: Rc<dyn PayloadListener> = Rc::new(WeakPayloadListener {
            operation: self.weak_self.clone(),
        });
        let weak = self.weak_self.clone();
        let on_disconnection: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(operation) = weak.upgrade() {
                operation.on_disconnected();
            }
        });
        let weak = self.weak_self.clone();
        let on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)> =
            Box::new(move |host_connection| {
                if let Some(operation) = weak.upgrade() {
                    operation.on_connection_attempt_complete(host_connection);
                }
            });
        self.host_connection_factory.create(
            &self.tether_host,
            self.connection_priority,
            listener,
            on_disconnection,
            on_connection_created,
        );
    }

    /// `SendMessage()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no connection, as the C++ CHECK does.
    pub fn send_message(
        &self,
        message_wrapper: MessageWrapper,
        on_message_sent: Box<dyn FnOnce()>,
    ) {
        let connection = self.state.borrow().host_connection.clone();
        let Some(connection) = connection else {
            panic!("SendMessage needs an open connection");
        };
        // The connection is used after the borrow ends, since the message can
        // run callbacks that stop this operation.
        connection.send_message(message_wrapper, on_message_sent);
    }

    /// `StopOperation()`: ends the operation. The hooks are told that it has
    /// finished.
    pub fn stop_operation(&self) {
        self.stop_timer_for_device_if_running();
        let connection = self.state.borrow_mut().host_connection.take();
        // Dropped after the borrow ends, since dropping a connection can run
        // code.
        drop(connection);
        self.hooks.on_operation_finished(self);
    }

    /// The device ID. It is truncated for logs when `truncate_for_logs` is set.
    pub fn get_device_id(&self, truncate_for_logs: bool) -> String {
        if truncate_for_logs {
            self.tether_host.get_truncated_device_id_for_logs()
        } else {
            self.tether_host.get_device_id()
        }
    }

    /// The host that the operation talks to.
    pub fn tether_host(&self) -> &TetherHost<P> {
        &self.tether_host
    }

    /// `SetTimerFactoryForTest()`.
    pub fn set_timer_factory_for_test(
        &self,
        timer_factory_for_test: Box<dyn TimerFactory<OneShotTimer = OneShotTimer>>,
    ) {
        self.state.borrow_mut().timer_factory = timer_factory_for_test;
    }

    /// Passes a received message to the hooks. Called by [`WeakPayloadListener`].
    pub(crate) fn deliver_message(&self, message_wrapper: MessageWrapper) {
        self.hooks.on_message_received(self, message_wrapper);
    }

    /// `OnConnectionAttemptComplete()`. The connection is now open.
    fn on_connection_attempt_complete(&self, host_connection: Box<dyn HostConnection>) {
        self.stop_timer_for_device_if_running();
        self.state.borrow_mut().host_connection = Some(Rc::from(host_connection));
        self.start_message_timer_for_device();
        self.hooks.on_device_authenticated(self);
    }

    /// `OnDisconnected()`.
    fn on_disconnected(&self) {
        self.stop_operation();
    }

    /// `StartConnectionTimerForDevice()`.
    fn start_connection_timer_for_device(&self) {
        self.start_timer_for_device(CONNECTION_TIMEOUT_SECONDS);
    }

    /// `StartMessageTimerForDevice()`.
    fn start_message_timer_for_device(&self) {
        let timeout = self.hooks.message_timeout_seconds();
        self.start_timer_for_device(timeout);
    }

    /// `StartTimerForDevice()`. A running timer is replaced.
    fn start_timer_for_device(&self, timeout_seconds: u32) {
        let weak = self.weak_self.clone();
        let mut state = self.state.borrow_mut();
        let mut timer = state.timer_factory.create_one_shot_timer();
        timer.start(
            TimeDelta::from_secs(i64::from(timeout_seconds)),
            move || {
                if let Some(operation) = weak.upgrade() {
                    operation.on_timeout();
                }
            },
        );
        // The old timer is dropped after this, which cancels its task.
        let _old = state.remote_device_timer.replace(timer);
    }

    /// `StopTimerForDeviceIfRunning()`.
    fn stop_timer_for_device_if_running(&self) {
        let timer = self.state.borrow_mut().remote_device_timer.take();
        if let Some(mut timer) = timer {
            timer.stop();
        }
    }

    /// `OnTimeout()`.
    fn on_timeout(&self) {
        let timer = self.state.borrow_mut().remote_device_timer.take();
        drop(timer);
        self.stop_operation();
    }
}

impl<P: PresenceDevice + 'static> Drop for MessageTransferOperation<P> {
    /// The destructor. If the operation was initialized, the timer is stopped
    /// and the connection is closed. The hooks are not called.
    fn drop(&mut self) {
        let state = self.state.get_mut();
        if !state.initialized {
            return;
        }
        state.remote_device_timer = None;
        state.host_connection = None;
    }
}

/// The payload listener that the connection holds. It forwards to the
/// operation while the operation is alive.
struct WeakPayloadListener<P: PresenceDevice + 'static> {
    operation: Weak<MessageTransferOperation<P>>,
}

impl<P: PresenceDevice + 'static> PayloadListener for WeakPayloadListener<P> {
    fn on_message_received(&self, message: MessageWrapper) {
        if let Some(operation) = self.operation.upgrade() {
            operation.deliver_message(message);
        }
    }
}

#[cfg(test)]
mod tests {
    // message_transfer_operation_unittest.cc.

    use std::cell::{Cell, RefCell};

    use chromeos_ash_s9::tether::message_wrapper::WrappedProto;
    use chromium_proto::chromeos::ash::components::tether::proto::tether::{
        DeviceStatus, TetherAvailabilityRequest, TetherAvailabilityResponse,
        TetherAvailabilityResponse_ResponseCode,
    };

    use super::*;
    use crate::test_fakes::{create_tether_host, FakeHostConnectionFactory, FakePresenceDevice};

    const TEST_MESSAGE_TYPE: MessageType = MessageType::TETHER_AVAILABILITY_REQUEST;
    const TEST_TIMEOUT_SECONDS: u32 = 5;

    /// The subclass of the tests. It records what happens to it.
    #[derive(Default)]
    struct TestHooks {
        has_device_authenticated: Cell<bool>,
        received_messages: RefCell<Vec<MessageWrapper>>,
        should_stop_operation_on_message_received: Cell<bool>,
        has_operation_started: Cell<bool>,
        has_operation_finished: Cell<bool>,
        timeout_seconds: Cell<u32>,
    }

    impl MessageTransferHooks<FakePresenceDevice> for TestHooks {
        fn message_type_for_connection(&self) -> MessageType {
            TEST_MESSAGE_TYPE
        }

        fn message_timeout_seconds(&self) -> u32 {
            self.timeout_seconds.get()
        }

        fn on_operation_started(&self, _operation: &MessageTransferOperation<FakePresenceDevice>) {
            self.has_operation_started.set(true);
        }

        fn on_device_authenticated(
            &self,
            _operation: &MessageTransferOperation<FakePresenceDevice>,
        ) {
            self.has_device_authenticated.set(true);
        }

        fn on_message_received(
            &self,
            operation: &MessageTransferOperation<FakePresenceDevice>,
            message_wrapper: MessageWrapper,
        ) {
            self.received_messages.borrow_mut().push(message_wrapper);
            if self.should_stop_operation_on_message_received.get() {
                operation.stop_operation();
            }
        }

        fn on_operation_finished(&self, _operation: &MessageTransferOperation<FakePresenceDevice>) {
            self.has_operation_finished.set(true);
        }
    }

    struct Fixture {
        queue: TaskQueue,
        factory: Rc<FakeHostConnectionFactory>,
        hooks: Rc<TestHooks>,
        tether_host: TetherHost<FakePresenceDevice>,
        operation: Rc<MessageTransferOperation<FakePresenceDevice>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let factory = Rc::new(FakeHostConnectionFactory::default());
            let hooks = Rc::new(TestHooks {
                timeout_seconds: Cell::new(TEST_TIMEOUT_SECONDS),
                ..Default::default()
            });
            let tether_host = create_tether_host();
            let operation = MessageTransferOperation::new(
                tether_host.clone(),
                ConnectionPriority::Low,
                factory.clone(),
                hooks.clone(),
                queue.clone(),
            );
            let fixture = Self {
                queue,
                factory,
                hooks,
                tether_host,
                operation,
            };
            fixture.verify_operation_started_and_finished(false, false);
            fixture
        }

        fn verify_operation_started_and_finished(&self, has_started: bool, has_finished: bool) {
            assert_eq!(has_started, self.hooks.has_operation_started.get());
            assert_eq!(has_finished, self.hooks.has_operation_finished.get());
        }

        fn remote_device_timer_is_running(&self) -> bool {
            self.operation
                .state
                .borrow()
                .remote_device_timer
                .as_ref()
                .is_some_and(|timer| timer.is_running())
        }

        fn active_connection(&self) -> Rc<crate::test_fakes::FakeHostConnection> {
            match self
                .factory
                .get_active_connection(&self.tether_host.get_device_id())
            {
                Some(connection) => connection,
                None => panic!("the test expects an active connection"),
            }
        }

        fn send_message_to_device(&self, message_wrapper: MessageWrapper) {
            self.operation
                .send_message(message_wrapper, Box::new(|| {}));
        }
    }

    fn tether_availability_response() -> TetherAvailabilityResponse {
        TetherAvailabilityResponse {
            response_code: Some(TetherAvailabilityResponse_ResponseCode::TETHER_AVAILABLE),
            device_status: Some(DeviceStatus {
                battery_percentage: Some(75),
                cell_provider: Some("Google Fi".to_string()),
                connection_strength: Some(4),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn test_failed_connection() {
        let fixture = Fixture::new();
        fixture
            .factory
            .fail_connection_attempt(&fixture.tether_host);
        fixture.operation.initialize();
        fixture.verify_operation_started_and_finished(true, true);
        assert!(!fixture.hooks.has_device_authenticated.get());
        assert!(fixture.hooks.received_messages.borrow().is_empty());
    }

    #[test]
    fn test_successful_connection_send_and_receive_message() {
        // Simulate how subclasses behave after a successful response: unregister
        // the device.
        let fixture = Fixture::new();
        fixture
            .hooks
            .should_stop_operation_on_message_received
            .set(true);
        fixture
            .factory
            .setup_connection_attempt(&fixture.tether_host);
        fixture.operation.initialize();
        assert!(fixture.hooks.has_device_authenticated.get());
        assert!(fixture.remote_device_timer_is_running());

        let request = MessageWrapper::from(TetherAvailabilityRequest::default());
        let expected_payload = request.to_raw_message();
        fixture.send_message_to_device(request);
        let sent = fixture.active_connection().sent_raw_messages();
        assert_eq!(1, sent.len());
        assert_eq!(expected_payload, sent[0]);

        fixture
            .active_connection()
            .receive_message(&MessageWrapper::from(tether_availability_response()));
        let received = fixture.hooks.received_messages.borrow();
        assert_eq!(1, received.len());
        assert_eq!(
            MessageType::TETHER_AVAILABILITY_RESPONSE,
            received[0].message_type()
        );
        assert_eq!(
            &WrappedProto::TetherAvailabilityResponse(tether_availability_response()),
            received[0].proto()
        );
    }

    #[test]
    fn test_times_out_before_authentication() {
        let fixture = Fixture::new();
        fixture.operation.initialize();
        // The connection timeout is 15 seconds.
        fixture.queue.fast_forward_by(TimeDelta::from_secs(14));
        assert!(!fixture.hooks.has_operation_finished.get());
        fixture.queue.fast_forward_by(TimeDelta::from_secs(1));
        assert!(fixture.hooks.has_operation_finished.get());
    }

    #[test]
    fn test_authenticates_but_then_times_out() {
        let fixture = Fixture::new();
        fixture
            .factory
            .setup_connection_attempt(&fixture.tether_host);
        fixture.operation.initialize();
        assert!(fixture.hooks.has_device_authenticated.get());
        // The message timeout is 5 seconds.
        fixture.queue.fast_forward_by(TimeDelta::from_millis(4999));
        assert!(!fixture.hooks.has_operation_finished.get());
        fixture.queue.fast_forward_by(TimeDelta::from_millis(1));
        assert!(fixture.hooks.has_operation_finished.get());
    }
}
