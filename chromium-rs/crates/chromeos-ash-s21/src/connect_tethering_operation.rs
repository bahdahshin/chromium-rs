// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/connect_tethering_operation.{h,cc}`.
//!
//! The operation sends a `ConnectTetheringRequest` to a tether host, and reports
//! the Wi-Fi hotspot credentials, or the error, to its observers.
//!
//! The C++ class is a subclass of `MessageTransferOperation`. Here it wraps a
//! `MessageTransferOperation`, and the overridden methods are the
//! `MessageTransferHooks` of that operation. The C++ `Factory` is a
//! `ConnectTetheringOperationFactory` held by an `OperationFactory`, which
//! replaces the static `factory_instance_`.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use chromeos_ash_s11::default_clock::DefaultClock;
use chromeos_ash_s11::tether::message_transfer_operation::{
    MessageTransferHooks, MessageTransferOperation,
};
use chromeos_ash_s9::tether::host_connection::{ConnectionPriority, Factory};
use chromeos_ash_s9::tether::message_wrapper::{MessageWrapper, WrappedProto};
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time};
use chromium_proto::chromeos::ash::components::tether::proto::tether::{
    ConnectTetheringRequest, ConnectTetheringResponse, ConnectTetheringResponse_ResponseCode,
    MessageType,
};

/// The histogram of the time between the request and the response.
const RESPONSE_DURATION_HISTOGRAM: &str =
    "InstantTethering.Performance.ConnectTetheringResponseDuration";

/// `kSetupNotRequiredResponseTimeoutSeconds`: the time for a response when no
/// setup is required.
pub const SETUP_NOT_REQUIRED_RESPONSE_TIMEOUT_SECONDS: u32 = 30;

/// `kSetupRequiredResponseTimeoutSeconds`: the time for a response when the user
/// has to interact with a notification on the tether host.
pub const SETUP_REQUIRED_RESPONSE_TIMEOUT_SECONDS: u32 = 120;

/// `ConnectTetheringOperation::HostResponseErrorCode`. The values are the ones of
/// the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostResponseErrorCode {
    ProvisioningFailed = 0,
    TetheringTimeout = 1,
    TetheringUnsupported = 2,
    NoCellData = 3,
    EnablingHotspotFailed = 4,
    EnablingHotspotTimeout = 5,
    UnknownError = 6,
    NoResponse = 7,
    InvalidHotspotCredentials = 8,
    UnrecognizedResponseError = 9,
    InvalidActiveExistingSoftApConfig = 10,
    InvalidNewSoftApConfig = 11,
    InvalidWifiApConfig = 12,
}

/// `ConnectTetheringOperation::Observer`.
pub trait ConnectTetheringObserver {
    /// `OnConnectTetheringRequestSent()`.
    fn on_connect_tethering_request_sent(&self);

    /// `OnSuccessfulConnectTetheringResponse()`.
    fn on_successful_connect_tethering_response(&self, ssid: &str, password: &str);

    /// `OnConnectTetheringFailure()`.
    fn on_connect_tethering_failure(&self, error_code: HostResponseErrorCode);
}

/// `ConnectTetheringResponseCodeToHostResponseErrorCode()`.
fn response_code_to_host_response_error_code(
    error_code: ConnectTetheringResponse_ResponseCode,
) -> HostResponseErrorCode {
    if error_code == ConnectTetheringResponse_ResponseCode::PROVISIONING_FAILED {
        HostResponseErrorCode::ProvisioningFailed
    } else if error_code == ConnectTetheringResponse_ResponseCode::TETHERING_TIMEOUT {
        HostResponseErrorCode::TetheringTimeout
    } else if error_code == ConnectTetheringResponse_ResponseCode::TETHERING_UNSUPPORTED {
        HostResponseErrorCode::TetheringUnsupported
    } else if error_code == ConnectTetheringResponse_ResponseCode::NO_CELL_DATA {
        HostResponseErrorCode::NoCellData
    } else if error_code == ConnectTetheringResponse_ResponseCode::ENABLING_HOTSPOT_FAILED {
        HostResponseErrorCode::EnablingHotspotFailed
    } else if error_code == ConnectTetheringResponse_ResponseCode::ENABLING_HOTSPOT_TIMEOUT {
        HostResponseErrorCode::EnablingHotspotTimeout
    } else if error_code == ConnectTetheringResponse_ResponseCode::UNKNOWN_ERROR {
        HostResponseErrorCode::UnknownError
    } else if error_code
        == ConnectTetheringResponse_ResponseCode::INVALID_ACTIVE_EXISTING_SOFT_AP_CONFIG
    {
        HostResponseErrorCode::InvalidActiveExistingSoftApConfig
    } else if error_code == ConnectTetheringResponse_ResponseCode::INVALID_NEW_SOFT_AP_CONFIG {
        HostResponseErrorCode::InvalidNewSoftApConfig
    } else if error_code == ConnectTetheringResponse_ResponseCode::INVALID_WIFI_AP_CONFIG {
        HostResponseErrorCode::InvalidWifiApConfig
    } else {
        HostResponseErrorCode::UnrecognizedResponseError
    }
}

