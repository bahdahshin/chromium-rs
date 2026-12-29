// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/disconnect_tethering_operation.{h,cc}`.
//!
//! The C++ class derives from `MessageTransferOperation`. Here the operation is
//! a [`MessageTransferOperation`] that the [`DisconnectTetheringOperation`]
//! owns, and the overrides are the [`MessageTransferHooks`] of this module. The
//! default clock is `base::DefaultClock`, which is
//! `chromeos_ash_s11::default_clock::DefaultClock`.
//!
//! The process-wide `Factory` with `SetFactoryForTesting` is not ported.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s11::default_clock::DefaultClock;
use chromeos_ash_s11::tether::message_transfer_operation::{
    MessageTransferHooks, MessageTransferOperation,
};
use chromeos_ash_s9::tether::host_connection::{
    ConnectionPriority, Factory as HostConnectionFactory,
};
use chromeos_ash_s9::tether::message_wrapper::MessageWrapper;
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time};
use chromium_proto::chromeos::ash::components::tether::proto::tether::{
    DisconnectTetheringRequest, MessageType,
};

/// `DisconnectTetheringOperation::Observer`.
pub trait DisconnectTetheringObserver {
    /// Called when the operation has finished for the device `device_id`.
    /// `success` is true when the message was sent.
    fn on_operation_finished(&self, device_id: &str, success: bool);
}

/// The state of the overrides (`has_sent_message_`, `clock_` and
/// `disconnect_start_time_`).
struct DisconnectHooks<P: PresenceDevice + 'static> {
    self_weak: Weak<DisconnectHooks<P>>,
    observer_list: ObserverList<dyn DisconnectTetheringObserver>,
    has_sent_message: Cell<bool>,
    clock: RefCell<Rc<dyn Clock>>,
    disconnect_start_time: Cell<Time>,
    histograms: Histograms,
    // The operation that these hooks belong to, so that `on_message_sent` can stop it.
    operation: RefCell<Weak<MessageTransferOperation<P>>>,
}

impl<P: PresenceDevice + 'static> DisconnectHooks<P> {
    /// `NotifyObserversOperationFinished`.
    fn notify_observers_operation_finished(&self, device_id: &str, success: bool) {
        self.observer_list
            .notify(|observer| observer.on_operation_finished(device_id, success));
    }

    /// `OnMessageSent`: records the duration of the request and stops the operation.
    fn on_message_sent(&self) {
        self.has_sent_message.set(true);
        let start = self.disconnect_start_time.get();
        debug_assert!(!start.is_null());
        let now = self.clock.borrow().now();
        // UMA_HISTOGRAM_TIMES records milliseconds.
        self.histograms.record(
            "InstantTethering.Performance.DisconnectTetheringRequestDuration",
            (now - start).in_millis(),
        );
        self.disconnect_start_time.set(Time::default());
        let operation = self.operation.borrow().upgrade();
        if let Some(operation) = operation {
            operation.stop_operation();
        }
    }
}

impl<P: PresenceDevice + 'static> MessageTransferHooks<P> for DisconnectHooks<P> {
    fn message_type_for_connection(&self) -> MessageType {
        MessageType::DISCONNECT_TETHERING_REQUEST
    }

    fn on_device_authenticated(&self, operation: &MessageTransferOperation<P>) {
        let weak_hooks = self.self_weak.clone();
        let on_message_sent = Box::new(move || {
            if let Some(hooks) = weak_hooks.upgrade() {
                hooks.on_message_sent();
            }
        });
        operation.send_message(
            MessageWrapper::from(DisconnectTetheringRequest::default()),
            on_message_sent,
        );
        self.disconnect_start_time.set(self.clock.borrow().now());
    }

    fn on_operation_finished(&self, operation: &MessageTransferOperation<P>) {
        self.notify_observers_operation_finished(
            &operation.get_device_id(false),
            self.has_sent_message.get(),
        );
    }
}

