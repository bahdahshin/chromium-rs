// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of the pending connection requests. They are not a port
//! of a C++ file. They stand in for `FakeClientConnectionParameters`,
//! `FakeConnectionDelegate`, `FakePendingConnectionRequestDelegate` and
//! `MockBluetoothAdapter`.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s43::pending_connection_request_delegate::{
    FailedConnectionReason, PendingConnectionRequestDelegate,
};
use chromeos_ash_s44::client_connection_parameters_impl::ClientConnectionParametersImpl;
use chromium_base::task::TaskQueue;
use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::{pipe, Receiver};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    Channel, ConnectionAttemptFailureReason, ConnectionDelegate, DiscoveryErrorCode,
    DiscoveryResult, MessageReceiver, SecureChannelState, SecureChannelStructuredMetricsLogger,
};

use crate::pending_ble_connection_request_base::{BluetoothAdapter, BluetoothAdapterObserver};

/// The `mojom::ConnectionDelegate` that the client parameters call. It records
/// the failures.
#[derive(Default)]
pub struct FakeConnectionDelegate {
    failures: RefCell<Vec<ConnectionAttemptFailureReason>>,
}

impl ConnectionDelegate for FakeConnectionDelegate {
    fn on_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
        self.failures.borrow_mut().push(reason);
    }

    fn on_connection(
        &self,
        _channel: chromium_mojom::bindings::PendingRemote<dyn Channel>,
        _message_receiver_receiver: chromium_mojom::bindings::PendingReceiver<dyn MessageReceiver>,
        _nearby_connection_state_listener_receiver: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::NearbyConnectionStateListener,
        >,
    ) {
    }
}

/// The metrics logger of the client parameters. It records nothing.
pub struct FakeMetricsLogger;

impl SecureChannelStructuredMetricsLogger for FakeMetricsLogger {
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

/// `FakeClientConnectionParameters`: client parameters whose delegate is a
/// [`FakeConnectionDelegate`]. The client cancels the request by dropping the
/// receiver of its delegate.
pub struct FakeClientConnection {
    queue: TaskQueue,
    id: UnguessableToken,
    delegate: Rc<FakeConnectionDelegate>,
    delegate_receiver: RefCell<Option<Receiver<dyn ConnectionDelegate>>>,
    _logger_receiver: Receiver<dyn SecureChannelStructuredMetricsLogger>,
}

impl FakeClientConnection {
    /// Makes the parameters for `feature`, and the fake that receives their
    /// calls. Call [`Self::parameters`] to take them.
    pub fn new(queue: &TaskQueue, feature: &str) -> (Self, Box<ClientConnectionParametersImpl>) {
        let (delegate_remote, delegate_pending_receiver) = pipe::<dyn ConnectionDelegate>(queue);
        let (logger_remote, logger_pending_receiver) =
            pipe::<dyn SecureChannelStructuredMetricsLogger>(queue);
        let delegate = Rc::new(FakeConnectionDelegate::default());
        let delegate_target: Rc<dyn ConnectionDelegate> = delegate.clone();
        let logger_target: Rc<dyn SecureChannelStructuredMetricsLogger> =
            Rc::new(FakeMetricsLogger);
        let parameters =
            ClientConnectionParametersImpl::new(feature, delegate_remote, logger_remote);
        let id = parameters.id();
        let fake = Self {
            queue: queue.clone(),
            id,
            delegate,
            delegate_receiver: RefCell::new(Some(delegate_pending_receiver.bind(delegate_target))),
            _logger_receiver: logger_pending_receiver.bind(logger_target),
        };
        (fake, Box::new(parameters))
    }

    /// The ID of the parameters.
    pub fn id(&self) -> UnguessableToken {
        self.id
    }

    /// The reason of the last `SetConnectionAttemptFailed`, once the calls
    /// have been delivered.
    pub fn failure_reason(&self) -> Option<ConnectionAttemptFailureReason> {
        self.queue.run_until_idle();
        self.delegate.failures.borrow().last().copied()
    }

    /// `CancelClientRequest`: the client drops its delegate.
    pub fn cancel_client_request(&self) {
        // The receiver is dropped after the borrow ends, since its drop runs
        // the disconnect handler of the parameters.
        let receiver = self.delegate_receiver.borrow_mut().take();
        drop(receiver);
        self.queue.run_until_idle();
    }
}

/// `FakePendingConnectionRequestDelegate`: records the reason of each request
/// that finished without a connection, by request ID.
#[derive(Default)]
pub struct FakePendingConnectionRequestDelegate {
    finished: RefCell<Vec<(UnguessableToken, FailedConnectionReason)>>,
}

impl FakePendingConnectionRequestDelegate {
    /// The reason that the request `id` finished with, if it did.
    pub fn failed_connection_reason_for_id(
        &self,
        id: &UnguessableToken,
    ) -> Option<FailedConnectionReason> {
        self.finished
            .borrow()
            .iter()
            .find(|(request_id, _)| request_id == id)
            .map(|(_, reason)| *reason)
    }
}

impl PendingConnectionRequestDelegate for FakePendingConnectionRequestDelegate {
    fn on_request_finished_without_connection(
        &self,
        request_id: &UnguessableToken,
        reason: FailedConnectionReason,
    ) {
        self.finished.borrow_mut().push((*request_id, reason));
    }
}

/// `MockBluetoothAdapter`: keeps its observers, and the test turns the adapter
/// on or off, or makes it present or absent.
#[derive(Default)]
pub struct FakeBluetoothAdapter {
    observers: RefCell<Vec<Rc<dyn BluetoothAdapterObserver>>>,
}

impl FakeBluetoothAdapter {
    /// The number of observers.
    pub fn observer_count(&self) -> usize {
        self.observers.borrow().len()
    }

    /// Tells the observers that the adapter was turned on or off.
    pub fn set_powered(&self, powered: bool) {
        // The observers run after the borrow ends, since one may remove itself.
        let observers = self.observers.borrow().clone();
        for observer in observers {
            observer.adapter_powered_changed(powered);
        }
    }

    /// Tells the observers that the adapter appeared or disappeared.
    pub fn set_present(&self, present: bool) {
        let observers = self.observers.borrow().clone();
        for observer in observers {
            observer.adapter_present_changed(present);
        }
    }
}

impl BluetoothAdapter for FakeBluetoothAdapter {
    fn add_observer(&self, observer: Rc<dyn BluetoothAdapterObserver>) {
        let mut observers = self.observers.borrow_mut();
        if !observers.iter().any(|o| Rc::ptr_eq(o, &observer)) {
            observers.push(observer);
        }
    }

    fn remove_observer(&self, observer: &Rc<dyn BluetoothAdapterObserver>) {
        // The removed observer is dropped after the borrow ends.
        let removed: Vec<Rc<dyn BluetoothAdapterObserver>> = {
            let mut observers = self.observers.borrow_mut();
            let (removed, kept): (Vec<_>, Vec<_>) =
                observers.drain(..).partition(|o| Rc::ptr_eq(o, observer));
            *observers = kept;
            removed
        };
        drop(removed);
    }
}