/// `NotifyConnectTetheringRequestSent()`.
fn notify_connect_tethering_request_sent(observers: &ObserverList<dyn ConnectTetheringObserver>) {
    observers.notify(|observer| observer.on_connect_tethering_request_sent());
}

/// `NotifyObserversOfSuccessfulResponse()`.
fn notify_observers_of_successful_response(
    observers: &ObserverList<dyn ConnectTetheringObserver>,
    ssid: &str,
    password: &str,
) {
    observers.notify(|observer| observer.on_successful_connect_tethering_response(ssid, password));
}

/// `NotifyObserversOfConnectionFailure()`.
fn notify_observers_of_connection_failure(
    observers: &ObserverList<dyn ConnectTetheringObserver>,
    error_code: HostResponseErrorCode,
) {
    observers.notify(|observer| observer.on_connect_tethering_failure(error_code));
}

/// The timeout of the messages, which depends on whether setup is required.
fn timeout_seconds_for(setup_required: bool) -> u32 {
    if setup_required {
        SETUP_REQUIRED_RESPONSE_TIMEOUT_SECONDS
    } else {
        SETUP_NOT_REQUIRED_RESPONSE_TIMEOUT_SECONDS
    }
}

/// The values that are kept until the operation finishes.
struct ResponseState {
    /// The SSID of a successful response. It is empty until one arrives.
    ssid_to_return: String,
    password_to_return: String,
    error_code_to_return: HostResponseErrorCode,
    connect_tethering_request_start_time: Option<Time>,
}

impl ResponseState {
    fn new() -> Self {
        Self {
            ssid_to_return: String::new(),
            password_to_return: String::new(),
            error_code_to_return: HostResponseErrorCode::NoResponse,
            connect_tethering_request_start_time: None,
        }
    }
}

/// The hooks of the operation. They hold the observers, which are shared with
/// the callback of the request.
struct ConnectHooks<P: PresenceDevice + 'static> {
    setup_required: bool,
    clock: RefCell<Rc<dyn Clock>>,
    histograms: Histograms,
    observers: Rc<ObserverList<dyn ConnectTetheringObserver>>,
    state: RefCell<ResponseState>,
    _presence: PhantomData<P>,
}

impl<P: PresenceDevice + 'static> MessageTransferHooks<P> for ConnectHooks<P> {
    fn message_type_for_connection(&self) -> MessageType {
        MessageType::CONNECT_TETHERING_REQUEST
    }

    fn message_timeout_seconds(&self) -> u32 {
        timeout_seconds_for(self.setup_required)
    }

    /// `OnDeviceAuthenticated()`: sends the request. The observers are told when
    /// it is sent.
    fn on_device_authenticated(&self, operation: &MessageTransferOperation<P>) {
        let now = self.clock.borrow().now();
        self.state.borrow_mut().connect_tethering_request_start_time = Some(now);
        let observers = self.observers.clone();
        operation.send_message(
            MessageWrapper::from(ConnectTetheringRequest::default()),
            Box::new(move || notify_connect_tethering_request_sent(&observers)),
        );
    }

    /// `OnMessageReceived()`. A response is saved, and the operation is stopped.
    /// The observers are told in `on_operation_finished()`, since telling them
    /// here can delete this object.
    fn on_message_received(
        &self,
        operation: &MessageTransferOperation<P>,
        message: MessageWrapper,
    ) {
        let WrappedProto::ConnectTetheringResponse(response) = message.proto() else {
            // Another type of message is ignored.
            return;
        };
        self.record_response(response);
        // Now that a response has been received, the device can be unregistered.
        operation.stop_operation();
    }

    /// `OnOperationFinished()`: notifies the observers of the success, or of
    /// the failure when no SSID was received.
    fn on_operation_finished(&self, _operation: &MessageTransferOperation<P>) {
        let (ssid, password, error_code) = {
            let state = self.state.borrow();
            (
                state.ssid_to_return.clone(),
                state.password_to_return.clone(),
                state.error_code_to_return,
            )
        };
        if ssid.is_empty() {
            // Either the operation finished with a failed response, or no
            // connection succeeded at all.
            notify_observers_of_connection_failure(&self.observers, error_code);
            return;
        }
        notify_observers_of_successful_response(&self.observers, &ssid, &password);
    }
}