/// `DisconnectTetheringOperation`: asks a Tether host to disconnect its
/// tethering, and tells the observers whether the request was sent.
pub struct DisconnectTetheringOperation<P: PresenceDevice + 'static> {
    operation: Rc<MessageTransferOperation<P>>,
    hooks: Rc<DisconnectHooks<P>>,
}

impl<P: PresenceDevice + 'static> DisconnectTetheringOperation<P> {
    /// The constructor. `host_connection_factory` connects to the host.
    pub fn new(
        tether_host: TetherHost<P>,
        host_connection_factory: Rc<dyn HostConnectionFactory<P>>,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(DefaultClock);
        let hooks = Rc::new_cyclic(|self_weak| DisconnectHooks {
            self_weak: self_weak.clone(),
            observer_list: ObserverList::default(),
            has_sent_message: Cell::new(false),
            clock: RefCell::new(clock),
            disconnect_start_time: Cell::new(Time::default()),
            histograms,
            operation: RefCell::new(Weak::new()),
        });
        let operation = MessageTransferOperation::new(
            tether_host,
            ConnectionPriority::High,
            host_connection_factory,
            Rc::clone(&hooks) as Rc<dyn MessageTransferHooks<P>>,
            task_queue,
        );
        *hooks.operation.borrow_mut() = operation.downgrade();
        Self { operation, hooks }
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn DisconnectTetheringObserver>) {
        self.hooks.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn DisconnectTetheringObserver>) {
        self.hooks.observer_list.remove(observer);
    }

    /// `Initialize()`, of the message transfer operation.
    pub fn initialize(&self) {
        self.operation.initialize();
    }

    /// The message transfer operation that this operation runs.
    pub fn operation(&self) -> &Rc<MessageTransferOperation<P>> {
        &self.operation
    }

    /// `SetClockForTest`.
    pub fn set_clock_for_test(&self, clock: Rc<dyn Clock>) {
        *self.hooks.clock.borrow_mut() = clock;
    }
}

#[cfg(test)]
mod tests {
    //! Port of `disconnect_tethering_operation_unittest.cc`. The C++ fixture
    //! uses `FakeHostConnection::Factory`, a `FakeTimerFactory` and a
    //! `SimpleTestClock`. Here the connection factory is a fake in this module,
    //! the timers run on the task queue, which these tests never run, and the
    //! clock is a `TestClock`.

    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::rc::Rc;

    use chromeos_ash_s9::tether::host_connection::{
        ConnectionPriority, Factory, HostConnection, HostConnectionBase, PayloadListener,
    };
    use chromeos_ash_s9::tether::message_wrapper::MessageWrapper;
    use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
    use chromium_proto::chromeos::ash::components::tether::proto::tether::DisconnectTetheringRequest;

    use super::*;

    /// The presence device of the tests. `TetherHost` takes one as its type parameter.
    #[derive(Clone, Debug, PartialEq)]
    struct FakePresenceDevice {
        id: String,
    }

    impl PresenceDevice for FakePresenceDevice {
        fn device_id(&self) -> String {
            self.id.clone()
        }
        fn device_name(&self) -> String {
            format!("Name of {}", self.id)
        }
    }

    /// `FakeHostConnection`: records the sent messages, and keeps the
    /// `on_message_sent` callbacks until the test finishes sending.
    struct FakeHostConnection {
        base: HostConnectionBase,
        on_disconnection: RefCell<Option<Box<dyn FnOnce()>>>,
        pending_on_message_sent: RefCell<Vec<Box<dyn FnOnce()>>>,
        sent_messages: RefCell<Vec<String>>,
    }

    impl FakeHostConnection {
        /// `FinishSendingMessages()`: runs the callbacks of the sent messages.
        fn finish_sending_messages(&self) {
            let callbacks = std::mem::take(&mut *self.pending_on_message_sent.borrow_mut());
            for callback in callbacks {
                callback();
            }
        }

        /// `Close()`: the connection drops, which tells the operation.
        fn close(&self) {
            let on_disconnection = self.on_disconnection.borrow_mut().take();
            if let Some(on_disconnection) = on_disconnection {
                on_disconnection();
            }
        }

