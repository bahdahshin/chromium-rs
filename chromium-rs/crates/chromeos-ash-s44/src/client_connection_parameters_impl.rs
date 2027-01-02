// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/client_connection_parameters_impl.{h,cc}`.
//!
//! The base class is `ClientConnectionParameters` of `chromeos-ash-s41`. Its
//! methods take the implementation as a separate `&mut` argument, and the
//! implementation here is [`ClientConnectionDelegates`], which holds the two
//! Mojo remotes. The base is shared through an `Rc<RefCell<_>>`, so that the
//! disconnect handler of the connection delegate remote can reach it through a
//! `Weak` reference, which is the C++ `base::Unretained(this)`.
//!
//! The C++ `Factory` exists so that tests can substitute fake parameters. Its
//! virtual `CreateInstance` is the trait [`ClientConnectionParametersFactory`].
//! It returns a [`ClientConnectionParametersImpl`], the only concrete type of
//! these parameters here: the base `ClientConnectionParameters` has generic
//! methods and cannot be a trait object. The test factory is set per thread
//! with [`ClientConnectionParametersImpl::set_factory_for_testing`], since an
//! `Rc` cannot be a process-wide static.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s41::client_connection_parameters::{
    ClientConnectionImpl, ClientConnectionObserver, ClientConnectionParameters,
};
use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Remote};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStateListener, NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    Channel, ConnectionAttemptFailureReason, ConnectionDelegate, DiscoveryErrorCode,
    DiscoveryResult, MessageReceiver, SecureChannelState, SecureChannelStructuredMetricsLogger,
};

/// The Mojo remotes of the client, which implement [`ClientConnectionImpl`].
pub struct ClientConnectionDelegates {
    /// The `mojom::ConnectionDelegate` of the client.
    connection_delegate_remote: Remote<dyn ConnectionDelegate>,
    /// The `mojom::SecureChannelStructuredMetricsLogger` of the client.
    secure_channel_structured_metrics_logger_remote:
        Remote<dyn SecureChannelStructuredMetricsLogger>,
}

impl ClientConnectionImpl for ClientConnectionDelegates {
    type PendingChannel = PendingRemote<dyn Channel>;
    type PendingMessageReceiver = PendingReceiver<dyn MessageReceiver>;
    type PendingNearbyConnectionStateListener = PendingReceiver<dyn NearbyConnectionStateListener>;

    /// `HasClientCanceledRequest()`: the client canceled when its delegate is gone.
    fn has_client_canceled_request(&self) -> bool {
        !self.connection_delegate_remote.is_connected()
    }

    fn perform_set_connection_attempt_failed(&mut self, reason: ConnectionAttemptFailureReason) {
        self.connection_delegate_remote
            .call(move |delegate| delegate.on_connection_attempt_failure(reason));
    }

    fn perform_set_connection_succeeded(
        &mut self,
        channel: Self::PendingChannel,
        message_receiver_receiver: Self::PendingMessageReceiver,
        nearby_connection_state_listener_receiver: Self::PendingNearbyConnectionStateListener,
    ) {
        self.connection_delegate_remote.call(move |delegate| {
            delegate.on_connection(
                channel,
                message_receiver_receiver,
                nearby_connection_state_listener_receiver,
            )
        });
    }

    fn update_ble_discovery_state(
        &mut self,
        discovery_state: DiscoveryResult,
        potential_error_code: Option<DiscoveryErrorCode>,
    ) {
        self.secure_channel_structured_metrics_logger_remote
            .call(move |logger| {
                logger.log_discovery_attempt(discovery_state, potential_error_code)
            });
    }

    fn update_nearby_connection_state(
        &mut self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        self.secure_channel_structured_metrics_logger_remote
            .call(move |logger| logger.log_nearby_connection_state(step, result));
    }

    fn update_secure_channel_authentication_state(&mut self, state: SecureChannelState) {
        self.secure_channel_structured_metrics_logger_remote
            .call(move |logger| logger.log_secure_channel_state(state));
    }
}

thread_local! {
    /// `Factory::test_factory_`. Set by tests, per thread.
    static TEST_FACTORY: RefCell<Option<Rc<dyn ClientConnectionParametersFactory>>> =
        const { RefCell::new(None) };
}

/// `ClientConnectionParametersImpl::Factory`: the virtual `CreateInstance`, which
/// tests replace with [`ClientConnectionParametersImpl::set_factory_for_testing`].
pub trait ClientConnectionParametersFactory {
    /// `CreateInstance(feature, connection_delegate_remote,
    /// secure_channel_structured_metrics_logger)`.
    fn create_instance(
        &self,
        feature: &str,
        connection_delegate_remote: PendingRemote<dyn ConnectionDelegate>,
        secure_channel_structured_metrics_logger: PendingRemote<
            dyn SecureChannelStructuredMetricsLogger,
        >,
    ) -> ClientConnectionParametersImpl;
}