impl<P: PresenceDevice + 'static> ConnectHooks<P> {
    /// The part of `OnMessageReceived()` that reads the response, and records
    /// the duration of the response.
    fn record_response(&self, response: &ConnectTetheringResponse) {
        let code = response.response_code();
        if code == ConnectTetheringResponse_ResponseCode::SUCCESS {
            if response.has_ssid() && response.has_password() {
                let mut state = self.state.borrow_mut();
                // The values are kept here. The observers are told in
                // `on_operation_finished()`.
                state.ssid_to_return = response.ssid().to_owned();
                state.password_to_return = response.password().to_owned();
            } else {
                self.state.borrow_mut().error_code_to_return =
                    HostResponseErrorCode::InvalidHotspotCredentials;
            }
        } else {
            self.state.borrow_mut().error_code_to_return =
                response_code_to_host_response_error_code(code);
        }

        // The duration is recorded in milliseconds, since a response can take
        // up to 90 seconds. The start time is always set when a response
        // arrives, so nothing is recorded when it is missing.
        let start_time = self.state.borrow().connect_tethering_request_start_time;
        if let Some(start_time) = start_time {
            let duration = self.clock.borrow().now() - start_time;
            self.histograms
                .record(RESPONSE_DURATION_HISTOGRAM, duration.in_millis());
        }
    }
}

/// `ConnectTetheringOperation`.
pub struct ConnectTetheringOperation<P: PresenceDevice + 'static> {
    operation: Rc<MessageTransferOperation<P>>,
    hooks: Rc<ConnectHooks<P>>,
    setup_required: bool,
}

impl<P: PresenceDevice + 'static> ConnectTetheringOperation<P> {
    /// The constructor. The clock is the default clock, and the operation does
    /// not register the device. Call `initialize()` for that.
    pub fn new(
        tether_host: TetherHost<P>,
        host_connection_factory: Rc<dyn Factory<P>>,
        setup_required: bool,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Self {
        let hooks = Rc::new(ConnectHooks {
            setup_required,
            clock: RefCell::new(Rc::new(DefaultClock)),
            histograms,
            observers: Rc::new(ObserverList::default()),
            state: RefCell::new(ResponseState::new()),
            _presence: PhantomData,
        });
        let operation = MessageTransferOperation::new(
            tether_host,
            ConnectionPriority::High,
            host_connection_factory,
            hooks.clone(),
            task_queue,
        );
        Self {
            operation,
            hooks,
            setup_required,
        }
    }

    /// `Initialize()`: registers the device with the connection factory.
    pub fn initialize(&self) {
        self.operation.initialize();
    }

    /// `AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn ConnectTetheringObserver>) {
        self.hooks.observers.add(observer);
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn ConnectTetheringObserver>) {
        self.hooks.observers.remove(observer);
    }

    /// `GetMessageTimeoutSeconds()`.
    pub fn get_message_timeout_seconds(&self) -> u32 {
        timeout_seconds_for(self.setup_required)
    }

    /// `SetClockForTest()`.
    pub fn set_clock_for_test(&self, clock_for_test: Rc<dyn Clock>) {
        *self.hooks.clock.borrow_mut() = clock_for_test;
    }

    /// The underlying transfer operation.
    pub fn message_transfer_operation(&self) -> &Rc<MessageTransferOperation<P>> {
        &self.operation
    }
}