        fn sent_messages(&self) -> Vec<String> {
            self.sent_messages.borrow().clone()
        }
    }

    /// The connection object that the factory hands out. It shares the fake.
    struct SharedConnection(Rc<FakeHostConnection>);

    impl HostConnection for SharedConnection {
        fn base(&self) -> &HostConnectionBase {
            &self.0.base
        }

        fn send_message(&self, message: MessageWrapper, on_message_sent: Box<dyn FnOnce()>) {
            self.0
                .sent_messages
                .borrow_mut()
                .push(message.to_raw_message());
            self.0
                .pending_on_message_sent
                .borrow_mut()
                .push(on_message_sent);
        }
    }

    /// `FakeHostConnection::Factory`: the attempts that were set up connect;
    /// the others stay pending.
    #[derive(Default)]
    struct FakeHostConnectionFactory {
        set_up: RefCell<HashSet<String>>,
        active: RefCell<HashMap<String, Rc<FakeHostConnection>>>,
    }

    impl FakeHostConnectionFactory {
        /// `SetupConnectionAttempt()`.
        fn setup_connection_attempt(&self, device_id: &str) {
            self.set_up.borrow_mut().insert(device_id.to_owned());
        }

        /// `GetActiveConnection()`.
        fn get_active_connection(&self, device_id: &str) -> Rc<FakeHostConnection> {
            self.active
                .borrow()
                .get(device_id)
                .cloned()
                .unwrap_or_else(|| panic!("no active connection to {device_id}"))
        }

        fn connect(
            &self,
            device_id: &str,
            payload_listener: Rc<dyn PayloadListener>,
            on_disconnection: Box<dyn FnOnce()>,
            on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
        ) {
            if !self.set_up.borrow().contains(device_id) {
                return;
            }
            let connection = Rc::new(FakeHostConnection {
                // The base keeps the listener. The disconnection callback is
                // kept in `on_disconnection`, so that `close()` can take it.
                base: HostConnectionBase::new(payload_listener, Box::new(|| {})),
                on_disconnection: RefCell::new(Some(on_disconnection)),
                pending_on_message_sent: RefCell::new(Vec::new()),
                sent_messages: RefCell::new(Vec::new()),
            });
            self.active
                .borrow_mut()
                .insert(device_id.to_owned(), Rc::clone(&connection));
            on_connection_created(Box::new(SharedConnection(connection)));
        }
    }

    impl Factory<FakePresenceDevice> for FakeHostConnectionFactory {
        fn scan_for_tether_host_and_create_connection(
            &self,
            device_id: &str,
            _connection_priority: ConnectionPriority,
            payload_listener: Rc<dyn PayloadListener>,
            on_disconnection: Box<dyn FnOnce()>,
            on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
        ) {
            self.connect(
                device_id,
                payload_listener,
                on_disconnection,
                on_connection_created,
            );
        }

        fn create(
            &self,
            tether_host: &TetherHost<FakePresenceDevice>,
            _connection_priority: ConnectionPriority,
            payload_listener: Rc<dyn PayloadListener>,
            on_disconnection: Box<dyn FnOnce()>,
            on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
        ) {
            self.connect(
                &tether_host.get_device_id(),
                payload_listener,
                on_disconnection,
                on_connection_created,
            );
        }
    }

    /// `MockOperationObserver`: records the calls.
    #[derive(Default)]
    struct RecordingObserver {
        calls: RefCell<Vec<(String, bool)>>,
    }

    impl DisconnectTetheringObserver for RecordingObserver {
        fn on_operation_finished(&self, device_id: &str, success: bool) {
            self.calls
                .borrow_mut()
                .push((device_id.to_owned(), success));
        }
    }

    /// The fixture of the C++ `DisconnectTetheringOperationTest`.
    struct Fixture {
        tether_host: TetherHost<FakePresenceDevice>,
        factory: Rc<FakeHostConnectionFactory>,
        clock: TestClock,
        observer: Rc<RecordingObserver>,
        histograms: Histograms,
        operation: DisconnectTetheringOperation<FakePresenceDevice>,
    }