/// `ClientConnectionParametersImpl`: the parameters of a client request, whose
/// delegate and metrics logger are Mojo remotes.
pub struct ClientConnectionParametersImpl {
    /// The base, shared with the disconnect handler of the delegate remote.
    parameters: Rc<RefCell<ClientConnectionParameters>>,
    /// The remotes that implement the base's callbacks.
    delegates: ClientConnectionDelegates,
}

impl ClientConnectionParametersImpl {
    /// `ClientConnectionParametersImpl(feature, connection_delegate_remote,
    /// secure_channel_structured_metrics_logger)`. `feature` must not be empty.
    pub fn new(
        feature: &str,
        connection_delegate_remote: PendingRemote<dyn ConnectionDelegate>,
        secure_channel_structured_metrics_logger: PendingRemote<
            dyn SecureChannelStructuredMetricsLogger,
        >,
    ) -> Self {
        let parameters = Rc::new(RefCell::new(ClientConnectionParameters::new(feature)));
        let delegates = ClientConnectionDelegates {
            connection_delegate_remote: connection_delegate_remote.bind(),
            secure_channel_structured_metrics_logger_remote:
                secure_channel_structured_metrics_logger.bind(),
        };
        // If the client disconnects its delegate, the client is signaling that the
        // connection request has been canceled. The handler holds only a `Weak`
        // reference, so the base is not kept alive by the remote.
        let weak: Weak<RefCell<ClientConnectionParameters>> = Rc::downgrade(&parameters);
        delegates
            .connection_delegate_remote
            .set_disconnect_handler(move || {
                if let Some(parameters) = weak.upgrade() {
                    parameters.borrow().notify_connection_request_canceled();
                }
            });
        Self {
            parameters,
            delegates,
        }
    }

    /// `Factory::SetFactoryForTesting(test_factory)`: `None` restores the
    /// default. The factory is kept for the current thread only.
    pub fn set_factory_for_testing(factory: Option<Rc<dyn ClientConnectionParametersFactory>>) {
        // The previous factory is dropped after the borrow ends, since its
        // drop may run code.
        let previous = TEST_FACTORY
            .with(|test_factory| std::mem::replace(&mut *test_factory.borrow_mut(), factory));
        drop(previous);
    }

    /// `Factory::Create(feature, connection_delegate_remote,
    /// secure_channel_structured_metrics_logger)`. Calls the test factory when
    /// one is set, and otherwise makes the parameters directly.
    pub fn create(
        feature: &str,
        connection_delegate_remote: PendingRemote<dyn ConnectionDelegate>,
        secure_channel_structured_metrics_logger: PendingRemote<
            dyn SecureChannelStructuredMetricsLogger,
        >,
    ) -> Self {
        let test_factory = TEST_FACTORY.with(|test_factory| test_factory.borrow().clone());
        match test_factory {
            Some(factory) => factory.create_instance(
                feature,
                connection_delegate_remote,
                secure_channel_structured_metrics_logger,
            ),
            None => Self::new(
                feature,
                connection_delegate_remote,
                secure_channel_structured_metrics_logger,
            ),
        }
    }

    /// `id()` of the base.
    pub fn id(&self) -> UnguessableToken {
        self.parameters.borrow().id()
    }

    /// `feature()` of the base, as an owned string because the base is borrowed.
    pub fn feature(&self) -> String {
        self.parameters.borrow().feature().to_owned()
    }

    /// `AddObserver` of the base.
    pub fn add_observer(&self, observer: &Rc<dyn ClientConnectionObserver>) {
        self.parameters.borrow().add_observer(observer);
    }

    /// `RemoveObserver` of the base.
    pub fn remove_observer(&self, observer: &Rc<dyn ClientConnectionObserver>) {
        self.parameters.borrow().remove_observer(observer);
    }

    /// `IsClientWaitingForResponse()`.
    pub fn is_client_waiting_for_response(&self) -> bool {
        self.parameters
            .borrow()
            .is_client_waiting_for_response(&self.delegates)
    }

    /// `SetConnectionAttemptFailed(reason)`.
    ///
    /// # Panics
    ///
    /// Panics if a delegate function was already invoked or the client has
    /// canceled the request, as in the base.
    pub fn set_connection_attempt_failed(&mut self, reason: ConnectionAttemptFailureReason) {
        self.parameters
            .borrow_mut()
            .set_connection_attempt_failed(&mut self.delegates, reason);
    }