/// `ConnectTetheringOperation::Factory::CreateInstance()`: the part of the
/// factory that a test can replace.
pub trait ConnectTetheringOperationFactory<P: PresenceDevice + 'static> {
    /// Creates the operation for `tether_host`.
    fn create_instance(
        &self,
        tether_host: &TetherHost<P>,
        host_connection_factory: Rc<dyn Factory<P>>,
        setup_required: bool,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> ConnectTetheringOperation<P>;
}

/// `ConnectTetheringOperation::Factory`. The C++ keeps the instance in a static
/// field. Here the instance is owned by the caller.
pub struct OperationFactory<P: PresenceDevice + 'static> {
    factory_instance: RefCell<Option<Rc<dyn ConnectTetheringOperationFactory<P>>>>,
}

impl<P: PresenceDevice + 'static> Default for OperationFactory<P> {
    fn default() -> Self {
        Self {
            factory_instance: RefCell::new(None),
        }
    }
}

impl<P: PresenceDevice + 'static> OperationFactory<P> {
    /// `Factory::Create()`: uses the factory of the test if one is set.
    pub fn create(
        &self,
        tether_host: &TetherHost<P>,
        host_connection_factory: Rc<dyn Factory<P>>,
        setup_required: bool,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> ConnectTetheringOperation<P> {
        let instance = self.factory_instance.borrow().clone();
        match instance {
            Some(instance) => instance.create_instance(
                tether_host,
                host_connection_factory,
                setup_required,
                histograms,
                task_queue,
            ),
            None => ConnectTetheringOperation::new(
                tether_host.clone(),
                host_connection_factory,
                setup_required,
                histograms,
                task_queue,
            ),
        }
    }

    /// `Factory::SetFactoryForTesting()`. `None` restores the default.
    pub fn set_factory_for_testing(
        &self,
        factory: Option<Rc<dyn ConnectTetheringOperationFactory<P>>>,
    ) {
        *self.factory_instance.borrow_mut() = factory;
    }
}

#[cfg(test)]
mod tests {
    // connect_tethering_operation_unittest.cc.

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromeos_ash_s9::tether::host_connection::{
        HostConnection, HostConnectionBase, PayloadListener,
    };
    use chromium_base::time::{TestClock, TimeDelta};

    use super::*;

    /// The time between the request and the response of a test.
    const RESPONSE_TIME_SECONDS: i64 = 15;

    /// A presence device for the tests.
    #[derive(Clone, Debug, PartialEq)]
    struct FakePresenceDevice {
        id: String,
    }

    impl PresenceDevice for FakePresenceDevice {
        fn device_id(&self) -> String {
            self.id.clone()
        }

        fn device_name(&self) -> String {
            format!("device {}", self.id)
        }
    }

    /// The connection that the fake factory hands out. It records the messages.
    struct FakeConnection {
        base: HostConnectionBase,
        sent_raw_messages: RefCell<Vec<String>>,
    }

    /// The connection object that the factory gives to the operation.
    struct SharedConnection(Rc<FakeConnection>);

    impl HostConnection for SharedConnection {
        fn base(&self) -> &HostConnectionBase {
            &self.0.base
        }

        fn send_message(&self, message: MessageWrapper, on_message_sent: Box<dyn FnOnce()>) {
            self.0
                .sent_raw_messages
                .borrow_mut()
                .push(message.to_raw_message());
            on_message_sent();
        }
    }

    /// The factory of the tests. The attempts connect when `connect` is set.
    #[derive(Default)]
    struct FakeHostConnectionFactory {
        connect: Cell<bool>,
        connections: RefCell<Vec<Rc<FakeConnection>>>,
    }

    impl FakeHostConnectionFactory {
        /// The message reaches the listener of the last connection, as a real
        /// connection delivers it.
        fn receive_message(&self, message: &MessageWrapper) {
            let connection = self.connections.borrow().last().cloned();
            if let Some(connection) = connection {
                connection
                    .base
                    .parse_message_and_notify_listener(message.to_raw_message().as_bytes());
            }
        }

        /// The messages that the last connection sent.
        fn sent_raw_messages(&self) -> Vec<String> {
            self.connections
                .borrow()
                .last()
                .map(|connection| connection.sent_raw_messages.borrow().clone())
                .unwrap_or_default()
        }
    }