    const DURATION_HISTOGRAM: &str =
        "InstantTethering.Performance.DisconnectTetheringRequestDuration";

    impl Fixture {
        fn new() -> Self {
            let tether_host = TetherHost::from_presence_device(FakePresenceDevice {
                id: "tether-host-id".to_owned(),
            });
            let factory = Rc::new(FakeHostConnectionFactory::default());
            let histograms = Histograms::default();
            let operation = DisconnectTetheringOperation::new(
                tether_host.clone(),
                Rc::clone(&factory) as Rc<dyn Factory<FakePresenceDevice>>,
                TaskQueue::default(),
                histograms.clone(),
            );
            let observer = Rc::new(RecordingObserver::default());
            let observer_dyn: Rc<dyn DisconnectTetheringObserver> = observer.clone();
            operation.add_observer(&observer_dyn);

            // `SetNow(UnixEpoch())`, then `SetClockForTest`.
            let clock = TestClock::default();
            clock.set_now(Time::UNIX_EPOCH);
            let clock_dyn: Rc<dyn Clock> = Rc::new(clock.clone());
            operation.set_clock_for_test(clock_dyn);

            Self {
                tether_host,
                factory,
                clock,
                observer,
                histograms,
                operation,
            }
        }

        fn device_id(&self) -> String {
            self.tether_host.get_device_id()
        }
    }

    /// `TestSuccess`.
    #[test]
    fn test_success() {
        let fixture = Fixture::new();
        // Setup the connection.
        fixture
            .factory
            .setup_connection_attempt(&fixture.device_id());

        // Initialize the operation.
        fixture.operation.initialize();

        // Advance the clock in order to verify a non-zero request duration is
        // recorded and verified (below).
        let request_time = TimeDelta::from_secs(3);
        fixture.clock.advance(request_time);

        fixture
            .factory
            .get_active_connection(&fixture.device_id())
            .finish_sending_messages();

        // The Observer is called with success and the correct parameters.
        assert_eq!(
            *fixture.observer.calls.borrow(),
            vec![(fixture.device_id(), true)]
        );
        // The request duration is recorded: 3 seconds, in milliseconds.
        assert_eq!(
            fixture.histograms.samples(DURATION_HISTOGRAM),
            vec![request_time.in_millis()]
        );
        assert_eq!(fixture.histograms.count(DURATION_HISTOGRAM, 3000), 1);
    }

    /// `TestFailure`.
    #[test]
    fn test_failure() {
        let fixture = Fixture::new();
        // Setup a connection to be returned.
        fixture
            .factory
            .setup_connection_attempt(&fixture.device_id());

        // Start the operation.
        fixture.operation.initialize();

        // Disconnect before allowing messages to send.
        fixture
            .factory
            .get_active_connection(&fixture.device_id())
            .close();

        // The observer is called with failure and the correct parameters.
        assert_eq!(
            *fixture.observer.calls.borrow(),
            vec![(fixture.device_id(), false)]
        );
        assert_eq!(fixture.histograms.total(DURATION_HISTOGRAM), 0);
    }

    /// `DisconnectRequestSentOnceAuthenticated`.
    #[test]
    fn disconnect_request_sent_once_authenticated() {
        let fixture = Fixture::new();
        // Setup the connection.
        fixture
            .factory
            .setup_connection_attempt(&fixture.device_id());

        // Initialize the operation.
        fixture.operation.initialize();

        // The DisconnectTetheringRequest message is sent.
        let expected_payload =
            MessageWrapper::from(DisconnectTetheringRequest::default()).to_raw_message();
        let sent_messages = fixture
            .factory
            .get_active_connection(&fixture.device_id())
            .sent_messages();
        assert_eq!(sent_messages.len(), 1);
        assert_eq!(sent_messages[0], expected_payload);
    }
}