    /// `SetConnectionSucceeded(channel, message_receiver_receiver,
    /// nearby_connection_state_listener_receiver)`.
    ///
    /// # Panics
    ///
    /// Panics under the same conditions as [`Self::set_connection_attempt_failed`].
    pub fn set_connection_succeeded(
        &mut self,
        channel: PendingRemote<dyn Channel>,
        message_receiver_receiver: PendingReceiver<dyn MessageReceiver>,
        nearby_connection_state_listener_receiver: PendingReceiver<
            dyn NearbyConnectionStateListener,
        >,
    ) {
        self.parameters.borrow_mut().set_connection_succeeded(
            &mut self.delegates,
            channel,
            message_receiver_receiver,
            nearby_connection_state_listener_receiver,
        );
    }

    /// `SetBleDiscoveryState(discovery_state, potential_error_code)`.
    pub fn set_ble_discovery_state(
        &mut self,
        discovery_state: DiscoveryResult,
        potential_error_code: Option<DiscoveryErrorCode>,
    ) {
        self.parameters.borrow().set_ble_discovery_state(
            &mut self.delegates,
            discovery_state,
            potential_error_code,
        );
    }

    /// `SetNearbyConnectionState(step, result)`.
    pub fn set_nearby_connection_state(
        &mut self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        self.parameters
            .borrow()
            .set_nearby_connection_state(&mut self.delegates, step, result);
    }

    /// `SetSecureChannelAuthenticationState(state)`.
    pub fn set_secure_channel_authentication_state(&mut self, state: SecureChannelState) {
        self.parameters
            .borrow()
            .set_secure_channel_authentication_state(&mut self.delegates, state);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};

    use super::*;

    const TEST_FEATURE: &str = "testFeature";

    /// A `mojom::ConnectionDelegate` that records what it receives.
    #[derive(Default)]
    struct FakeConnectionDelegate {
        connection_attempt_failure_reason: Cell<Option<ConnectionAttemptFailureReason>>,
        channel: RefCell<Option<PendingRemote<dyn Channel>>>,
        message_receiver_receiver: RefCell<Option<PendingReceiver<dyn MessageReceiver>>>,
        nearby_connection_state_listener_receiver:
            RefCell<Option<PendingReceiver<dyn NearbyConnectionStateListener>>>,
    }

    impl ConnectionDelegate for FakeConnectionDelegate {
        fn on_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
            self.connection_attempt_failure_reason.set(Some(reason));
        }