    impl Factory<FakePresenceDevice> for FakeHostConnectionFactory {
        fn scan_for_tether_host_and_create_connection(
            &self,
            _device_id: &str,
            _connection_priority: ConnectionPriority,
            _payload_listener: Rc<dyn PayloadListener>,
            on_disconnection: Box<dyn FnOnce()>,
            _on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
        ) {
            on_disconnection();
        }

        fn create(
            &self,
            _tether_host: &TetherHost<FakePresenceDevice>,
            _connection_priority: ConnectionPriority,
            payload_listener: Rc<dyn PayloadListener>,
            on_disconnection: Box<dyn FnOnce()>,
            on_connection_created: Box<dyn FnOnce(Box<dyn HostConnection>)>,
        ) {
            if !self.connect.get() {
                on_disconnection();
                return;
            }
            let connection = Rc::new(FakeConnection {
                base: HostConnectionBase::new(payload_listener, on_disconnection),
                sent_raw_messages: RefCell::new(Vec::new()),
            });
            self.connections.borrow_mut().push(connection.clone());
            on_connection_created(Box::new(SharedConnection(connection)));
        }
    }

    /// The events that the observer sees, in order.
    #[derive(Clone, Debug, PartialEq)]
    enum Event {
        RequestSent,
        Success(String, String),
        Failure(HostResponseErrorCode),
    }

    #[derive(Default)]
    struct RecordingObserver {
        events: RefCell<Vec<Event>>,
    }

    impl ConnectTetheringObserver for RecordingObserver {
        fn on_connect_tethering_request_sent(&self) {
            self.events.borrow_mut().push(Event::RequestSent);
        }

        fn on_successful_connect_tethering_response(&self, ssid: &str, password: &str) {
            self.events
                .borrow_mut()
                .push(Event::Success(ssid.to_owned(), password.to_owned()));
        }

        fn on_connect_tethering_failure(&self, error_code: HostResponseErrorCode) {
            self.events.borrow_mut().push(Event::Failure(error_code));
        }
    }

    struct Fixture {
        clock: TestClock,
        factory: Rc<FakeHostConnectionFactory>,
        histograms: Histograms,
        observer: Rc<RecordingObserver>,
        host: TetherHost<FakePresenceDevice>,
        operation: ConnectTetheringOperation<FakePresenceDevice>,
    }

    impl Fixture {
        /// The fixture of the operation without setup, as in the C++ `SetUp()`.
        fn new() -> Self {
            Self::with_setup_required(false)
        }

        fn with_setup_required(setup_required: bool) -> Self {
            let factory = Rc::new(FakeHostConnectionFactory::default());
            let histograms = Histograms::default();
            let host = TetherHost::from_presence_device(FakePresenceDevice {
                id: "device-id".to_owned(),
            });
            let operation = ConnectTetheringOperation::new(
                host.clone(),
                factory.clone(),
                setup_required,
                histograms.clone(),
                TaskQueue::default(),
            );
            let clock = TestClock::default();
            clock.set_now(Time::UNIX_EPOCH);
            operation.set_clock_for_test(Rc::new(clock.clone()));
            let observer = Rc::new(RecordingObserver::default());
            let observer_handle: Rc<dyn ConnectTetheringObserver> = observer.clone();
            operation.add_observer(&observer_handle);
            factory.connect.set(true);
            Self {
                clock,
                factory,
                histograms,
                observer,
                host,
                operation,
            }
        }

        fn events(&self) -> Vec<Event> {
            self.observer.events.borrow().clone()
        }

        fn receive(&self, response: ConnectTetheringResponse) {
            self.factory
                .receive_message(&MessageWrapper::from(response));
        }
    }

    fn response_with_code(code: ConnectTetheringResponse_ResponseCode) -> ConnectTetheringResponse {
        ConnectTetheringResponse {
            response_code: Some(code),
            ..Default::default()
        }
    }

    /// Runs the operation to a failure with the response `code`, and returns
    /// the events.
    fn failure_events(code: ConnectTetheringResponse_ResponseCode) -> Vec<Event> {
        let fixture = Fixture::new();
        fixture.operation.initialize();
        fixture.receive(response_with_code(code));
        fixture.events()
    }