        fn on_connection(
            &self,
            channel: PendingRemote<dyn Channel>,
            message_receiver_receiver: PendingReceiver<dyn MessageReceiver>,
            nearby_connection_state_listener_receiver: PendingReceiver<
                dyn NearbyConnectionStateListener,
            >,
        ) {
            *self.channel.borrow_mut() = Some(channel);
            *self.message_receiver_receiver.borrow_mut() = Some(message_receiver_receiver);
            *self.nearby_connection_state_listener_receiver.borrow_mut() =
                Some(nearby_connection_state_listener_receiver);
        }
    }

    /// A `mojom::SecureChannelStructuredMetricsLogger` that ignores its calls.
    struct FakeSecureChannelStructuredMetricsLogger;

    impl SecureChannelStructuredMetricsLogger for FakeSecureChannelStructuredMetricsLogger {
        fn log_discovery_attempt(
            &self,
            _result: DiscoveryResult,
            _error_code: Option<DiscoveryErrorCode>,
        ) {
        }

        fn log_nearby_connection_state(
            &self,
            _step: NearbyConnectionStep,
            _status: NearbyConnectionStepResult,
        ) {
        }

        fn log_secure_channel_state(&self, _state: SecureChannelState) {}
    }

    /// A `ClientConnectionObserver` that records whether the request was canceled.
    #[derive(Default)]
    struct FakeClientConnectionParametersObserver {
        has_connection_request_been_canceled: Cell<bool>,
    }

    impl ClientConnectionObserver for FakeClientConnectionParametersObserver {
        fn on_connection_request_canceled(&self) {
            self.has_connection_request_been_canceled.set(true);
        }
    }

    /// The fixture: the fakes, and the receivers that keep their pipes open.
    struct Fixture {
        queue: TaskQueue,
        delegate: Rc<FakeConnectionDelegate>,
        delegate_receiver: Option<Receiver<dyn ConnectionDelegate>>,
        logger_receiver: Option<Receiver<dyn SecureChannelStructuredMetricsLogger>>,
        observer: Rc<FakeClientConnectionParametersObserver>,
        parameters: ClientConnectionParametersImpl,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let delegate = Rc::new(FakeConnectionDelegate::default());
            let (delegate_remote, delegate_pending_receiver) =
                pipe::<dyn ConnectionDelegate>(&queue);
            let delegate_dyn: Rc<dyn ConnectionDelegate> = delegate.clone();
            let delegate_receiver = delegate_pending_receiver.bind(delegate_dyn);

            let logger: Rc<dyn SecureChannelStructuredMetricsLogger> =
                Rc::new(FakeSecureChannelStructuredMetricsLogger);
            let (logger_remote, logger_pending_receiver) =
                pipe::<dyn SecureChannelStructuredMetricsLogger>(&queue);
            let logger_receiver = logger_pending_receiver.bind(logger);

            let parameters = ClientConnectionParametersImpl::create(
                TEST_FEATURE,
                delegate_remote,
                logger_remote,
            );
            let observer = Rc::new(FakeClientConnectionParametersObserver::default());
            let observer_dyn: Rc<dyn ClientConnectionObserver> = observer.clone();
            parameters.add_observer(&observer_dyn);
            Self {
                queue,
                delegate,
                delegate_receiver: Some(delegate_receiver),
                logger_receiver: Some(logger_receiver),
                observer,
                parameters,
            }
        }

        /// Runs the posted tasks, as `RunLoop::Run()` does in C++.
        fn run(&self) {
            self.queue.run_until_idle();
        }

        /// Closes the delegate pipe. The C++ test also unbinds the logger.
        fn disconnect_connection_delegate_remote(&mut self) {
            self.delegate_receiver = None;
            self.logger_receiver = None;
            self.run();
        }

        fn verify_status(
            &self,
            expected_to_be_waiting_for_response: bool,
            expected_to_be_canceled: bool,
        ) {
            assert_eq!(
                expected_to_be_waiting_for_response,
                self.parameters.is_client_waiting_for_response()
            );
            assert_eq!(
                expected_to_be_canceled,
                self.observer.has_connection_request_been_canceled.get()
            );
        }
    }

    #[test]
    fn connection_delegate_disconnected() {
        let mut fixture = Fixture::new();
        fixture.disconnect_connection_delegate_remote();
        fixture.verify_status(false, true);
    }

    #[test]
    fn on_connection() {
        let mut fixture = Fixture::new();
        let (channel_remote, _channel_receiver) = pipe::<dyn Channel>(&fixture.queue);
        let (_message_remote, message_receiver_receiver) =
            pipe::<dyn MessageReceiver>(&fixture.queue);
        let (_listener_remote, listener_receiver) =
            pipe::<dyn NearbyConnectionStateListener>(&fixture.queue);
        fixture.parameters.set_connection_succeeded(
            channel_remote,
            message_receiver_receiver,
            listener_receiver,
        );
        fixture.run();

        fixture.verify_status(false, false);
        assert!(fixture.delegate.channel.borrow().is_some());
        assert!(fixture
            .delegate
            .message_receiver_receiver
            .borrow()
            .is_some());
        assert!(fixture
            .delegate
            .nearby_connection_state_listener_receiver
            .borrow()
            .is_some());
    }

    #[test]
    fn on_connection_failed() {
        let mut fixture = Fixture::new();
        let test_reason = ConnectionAttemptFailureReason::AUTHENTICATION_ERROR;
        fixture
            .parameters
            .set_connection_attempt_failed(test_reason);
        fixture.run();

        fixture.verify_status(false, false);
        assert_eq!(
            fixture.delegate.connection_attempt_failure_reason.get(),
            Some(test_reason)
        );
    }

    /// A `ClientConnectionParametersFactory` that counts its calls.
    struct CountingFactory {
        calls: Cell<usize>,
    }

    impl ClientConnectionParametersFactory for CountingFactory {
        fn create_instance(
            &self,
            feature: &str,
            connection_delegate_remote: PendingRemote<dyn ConnectionDelegate>,
            secure_channel_structured_metrics_logger: PendingRemote<
                dyn SecureChannelStructuredMetricsLogger,
            >,
        ) -> ClientConnectionParametersImpl {
            self.calls.set(self.calls.get() + 1);
            ClientConnectionParametersImpl::new(
                feature,
                connection_delegate_remote,
                secure_channel_structured_metrics_logger,
            )
        }
    }

    #[test]
    fn set_factory_for_testing_replaces_create() {
        let queue = TaskQueue::default();
        let factory = Rc::new(CountingFactory {
            calls: Cell::new(0),
        });
        let factory_dyn: Rc<dyn ClientConnectionParametersFactory> = factory.clone();
        let (delegate_remote, _delegate_receiver) = pipe::<dyn ConnectionDelegate>(&queue);
        let (logger_remote, _logger_receiver) =
            pipe::<dyn SecureChannelStructuredMetricsLogger>(&queue);

        ClientConnectionParametersImpl::set_factory_for_testing(Some(factory_dyn));
        let parameters =
            ClientConnectionParametersImpl::create(TEST_FEATURE, delegate_remote, logger_remote);
        ClientConnectionParametersImpl::set_factory_for_testing(None);

        assert_eq!(factory.calls.get(), 1);
        assert_eq!(parameters.feature(), TEST_FEATURE);
    }
}