    #[test]
    fn success_with_valid_response() {
        const SSID: &str = "testSsid";
        const PASSWORD: &str = "testPassword";
        let fixture = Fixture::new();
        fixture.operation.initialize();
        // Advance the clock, so that the response duration is not zero.
        fixture
            .clock
            .advance(TimeDelta::from_secs(RESPONSE_TIME_SECONDS));
        fixture.receive(ConnectTetheringResponse {
            response_code: Some(ConnectTetheringResponse_ResponseCode::SUCCESS),
            ssid: Some(SSID.to_owned()),
            password: Some(PASSWORD.to_owned()),
            ..Default::default()
        });
        // The observers are told of the success once the operation finishes.
        assert_eq!(
            fixture.events(),
            vec![
                Event::RequestSent,
                Event::Success(SSID.to_owned(), PASSWORD.to_owned())
            ]
        );
        assert_eq!(
            fixture
                .histograms
                .count(RESPONSE_DURATION_HISTOGRAM, RESPONSE_TIME_SECONDS * 1000),
            1
        );
    }

    #[test]
    fn success_but_invalid_response() {
        let fixture = Fixture::new();
        fixture.operation.initialize();
        // The SSID and the password are missing.
        fixture.receive(response_with_code(
            ConnectTetheringResponse_ResponseCode::SUCCESS,
        ));
        assert_eq!(
            fixture.events().last(),
            Some(&Event::Failure(
                HostResponseErrorCode::InvalidHotspotCredentials
            ))
        );
    }

    #[test]
    fn unknown_error() {
        assert_eq!(
            failure_events(ConnectTetheringResponse_ResponseCode::UNKNOWN_ERROR).last(),
            Some(&Event::Failure(HostResponseErrorCode::UnknownError))
        );
    }

    #[test]
    fn provisioning_failed() {
        assert_eq!(
            failure_events(ConnectTetheringResponse_ResponseCode::PROVISIONING_FAILED).last(),
            Some(&Event::Failure(HostResponseErrorCode::ProvisioningFailed))
        );
    }

    #[test]
    fn invalid_wifi_ap_config() {
        assert_eq!(
            failure_events(ConnectTetheringResponse_ResponseCode::INVALID_WIFI_AP_CONFIG).last(),
            Some(&Event::Failure(HostResponseErrorCode::InvalidWifiApConfig))
        );
    }

    #[test]
    fn invalid_active_existing_soft_ap_config() {
        assert_eq!(
            failure_events(
                ConnectTetheringResponse_ResponseCode::INVALID_ACTIVE_EXISTING_SOFT_AP_CONFIG
            )
            .last(),
            Some(&Event::Failure(
                HostResponseErrorCode::InvalidActiveExistingSoftApConfig
            ))
        );
    }

    #[test]
    fn invalid_new_soft_ap_config() {
        assert_eq!(
            failure_events(ConnectTetheringResponse_ResponseCode::INVALID_NEW_SOFT_AP_CONFIG)
                .last(),
            Some(&Event::Failure(
                HostResponseErrorCode::InvalidNewSoftApConfig
            ))
        );
    }

    #[test]
    fn get_message_timeout_seconds() {
        let fixture = Fixture::with_setup_required(true);
        assert_eq!(
            fixture.operation.get_message_timeout_seconds(),
            SETUP_REQUIRED_RESPONSE_TIMEOUT_SECONDS
        );
        let fixture = Fixture::with_setup_required(false);
        assert_eq!(
            fixture.operation.get_message_timeout_seconds(),
            SETUP_NOT_REQUIRED_RESPONSE_TIMEOUT_SECONDS
        );
    }

    #[test]
    fn connect_request_sent_once_authenticated() {
        let fixture = Fixture::new();
        // Connects and authenticates the channel.
        fixture.operation.initialize();
        // The request is sent once, and the observers are told of it.
        let expected = MessageWrapper::from(ConnectTetheringRequest::default()).to_raw_message();
        let sent = fixture.factory.sent_raw_messages();
        assert_eq!(sent, vec![expected]);
        assert_eq!(fixture.events(), vec![Event::RequestSent]);
        assert_eq!(fixture.host.get_device_id(), "device-id");
    }
}
